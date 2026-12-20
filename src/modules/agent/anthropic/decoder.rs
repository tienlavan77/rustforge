//! Incremental SSE framing and strict Anthropic block ordering; no tool execution.
//! Framing SSE tăng dần và thứ tự block Anthropic nghiêm ngặt; không chạy tool.

use super::*;
use serde_json::Value;
use std::collections::BTreeSet;

pub(super) const MAX_LINE: usize = 131_072;
pub(super) const MAX_FRAME: usize = 131_072;
pub(super) const MAX_WIRE: usize = 2_097_152;
pub(super) const MAX_EVENTS: usize = 512;
pub(super) const MAX_BLOCKS: usize = 8;

/// One open sequential block, bounded independently from the wire.
/// Một block mở tuần tự, bounded độc lập wire.
enum Block {
    Text(String),
    Tool {
        id: String,
        name: String,
        input: String,
    },
}

/// Decoder keeps only bounded lines, complete frames and ordered supported content.
/// Decoder chỉ giữ line, frame bounded và content được hỗ trợ đúng thứ tự.
pub(super) struct Decoder {
    line: Vec<u8>,
    data: Vec<u8>,
    event: String,
    frame_bytes: usize,
    wire: usize,
    events: usize,
    started: bool,
    reason: Option<StopReason>,
    open: Option<Block>,
    next_index: usize,
    ids: BTreeSet<String>,
    allowed: BTreeSet<ReadTool>,
    projection: Vec<ContentBlock>,
    projection_bytes: usize,
    pub done: bool,
}
impl Decoder {
    /// Classify an SSE event into a fixed diagnostic enum without retaining provider data.
    /// Phân loại event SSE thành enum chẩn đoán cố định mà không giữ dữ liệu provider.
    fn event_class(name: &str) -> &'static str {
        match name {
            "message_start" => "message_start",
            "content_block_start" => "content_block_start",
            "content_block_delta" => "content_block_delta",
            "content_block_stop" => "content_block_stop",
            "message_delta" => "message_delta",
            "message_stop" => "message_stop",
            "ping" => "ping",
            _ => "unsupported_provider_event",
        }
    }

    /// Bind tool names to the immutable host profile; no external catalog discovery.
    /// Bind tên tool vào profile host bất biến; không discovery catalog ngoài.
    pub fn new(boundary: &ToolBoundary) -> Self {
        Self {
            line: vec![],
            data: vec![],
            event: String::new(),
            frame_bytes: 0,
            wire: 0,
            events: 0,
            started: false,
            reason: None,
            open: None,
            next_index: 0,
            ids: BTreeSet::new(),
            allowed: match boundary {
                ToolBoundary::DirectTextOnly => BTreeSet::new(),
                ToolBoundary::ForgeRust(c) => c.catalog().clone(),
            },
            projection: vec![],
            projection_bytes: 0,
            done: false,
        }
    }
    /// Return a projection only after the full message terminal frame is validated.
    /// Chỉ trả projection sau khi frame kết thúc message được kiểm tra đầy đủ.
    pub fn projection(&self) -> Result<&[ContentBlock], NativeError> {
        if !self.done {
            return Err(NativeError::Protocol);
        }
        Ok(&self.projection)
    }
    /// Bound wire/line/frame before appending each byte, supporting arbitrary UTF-8 splits.
    /// Bound wire/line/frame trước nối mỗi byte, hỗ trợ mọi điểm chia UTF-8.
    pub fn byte(&mut self, b: u8) -> Result<Option<ProviderEvent>, NativeError> {
        if self.done {
            return Err(NativeError::Protocol);
        }
        if self.wire >= MAX_WIRE {
            return Err(NativeError::Limit);
        }
        self.wire += 1;
        if b == b'\n' {
            if self.line.last() == Some(&b'\r') {
                self.line.pop();
            }
            if self.line.is_empty() {
                self.frame_bytes = 0;
                if self.data.is_empty() && self.event.is_empty() {
                    return Ok(None);
                }
                if self.events >= MAX_EVENTS {
                    return Err(NativeError::Limit);
                }
                self.events += 1;
                let data = std::mem::take(&mut self.data);
                let event = std::mem::take(&mut self.event);
                return self.frame(&event, &data);
            }
            if self.line.len() > MAX_FRAME.saturating_sub(self.frame_bytes) {
                return Err(NativeError::Limit);
            }
            self.frame_bytes += self.line.len();
            let line = std::mem::take(&mut self.line);
            if line.starts_with(b":") {
                return Ok(None);
            }
            let text = std::str::from_utf8(&line).map_err(|_| NativeError::Protocol)?;
            if let Some(data) = text.strip_prefix("data:") {
                let data = data.strip_prefix(' ').unwrap_or(data);
                if self.data.len() + data.len() + 1 > MAX_FRAME {
                    return Err(NativeError::Limit);
                }
                self.data.extend_from_slice(data.as_bytes());
                self.data.push(b'\n');
            } else if let Some(name) = text.strip_prefix("event:") {
                if !self.event.is_empty() {
                    return Err(NativeError::Protocol);
                }
                self.event = name.trim().to_owned();
            }
            return Ok(None);
        }
        if self.line.len() >= MAX_LINE || self.frame_bytes + self.line.len() >= MAX_FRAME {
            return Err(NativeError::Limit);
        }
        self.line.push(b);
        Ok(None)
    }
    /// Require a small index equal to the currently open sequential block.
    /// Yêu cầu index nhỏ đúng với block tuần tự đang mở.
    fn index(&self, v: &Value) -> Result<(), NativeError> {
        if v["index"].as_u64() != Some(self.next_index as u64) || self.open.is_none() {
            return Err(NativeError::Protocol);
        }
        Ok(())
    }
    /// Account decoded content before storing projection or emitting a domain event.
    /// Tính quota content đã decode trước lưu projection hoặc phát domain event.
    fn content_bytes(&mut self, n: usize) -> Result<(), NativeError> {
        if n > Limits::default().event_bytes
            || self.projection_bytes + n > Limits::default().turn_bytes
        {
            return Err(NativeError::Limit);
        }
        self.projection_bytes += n;
        Ok(())
    }
    /// Enforce message/block lifecycle and emit complete tool calls only at block_stop.
    /// Cưỡng chế lifecycle message/block và chỉ phát tool call hoàn chỉnh tại block_stop.
    fn frame(&mut self, name: &str, data: &[u8]) -> Result<Option<ProviderEvent>, NativeError> {
        let v: Value = serde_json::from_slice(data).map_err(|_| NativeError::Protocol)?;
        let kind = if name.is_empty() {
            v["type"].as_str().ok_or(NativeError::Protocol)?
        } else {
            name
        };
        tracing::debug!(
            target = "forgerust::agent::anthropic",
            sse_event_name_class = Self::event_class(name),
            sse_data_type_class = Self::event_class(v["type"].as_str().unwrap_or("")),
            sse_stage = Self::event_class(kind),
            "anthropic SSE frame classified"
        );
        if v["type"].as_str() != Some(kind) {
            return Err(NativeError::Protocol);
        }
        if kind == "ping" {
            return Ok(None);
        }
        if kind == "error" {
            return Err(NativeError::Provider);
        }
        match kind {
            "message_start" => {
                if self.started
                    || self.next_index != 0
                    || v["message"]["role"] != "assistant"
                    || v["message"]["content"]
                        .as_array()
                        .is_none_or(|c| !c.is_empty())
                {
                    return Err(NativeError::Protocol);
                }
                self.started = true;
                Ok(None)
            }
            "content_block_start" => {
                if !self.started || self.reason.is_some() || self.open.is_some() {
                    return Err(NativeError::Protocol);
                }
                if self.next_index >= MAX_BLOCKS {
                    return Err(NativeError::Limit);
                }
                if v["index"].as_u64() != Some(self.next_index as u64) {
                    return Err(NativeError::Protocol);
                }
                let b = &v["content_block"];
                self.open = Some(match b["type"].as_str() {
                    Some("text") => {
                        let text = b["text"].as_str().ok_or(NativeError::Protocol)?;
                        if !text.is_empty() {
                            return Err(NativeError::Protocol);
                        }
                        Block::Text(String::new())
                    }
                    Some("tool_use") => {
                        let id = b["id"]
                            .as_str()
                            .filter(|s| {
                                !s.is_empty() && s.len() <= 256 && !s.chars().any(char::is_control)
                            })
                            .ok_or(NativeError::Protocol)?;
                        let name = b["name"].as_str().ok_or(NativeError::Protocol)?;
                        if !self.allowed.iter().any(|tool| tool.name() == name) {
                            return Err(NativeError::Permission);
                        }
                        if !self.ids.insert(id.to_owned()) || b["input"] != serde_json::json!({}) {
                            return Err(NativeError::Protocol);
                        }
                        self.content_bytes(id.len() + name.len())?;
                        Block::Tool {
                            id: id.into(),
                            name: name.into(),
                            input: String::new(),
                        }
                    }
                    _ => return Err(NativeError::Protocol),
                });
                Ok(None)
            }
            "content_block_delta" => {
                self.index(&v)?;
                let delta = &v["delta"];
                let (key, expected) = match &self.open {
                    Some(Block::Text(_)) => ("text", "text_delta"),
                    Some(Block::Tool { .. }) => ("partial_json", "input_json_delta"),
                    None => return Err(NativeError::Protocol),
                };
                if delta["type"] != expected {
                    return Err(NativeError::Protocol);
                }
                let text = delta[key].as_str().ok_or(NativeError::Protocol)?;
                self.content_bytes(text.len())?;
                match self.open.as_mut() {
                    Some(Block::Text(stored)) => {
                        if stored.len() + text.len() > Limits::default().event_bytes {
                            return Err(NativeError::Limit);
                        }
                        stored.push_str(text);
                        Ok(Some(ProviderEvent::TextDelta(text.into())))
                    }
                    Some(Block::Tool { input, .. }) => {
                        if input.len() + text.len() > Limits::default().event_bytes {
                            return Err(NativeError::Limit);
                        }
                        input.push_str(text);
                        Ok(None)
                    }
                    None => Err(NativeError::Protocol),
                }
            }
            "content_block_stop" => {
                self.index(&v)?;
                let block = self.open.take().ok_or(NativeError::Protocol)?;
                self.next_index += 1;
                match block {
                    Block::Text(text) => {
                        self.projection.push(ContentBlock::Text { text });
                        Ok(None)
                    }
                    Block::Tool { id, name, input } => {
                        let raw = if input.is_empty() { "{}" } else { &input };
                        let arguments = ToolArguments::complete(raw.as_bytes(), Limits::default())?;
                        if id.len() + raw.len() > Limits::default().event_bytes {
                            return Err(NativeError::Limit);
                        }
                        let tool = *self
                            .allowed
                            .iter()
                            .find(|t| t.name() == name)
                            .ok_or(NativeError::Permission)?;
                        let parsed =
                            serde_json::from_str(raw).map_err(|_| NativeError::Protocol)?;
                        self.projection.push(ContentBlock::ToolUse {
                            id: id.clone(),
                            name,
                            input: parsed,
                        });
                        Ok(Some(ProviderEvent::ToolCall {
                            provider_id: id,
                            tool,
                            arguments,
                        }))
                    }
                }
            }
            "message_delta" => {
                if !self.started || self.open.is_some() || self.reason.is_some() {
                    return Err(NativeError::Protocol);
                }
                self.reason = Some(match v["delta"]["stop_reason"].as_str() {
                    Some("end_turn") if self.ids.is_empty() => StopReason::EndTurn,
                    Some("tool_use") if !self.ids.is_empty() => StopReason::ToolUse,
                    _ => return Err(NativeError::Protocol),
                });
                Ok(None)
            }
            "message_stop" => {
                if !self.started || self.open.is_some() {
                    return Err(NativeError::Protocol);
                }
                let reason = self.reason.ok_or(NativeError::Protocol)?;
                self.done = true;
                Ok(Some(ProviderEvent::Stop(reason)))
            }
            // Unknown metadata is ignored within the same wire/frame/event quota.
            // Metadata lạ bị bỏ qua trong cùng quota wire/frame/event.
            _ => Ok(None),
        }
    }
}
