//! Strict Anthropic/OpenAI chat tool wire mapping; no dispatch authority.
//! Ánh xạ wire tool chat Anthropic/OpenAI nghiêm ngặt; không quyền dispatch.

use crate::{modules::mcp::chat_capabilities::is_chat_tool, shared::error::AppError};
use serde_json::{Value, json};

/// An ordered text or tool block supplied by a completed provider message.
/// Block text hoặc tool có thứ tự từ message provider hoàn chỉnh.
pub(crate) enum Block {
    Text(String),
    Call {
        id: String,
        name: String,
        arguments: Value,
    },
}

/// Decode completed, bounded registered tool calls and preserve block order.
/// Decode các tool đăng ký hoàn chỉnh, bounded và giữ thứ tự block gốc.
pub(crate) fn parse(value: &Value, anthropic: bool) -> Result<Vec<Block>, AppError> {
    let fail = || AppError::BadGateway;
    let array = if anthropic {
        if value["type"] != "message"
            || value["role"] != "assistant"
            || !matches!(value["stop_reason"].as_str(), Some("end_turn" | "tool_use"))
        {
            return Err(fail());
        }
        value["content"].as_array()
    } else {
        if value["object"] != "response"
            || value["status"] != "completed"
            || value.get("error").is_some_and(|e| !e.is_null())
        {
            return Err(fail());
        }
        value["output"].as_array()
    }
    .ok_or_else(fail)?;
    if array.len() > 32 {
        return Err(fail());
    }
    let mut blocks = Vec::new();
    for item in array {
        match item["type"].as_str() {
            Some("text") if anthropic => {
                blocks.push(Block::Text(item["text"].as_str().ok_or_else(fail)?.into()))
            }
            Some("tool_use") if anthropic => {
                if !item["name"].as_str().is_some_and(is_chat_tool) {
                    return Err(fail());
                }
                blocks.push(Block::Call {
                    id: item["id"].as_str().ok_or_else(fail)?.into(),
                    name: item["name"].as_str().ok_or_else(fail)?.into(),
                    arguments: item["input"].clone(),
                });
            }
            Some("server_tool_use" | "web_search_tool_result") if anthropic => {}
            Some("function_call") if !anthropic => {
                if !item["name"].as_str().is_some_and(is_chat_tool)
                    || item.get("status").is_some_and(|s| s != "completed")
                {
                    return Err(fail());
                }
                let raw = item["arguments"].as_str().ok_or_else(fail)?;
                if raw.len() > 32768 {
                    return Err(fail());
                }
                blocks.push(Block::Call {
                    id: item["call_id"].as_str().ok_or_else(fail)?.into(),
                    name: item["name"].as_str().ok_or_else(fail)?.into(),
                    arguments: serde_json::from_str(raw).map_err(|_| fail())?,
                });
            }
            Some("web_search_call") if !anthropic => {}
            Some("message") if !anthropic => {
                if item["role"] != "assistant" {
                    return Err(fail());
                }
                for block in item["content"].as_array().ok_or_else(fail)? {
                    let text = match block["type"].as_str() {
                        Some("output_text") => block["text"].as_str(),
                        Some("refusal") => block["refusal"].as_str(),
                        _ => return Err(fail()),
                    }
                    .ok_or_else(fail)?;
                    blocks.push(Block::Text(text.into()));
                }
            }
            Some("thinking" | "redacted_thinking") if anthropic => {}
            Some("reasoning") if !anthropic => {}
            _ => return Err(fail()),
        }
    }
    let has_calls = blocks.iter().any(|b| matches!(b, Block::Call { .. }));
    let has_builtin_search = array.iter().any(|item| {
        (anthropic
            && matches!(
                item["type"].as_str(),
                Some("server_tool_use" | "web_search_tool_result")
            ))
            || (!anthropic && item["type"] == "web_search_call")
    });
    // Anthropic builtin web search may finish with end_turn after its server-side search.
    // Anthropic builtin web search có thể kết thúc end_turn sau khi provider tự tìm xong.
    if anthropic && value["stop_reason"] == "tool_use" && !(has_calls || has_builtin_search) {
        return Err(fail());
    }
    for block in &blocks {
        if let Block::Call { id, arguments, .. } = block {
            if id.is_empty()
                || id.len() > 200
                || id.chars().any(char::is_control)
                || !arguments.is_object()
                || serde_json::to_vec(arguments).map_or(true, |bytes| bytes.len() > 32768)
            {
                return Err(fail());
            }
        }
    }
    if blocks.is_empty() {
        return Err(fail());
    }
    Ok(blocks)
}

