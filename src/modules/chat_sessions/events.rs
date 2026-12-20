//! Safe chat event projection for realtime/poll renderers.
//! Projection event chat an toàn cho renderer realtime/poll.
use super::timeline::{TimelineEvent, TimelinePayload};
use serde::{Deserialize, Serialize};

/// Event kinds exposed to clients without raw provider or file bodies.
/// Loại event public không chứa provider thô hoặc toàn bộ file.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ChatEventKind {
    ToolStarted,
    ToolFinished,
    ToolFailed,
    TextDelta,
    TurnCompleted,
    TurnFailed,
}

/// Bounded event envelope with the canonical timeline cursor.
/// Envelope bounded dùng cursor canonical timeline.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChatEvent {
    pub schema_version: u8,
    pub event_id: String,
    pub session_id: String,
    pub session_sequence: u64,
    pub turn_sequence: u64,
    pub invocation_id: Option<String>,
    #[serde(default)]
    pub request_id: Option<String>,
    pub created_at: String,
    pub kind: ChatEventKind,
    pub payload: serde_json::Value,
}

/// Convert a persisted timeline record to a safe renderer event.
/// Chuyển record timeline đã lưu thành event an toàn cho renderer.
pub fn project(event: &TimelineEvent) -> Option<ChatEvent> {
    let (kind, payload) = match &event.payload {
        TimelinePayload::ToolCall {
            tool_call_id,
            name,
            arguments,
            ..
        } => (
            ChatEventKind::ToolStarted,
            serde_json::json!({
                "name": name,
                "tool_call_id": tool_call_id,
                "arguments": display_arguments(arguments),
                "path": arguments.get("path").and_then(|v| v.as_str()),
                "start_line": arguments.get("start_line").and_then(|v| v.as_u64()),
                "end_line": arguments.get("end_line").and_then(|v| v.as_u64()),
                "max_bytes": arguments.get("max_bytes").and_then(|v| v.as_u64()),
            }),
        ),
        TimelinePayload::ToolResult {
            tool_call_id,
            summary,
            is_error,
            ..
        } => (
            if *is_error {
                ChatEventKind::ToolFailed
            } else {
                ChatEventKind::ToolFinished
            },
            serde_json::json!({ "tool_call_id": tool_call_id, "summary": summary, "is_error": is_error }),
        ),
        TimelinePayload::AssistantText {
            content,
            final_segment,
            ..
        } => (
            ChatEventKind::TextDelta,
            serde_json::json!({ "content": content, "final_segment": final_segment }),
        ),
        TimelinePayload::TurnStatus { status, .. } if status == "pending" => return None,
        TimelinePayload::TurnStatus { status, error_code } => (
            if status == "completed" {
                ChatEventKind::TurnCompleted
            } else {
                ChatEventKind::TurnFailed
            },
            serde_json::json!({ "status": status, "error_code": error_code }),
        ),
        TimelinePayload::UserMessage { .. } => return None,
    };
    Some(ChatEvent {
        schema_version: 1,
        event_id: event.event_id.clone(),
        session_id: event.session_id.clone(),
        session_sequence: event.session_sequence,
        turn_sequence: event.turn_sequence,
        invocation_id: event.invocation_id.clone(),
        request_id: event.request_id.clone(),
        created_at: event.created_at.clone(),
        kind,
        payload,
    })
}

/// Whitelist display metadata, excluding mutation bodies and arbitrary credentials.
/// Chỉ lấy metadata hiển thị, bỏ body mutation và credential tùy ý.
fn display_arguments(arguments: &serde_json::Value) -> serde_json::Value {
    let mut output = serde_json::Map::new();
    for key in [
        "action",
        "bin",
        "test",
        "target",
        "branch",
        "path",
        "query",
        "symbol",
        "pattern",
        "start_line",
        "end_line",
        "skill_id",
        "language",
        "task",
    ] {
        if let Some(value) = arguments.get(key) {
            if value.is_number() || value.is_boolean() {
                output.insert(key.into(), value.clone());
            } else if let Some(text) = value.as_str() {
                output.insert(
                    key.into(),
                    serde_json::Value::String(text.chars().take(512).collect()),
                );
            }
        }
    }
    output.into()
}

/// Project only events after a cursor, preserving canonical order and deduplicating IDs.
/// Chỉ project event sau cursor, giữ thứ tự canonical và loại ID trùng.
pub fn project_page(events: &[TimelineEvent], after: u64) -> Vec<ChatEvent> {
    let mut seen = std::collections::BTreeSet::new();
    events
        .iter()
        .filter(|event| event.session_sequence > after)
        .filter_map(project)
        .filter(|event| seen.insert(event.event_id.clone()))
        .collect()
}

/// Bounded event page pinned to one canonical timeline checksum.
/// Trang event bounded gắn với một checksum timeline canonical.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChatEventsPage {
    pub schema_version: u8,
    pub session_id: String,
    pub snapshot_sha256: String,
    pub total_sequence: u64,
    pub next_after: Option<u64>,
    pub events: Vec<ChatEvent>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::chat_sessions::timeline::TimelinePayload;

    /// Project tool calls without exposing file content or credentials.
    /// Project tool call không lộ nội dung file hoặc credential.
    #[test]
    fn safe_projection() {
        let event = TimelineEvent {
            schema_version: 1,
            event_id: "abcdef123456".into(),
            session_id: "abcdef123456".into(),
            session_sequence: 1,
            turn_sequence: 1,
            invocation_id: Some("111111111111".into()),
            request_id: Some("444444444444".into()),
            created_at: "now".into(),
            payload: TimelinePayload::ToolCall {
                tool_call_id: "222222222222".into(),
                name: "file_read".into(),
                arguments: serde_json::json!({"path":"README.md","token":"secret"}),
            },
        };
        let output = project(&event).unwrap();
        assert_eq!(output.kind, ChatEventKind::ToolStarted);
        assert_eq!(output.payload["path"], "README.md");
        assert!(output.payload.get("token").is_none());
    }
}
