//! Host-authored bounded Messages payloads and ordered continuation projections.
//! Payload Messages bounded do host tạo và projection continuation đúng thứ tự.

use super::*;
use serde::Serialize;
use serde_json::{Value, json};
use std::{fmt, io::Write};

pub(super) const MAX_REQUEST: usize = 1_048_576;

/// Supported wire content, never trusted context or executable instructions.
/// Content wire được hỗ trợ, không phải context tin cậy hoặc lệnh executable.
#[derive(Clone, Serialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum ContentBlock {
    Text {
        text: String,
    },
    ToolUse {
        id: String,
        name: String,
        input: Value,
    },
    ToolResult {
        tool_use_id: String,
        content: String,
        is_error: bool,
    },
}
impl fmt::Debug for ContentBlock {
    /// Hide all provider and project content from diagnostics.
    /// Ẩn toàn bộ nội dung provider và project trong diagnostic.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ContentBlock([redacted])")
    }
}

/// Ordered host projection for replaying one assistant message.
/// Projection host đúng thứ tự để gửi lại một assistant message.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct MessageContent {
    pub(super) role: &'static str,
    pub(super) content: Vec<ContentBlock>,
}

/// Validated host payload; no raw JSON constructor or provider-owned transcript.
/// Payload host được kiểm tra; không constructor JSON thô hoặc transcript thuộc provider.
#[derive(Clone)]
pub(crate) struct MessagesRequest {
    pub(super) messages: Vec<MessageContent>,
    pub(super) definitions: Vec<(ReadTool, Value)>,
}
impl fmt::Debug for MessagesRequest {
    /// Do not expose prompt, schemas or transcript via Debug.
    /// Không lộ prompt, schemas hoặc transcript qua Debug.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("MessagesRequest([redacted])")
    }
}

/// Byte-limited serializer refuses output before growing beyond the request quota.
/// Serializer giới hạn byte từ chối trước khi mở rộng vượt quota request.
struct BoundedWriter(Vec<u8>);
impl Write for BoundedWriter {
    /// Bound each append, including JSON escaping overhead.
    /// Giới hạn mỗi append kể cả overhead JSON escape.
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > MAX_REQUEST.saturating_sub(self.0.len()) {
            return Err(std::io::Error::other("limit"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    /// Serialization has no external buffer to flush.
    /// Serialization không có buffer bên ngoài để flush.
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
impl MessagesRequest {
    /// Return only the number of host-approved tool definitions for safe diagnostics.
    /// Trả riêng số định nghĩa tool được host duyệt để chẩn đoán an toàn.
    pub(crate) fn tools_count(&self) -> usize {
        self.definitions.len()
    }

    /// Select a bounded user prompt and an already host-approved catalog.
    /// Chọn prompt user bounded và catalog đã được host duyệt.
    pub(crate) fn prompt(
        text: &str,
        definitions: Vec<(ReadTool, Value)>,
    ) -> Result<Self, NativeError> {
        if text.is_empty() {
            return Err(NativeError::Config);
        }
        if text.len() > MAX_REQUEST {
            return Err(NativeError::Limit);
        }
        let result = Self {
            messages: vec![MessageContent {
                role: "user",
                content: vec![ContentBlock::Text { text: text.into() }],
            }],
            definitions,
        };
        result
            .encode("fixture", 128, &ToolBoundary::DirectTextOnly)
            .or_else(|e| {
                if e == NativeError::Permission {
                    Ok(vec![])
                } else {
                    Err(e)
                }
            })?;
        Ok(result)
    }
    /// Append the original assistant blocks and exactly one result for each original provider ID.
    /// Nối block assistant gốc và đúng một result cho mỗi ID provider gốc.
    pub(crate) fn continuation(
        &self,
        projection: &[ContentBlock],
        results: Vec<ContentBlock>,
    ) -> Result<Self, NativeError> {
        let ids: Vec<_> = projection
            .iter()
            .filter_map(|b| {
                if let ContentBlock::ToolUse { id, .. } = b {
                    Some(id.as_str())
                } else {
                    None
                }
            })
            .collect();
        if ids.is_empty() || projection.len() > MAX_BLOCKS || results.len() != ids.len() {
            return Err(NativeError::Protocol);
        }
        let mut seen = std::collections::BTreeSet::new();
        for block in &results {
            let ContentBlock::ToolResult {
                tool_use_id,
                content,
                ..
            } = block
            else {
                return Err(NativeError::Protocol);
            };
            if !ids.contains(&tool_use_id.as_str())
                || !seen.insert(tool_use_id)
                || content.len() > Limits::default().event_bytes
            {
                return Err(NativeError::Tool);
            }
        }
        let mut result = self.clone();
        if result.messages.len() + 2 > 256 {
            return Err(NativeError::Limit);
        }
        result.messages.push(MessageContent {
            role: "assistant",
            content: projection.to_vec(),
        });
        result.messages.push(MessageContent {
            role: "user",
            content: results,
        });
        Ok(result)
    }
    /// Measure the encoded history through the same bounded serializer before a request.
    /// Đo lịch sử encode qua cùng serializer bounded trước mỗi request.
    pub(crate) fn wire_bytes(&self, boundary: &ToolBoundary) -> Result<usize, NativeError> {
        // Reserve model/header JSON overhead conservatively for any allowed model name.
        // Dành overhead JSON model/header bảo thủ cho mọi tên model hợp lệ.
        Ok(self.encode(&"x".repeat(768), 32000, boundary)?.len())
    }

    /// Validate exact catalog parity and serialize through a bounded writer.
    /// Kiểm tra catalog trùng chính xác và serialize qua writer bounded.
    pub(super) fn encode(
        &self,
        model: &str,
        max_tokens: u32,
        boundary: &ToolBoundary,
    ) -> Result<Vec<u8>, NativeError> {
        self.encode_with_effort(model, max_tokens, boundary, None)
    }
    /// Encode optional host-validated effort without altering prompt or tool correlation.
    /// Encode effort do host kiểm tra mà không đổi prompt hoặc correlation tool.
    pub(super) fn encode_with_effort(
        &self,
        model: &str,
        max_tokens: u32,
        boundary: &ToolBoundary,
        effort: Option<&str>,
    ) -> Result<Vec<u8>, NativeError> {
        let mut names = std::collections::BTreeSet::new();
        let allowed = match boundary {
            ToolBoundary::DirectTextOnly => None,
            ToolBoundary::ForgeRust(c) => Some(c.catalog()),
        };
        // Catalog size is independent from the eight content-block quota.
        // Kích thước catalog độc lập quota tám content block.
        if self.definitions.len() > 11 {
            return Err(NativeError::Limit);
        }
        let mut tools = vec![];
        for (tool, schema) in &self.definitions {
            if !names.insert(*tool)
                || !allowed.is_some_and(|c| c.contains(tool))
                || schema["type"] != "object"
            {
                return Err(NativeError::Permission);
            }
            tools.push(json!({"name":tool.name(),"input_schema":schema}));
        }
        if allowed.is_some_and(|c| *c != names) {
            return Err(NativeError::Permission);
        }
        for message in &self.messages {
            if message.content.len() > MAX_BLOCKS {
                return Err(NativeError::Limit);
            }
        }
        let mut body = json!({"model":model,"max_tokens":max_tokens,"messages":self.messages,"tools":tools,"stream":true});
        if let Some(effort) = effort {
            body["output_config"] = json!({"effort":effort});
        }
        let mut writer = BoundedWriter(Vec::new());
        serde_json::to_writer(&mut writer, &body).map_err(|_| NativeError::Limit)?;
        Ok(writer.0)
    }
}