/// Append the original provider projection, retaining reasoning signatures internally.
/// Thêm projection provider gốc, giữ signature reasoning nội bộ.
pub(crate) fn append_assistant(
    history: &mut Value,
    response: &Value,
    anthropic: bool,
) -> Result<(), AppError> {
    let messages = history.as_array_mut().ok_or(AppError::BadGateway)?;
    if anthropic {
        messages.push(json!({"role":"assistant","content":response["content"]}));
    } else {
        messages.extend(
            response["output"]
                .as_array()
                .ok_or(AppError::BadGateway)?
                .iter()
                .cloned(),
        );
    }
    Ok(())
}

/// Map correlated tool outputs to each provider's actual API wire contract.
/// Ánh xạ tool output correlation theo wire API thật của provider.
pub(crate) fn append_results(
    history: &mut Value,
    results: &[(String, String, bool)],
    anthropic: bool,
) -> Result<(), AppError> {
    let messages = history.as_array_mut().ok_or(AppError::BadGateway)?;
    if anthropic {
        messages.push(json!({"role":"user","content":results.iter().map(|(id,text,error)|json!({"type":"tool_result","tool_use_id":id,"content":text,"is_error":error})).collect::<Vec<_>>()}));
    } else {
        for (id, text, _) in results {
            messages.push(json!({"type":"function_call_output","call_id":id,"output":text}));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Preserve API-specific call correlation across the continuation boundary.
    /// Giữ correlation call theo API qua boundary continuation.
    #[test]
    fn tool_wire_mapping() {
        let a = json!({"type":"message","role":"assistant","stop_reason":"tool_use","content":[{"type":"text","text":"read"},{"type":"tool_use","id":"x","name":"file_read","input":{"path":"README.md"}}]});
        assert_eq!(parse(&a, true).unwrap().len(), 2);
        let mut h = json!([]);
        append_assistant(&mut h, &a, true).unwrap();
        append_results(&mut h, &[("x".into(), "ok".into(), false)], true).unwrap();
        assert_eq!(h[1]["content"][0]["tool_use_id"], "x");
        let o = json!({"object":"response","status":"completed","output":[{"type":"function_call","name":"file_read","call_id":"y","arguments":"{\"path\":\"README.md\"}"}]});
        assert_eq!(parse(&o, false).unwrap().len(), 1);
        let mut h = json!([]);
        append_assistant(&mut h, &o, false).unwrap();
        append_results(&mut h, &[("y".into(), "ok".into(), false)], false).unwrap();
        assert_eq!(h[1]["type"], "function_call_output");
        assert_eq!(h[1]["call_id"], "y");
    }

    /// Accept provider-owned web search blocks without exposing them as ForgeRust dispatches.
    /// Nhận block web search do provider sở hữu mà không biến thành dispatch ForgeRust.
    #[test]
    fn provider_builtin_web_search_blocks_are_transparent() {
        let anthropic = json!({"type":"message","role":"assistant","stop_reason":"tool_use","content":[
            {"type":"server_tool_use","id":"search_1","name":"web_search","input":{"query":"Rust"}},
            {"type":"web_search_tool_result","tool_use_id":"search_1","content":[]},
            {"type":"text","text":"Rust result"}
        ]});
        let blocks = parse(&anthropic, true).unwrap();
        assert!(
            blocks
                .iter()
                .any(|block| matches!(block, Block::Text(text) if text == "Rust result"))
        );
        assert!(
            !blocks
                .iter()
                .any(|block| matches!(block, Block::Call { .. }))
        );
        let mut end_turn = anthropic.clone();
        end_turn["stop_reason"] = json!("end_turn");
        assert!(parse(&end_turn, true).is_ok());
        let openai = json!({"object":"response","status":"completed","output":[
            {"type":"web_search_call","id":"search_1","status":"completed"},
            {"type":"message","role":"assistant","content":[{"type":"output_text","text":"OpenAI result"}]}
        ]});
        let blocks = parse(&openai, false).unwrap();
        assert!(
            blocks
                .iter()
                .any(|block| matches!(block, Block::Text(text) if text == "OpenAI result"))
        );
    }
}
