//! Realtime progress polling, live composition, and keyboard cancellation for one chat request.
//! Poll tiến độ realtime, nhập tiếp và hủy bàn phím cho một request chat.

use super::*;
use std::{collections::BTreeSet, time::Duration};
use tokio::sync::{mpsc::UnboundedSender, oneshot};

/// Restore terminal mode when the waiting scope exits.
/// Khôi phục chế độ terminal khi thoát phạm vi chờ.
struct Keyboard(bool);
impl Drop for Keyboard {
    /// Release raw input before the composer resumes.
    /// Tắt raw input trước khi composer tiếp tục.
    fn drop(&mut self) {
        if self.0 {
            let _ = disable_raw_mode();
        }
    }
}

/// Apply one keyboard event to the visible composer without sending it to the current turn.
/// Áp dụng một phím vào composer đang hiển thị nhưng không gửi vào lượt hiện tại.
fn compose_event(event: &super::input_broker::InputEvent, value: &mut String, cursor: &mut usize) {
    use super::input_broker::InputEvent;
    let super::input_broker::InputEvent::Key(key) = event else {
        if let InputEvent::Paste(text) = event {
            let text = text.replace('\r', "");
            value.insert_str(*cursor, &text);
            *cursor += text.len();
        }
        return;
    };
    match key.code {
        KeyCode::Char(ch)
            if !ch.is_control()
                && !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
        {
            value.insert(*cursor, ch);
            *cursor += ch.len_utf8();
        }
        KeyCode::Backspace if *cursor > 0 => {
            let previous = value[..*cursor]
                .chars()
                .next_back()
                .map(char::len_utf8)
                .unwrap_or(1);
            value.drain(*cursor - previous..*cursor);
            *cursor -= previous;
        }
        KeyCode::Delete if *cursor < value.len() => {
            let next = value[*cursor..]
                .chars()
                .next()
                .map(char::len_utf8)
                .unwrap_or(1);
            value.drain(*cursor..*cursor + next);
        }
        KeyCode::Left if *cursor > 0 => {
            *cursor = value[..*cursor]
                .char_indices()
                .next_back()
                .map(|(index, _)| index)
                .unwrap_or(0);
        }
        KeyCode::Right if *cursor < value.len() => {
            *cursor += value[*cursor..]
                .chars()
                .next()
                .map(char::len_utf8)
                .unwrap_or(1);
        }
        KeyCode::Home => *cursor = 0,
        KeyCode::End => *cursor = value.len(),
        _ => {}
    }
}

/// Format one durable event without touching terminal output or persistence.
/// Định dạng một event durable mà không đụng terminal output hay persistence.
pub(super) fn event_text(
    event: &crate::modules::chat_sessions::timeline::TimelineEvent,
) -> Option<String> {
    use crate::modules::chat_sessions::timeline::TimelinePayload;
    match &event.payload {
        TimelinePayload::ToolCall {
            name, arguments, ..
        } => Some(format!("\n{}\n", compact_tool_call(name, arguments))),
        TimelinePayload::ToolResult {
            summary, is_error, ..
        } => {
            let summary = compact_argument(&super::safe_chat_text(summary), 180);
            let action = if *is_error {
                "Tool thất bại"
            } else {
                "Tool hoàn tất"
            };
            Some(format!(
                "\n{} {action}\n  {summary}\n",
                if *is_error { "✗" } else { "✓" }
            ))
        }
        TimelinePayload::AssistantText { content, .. } => Some(
            super::safe_chat_text(content)
                .lines()
                .map(|line| format!("    {line}"))
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        TimelinePayload::TurnStatus { .. } | TimelinePayload::UserMessage { .. } => None,
    }
}

/// Group a call and its result by ID without including raw output bodies.
/// Gom call và result theo ID, không đưa body kết quả thô vào hiển thị.
pub(super) fn correlated_tool_block(
    event: &crate::modules::chat_sessions::timeline::TimelineEvent,
    calls: &mut std::collections::HashMap<String, String>,
) -> (Option<String>, Option<String>) {
    use crate::modules::chat_sessions::timeline::TimelinePayload;
    match &event.payload {
        TimelinePayload::ToolCall { tool_call_id, .. } => {
            let text = event_text(event).unwrap_or_default().trim_end().to_owned();
            calls.insert(tool_call_id.clone(), text.clone());
            (Some(tool_call_id.clone()), Some(text))
        }
        TimelinePayload::ToolResult {
            tool_call_id,
            summary,
            is_error,
            ..
        } => {
            let text = calls.remove(tool_call_id).map(|call| {
                let call = format!("{} {}", if *is_error { "✗" } else { "✓" }, call.trim());
                format!(
                    "{call}\n  └ {}",
                    compact_argument(&super::safe_chat_text(summary), 180)
                )
            });
            (Some(tool_call_id.clone()), text)
        }
        _ => (None, None),
    }
}

/// Return the bounded two-line activity summary for a running tool call.
/// Trả summary hoạt động hai dòng bounded cho tool call đang chạy.
pub(super) fn event_activity(
    event: &crate::modules::chat_sessions::timeline::TimelineEvent,
) -> Option<String> {
    use crate::modules::chat_sessions::timeline::TimelinePayload;
    match &event.payload {
        TimelinePayload::ToolCall {
            name, arguments, ..
        } => {
            let (action, target) = tool_activity(name, arguments);
            Some(format!("{action} · {name} · {target}"))
        }
        _ => None,
    }
}

/// Build a bounded human-readable action and target for one tool call.
/// Tạo mô tả hành động và mục tiêu ngắn gọn, an toàn cho một tool call.
fn tool_activity(name: &str, arguments: &serde_json::Value) -> (String, String) {
    let name = super::safe_chat_text(name);
    let text = |key: &str| {
        arguments
            .get(key)
            .and_then(serde_json::Value::as_str)
            .map(|value| compact_argument(value, if key == "path" { 44 } else { 96 }))
            .unwrap_or_default()
    };
    let number = |key: &str| arguments.get(key).and_then(serde_json::Value::as_u64);
    let target = match name.as_str() {
        "session_search" => format!(
            "\"{}\" · {}",
            text("query"),
            text("scope").if_empty("participated")
        ),
        "session_read" => format!(
            "{} · {}",
            text("session_id").if_empty("session hiện tại"),
            text("view").if_empty("conversation")
        ),
        "node" | "npm" => format!(
            "{} · {} · trong {}",
            text("action"),
            text("script"),
            text("cwd").if_empty(".")
        ),
        "cargo" | "git" => format!(
            "{} · {}",
            text("action"),
            text("bin").if_empty(&text("test"))
        ),
        "code_search" => format!(
            "\"{}\" · trong {}",
            text("query"),
            text("path").if_empty("project")
        ),
        "code_grep" => format!(
            "\"{}\" · trong {}",
            text("pattern"),
            text("path").if_empty("project")
        ),
        "code_read" => format!("{} · {}", text("symbol"), text("path")),
        "file_read" => {
            let range = match (number("start_line"), number("end_line")) {
                (Some(start), Some(end)) => format!("lines {start}–{end}"),
                (Some(start), None) => format!("from line {start}"),
                (None, Some(end)) => format!("through line {end}"),
                (None, None) => "bounded range".into(),
            };
            format!("{} · {range}", text("path"))
        }
        "skills_discover" => format!("{} · project + global", text("query")),
        "skills_load" => format!(
            "skill {}",
            arguments
                .get("skill_id")
                .map_or_else(|| "selected".into(), ToString::to_string)
        ),
        "skills_discover_and_load" => format!("{} · project + global", text("query")),
        "edit_begin" => "workspace mới".into(),
        "edit_status" => "workspace hiện tại".into(),
        "edit_file" | "write_file" | "delete_file" => text("path"),
        "apply_patch" => "patch bounded".into(),
        "edit_diff" => "workspace hiện tại".into(),
        "edit_review" => "generation và fingerprint".into(),
        "edit_commit" => "workspace hiện tại".into(),
        _ => generic_tool_target(arguments),
    };
    let action = match name.as_str() {
        "cargo" => "Đang chạy Cargo",
        "git" => "Đang chạy Git",
        "node" => "Đang chạy Node test",
        "npm" => "Đang chạy npm test",
        "session_search" => "Đang tìm lịch sử chat",
        "session_read" => "Đang đọc lại session",
        "code_search" => "Đang tìm code",
        "code_grep" => "Đang grep trong source",
        "code_read" => "Đang đọc symbol",
        "file_read" => "Đang đọc file",
        "skills_discover" | "skills_discover_and_load" => "Đang tìm skill phù hợp",
        "skills_load" => "Đang nạp skill",
        "edit_begin" => "Đang mở workspace chỉnh sửa",
        "edit_status" => "Đang kiểm tra workspace",
        "edit_file" | "write_file" | "delete_file" | "apply_patch" => "Đang stage thay đổi",
        "edit_diff" => "Đang tạo bản diff",
        "edit_review" => "Đang kiểm tra review",
        "edit_commit" => "Đang commit thay đổi",
        _ => "Đang xử lý tool",
    };
    (action.into(), target)
}

/// Render one tool call as compact bounded JSON-like text for the timeline.
/// Hiển thị một tool call dạng JSON ngắn gọn có giới hạn trên timeline.
fn compact_tool_call(name: &str, arguments: &serde_json::Value) -> String {
    let safe_name = super::safe_chat_text(name);
    let Some(object) = arguments.as_object() else {
        return format!("{safe_name}({})", compact_json(arguments));
    };
    let mut fields = Vec::new();
    for key in [
        "query",
        "session_id",
        "view",
        "scope",
        "path",
        "symbol",
        "pattern",
        "action",
        "cwd",
        "script",
        "files",
        "args",
        "target",
        "limit",
        "task",
    ] {
        if let Some(value) = object.get(key) {
            fields.push(format!("\"{key}\":{}", compact_json(value)));
        }
        if fields.len() >= 3 {
            break;
        }
    }
    if fields.is_empty() {
        fields.push("…".into());
    } else if fields.len() < object.len() {
        fields.push("…".into());
    }
    let rendered = format!("{safe_name}({})", fields.join(", "));
    compact_argument(&rendered, 220)
}

/// Serialize one argument to a single bounded line without dumping large values.
/// Serialize argument thành một dòng bounded, không đổ giá trị lớn.
fn compact_json(value: &serde_json::Value) -> String {
    let text = match value {
        serde_json::Value::String(value) => format!("\"{}\"", compact_argument(value, 72)),
        _ => serde_json::to_string(value).unwrap_or_else(|_| "…".into()),
    };
    compact_argument(&text, 72)
}

/// Render unknown tool arguments as a short bounded target, never as raw JSON.
/// Hiển thị target bounded cho tool bất kỳ, không đổ JSON thô ra terminal.
fn generic_tool_target(arguments: &serde_json::Value) -> String {
    let object = arguments.as_object();
    for key in [
        "path", "query", "pattern", "action", "task", "command", "target",
    ] {
        if let Some(value) = object
            .and_then(|map| map.get(key))
            .and_then(serde_json::Value::as_str)
        {
            return format!("{key} · {}", compact_argument(value, 120));
        }
    }
    if object.is_some_and(|value| !value.is_empty()) {
        return "tham số bounded".into();
    }
    "đang xử lý".into()
}

/// Bound single-line argument previews without splitting Unicode graphemes.
/// Giới hạn preview argument một dòng, không cắt giữa grapheme Unicode.
fn compact_argument(value: &str, limit: usize) -> String {
    use unicode_segmentation::UnicodeSegmentation;
    let safe = super::safe_chat_text(value)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let parts: Vec<_> = safe.graphemes(true).collect();
    if parts.len() <= limit {
        return safe;
    }
    let prefix = limit / 2;
    let suffix = limit.saturating_sub(prefix + 1);
    format!(
        "{}…{}",
        parts[..prefix].concat(),
        parts[parts.len() - suffix..].concat()
    )
}

trait EmptyFallback {
    fn if_empty(self, fallback: &str) -> String;
}

impl EmptyFallback for String {
    /// Use a safe fallback when a bounded tool argument is absent.
    /// Dùng giá trị thay thế an toàn khi thiếu argument bounded của tool.
    fn if_empty(self, fallback: &str) -> String {
        if self.is_empty() {
            fallback.into()
        } else {
            self
        }
    }
}

/// Events delivered from a background turn to the single terminal renderer.
/// Sự kiện từ lượt chạy nền gửi về renderer terminal duy nhất.
pub(super) enum LiveEvent {
    CancelResult {
        request_id: String,
        accepted: bool,
    },
    Output {
        request_id: String,
        text: String,
        final_text: bool,
        activity: Option<String>,
        append_to_response: bool,
        tool_call_id: Option<String>,
    },
    Finished {
        request_id: String,
        result: std::result::Result<ChatTurn, String>,
    },
}

/// Poll durable progress and publish events without touching terminal output.
/// Poll tiến độ durable và phát sự kiện mà không đụng trực tiếp terminal.
async fn progress_loop(
    client: &Client,
    token: &str,
    root: &str,
    project: u64,
    session: &SessionInfo,
    input: &MessageRequest,
    sender: &UnboundedSender<LiveEvent>,
    mut stop: oneshot::Receiver<()>,
) -> std::result::Result<(), String> {
    let mut after = session.timeline_sequence;
    let mut seen = BTreeSet::new();
    let mut tool_blocks = std::collections::HashMap::new();
    let sse_url = format!(
        "{root}/{}/events/stream?project_id={project}&request_id={}&after={after}",
        session.id, input.request_id
    );
    if let Ok(response) = client
        .get(&sse_url)
        .bearer_auth(token)
        .header("Accept", "text/event-stream")
        .send()
        .await
    {
        if response.status().is_success() {
            let mut bytes = response.bytes_stream();
            let mut buffer = String::new();
            loop {
                let next = tokio::select! {
                    _ = &mut stop => return Ok(()),
                    chunk = futures_util::StreamExt::next(&mut bytes) => chunk,
                };
                let Some(chunk) = next else {
                    break;
                };
                let chunk = chunk.map_err(|error| error.to_string())?;
                buffer.push_str(&String::from_utf8_lossy(&chunk));
                while let Some(index) = buffer.find("\n\n") {
                    let frame = buffer[..index].to_owned();
                    buffer.drain(..index + 2);
                    let data = frame.lines().find_map(|line| line.strip_prefix("data: "));
                    let Some(data) = data else {
                        continue;
                    };
                    let Ok(event) = serde_json::from_str::<
                        crate::modules::chat_sessions::events::ChatEvent,
                    >(data) else {
                        continue;
                    };
                    after = after.max(event.session_sequence);
                    if !seen.insert(event.event_id.clone()) {
                        continue;
                    }
                    let timeline_event = event_to_timeline(&event);
                    let Some(timeline_event) = timeline_event else {
                        continue;
                    };
                    emit_event(&timeline_event, &input.request_id, sender, &mut tool_blocks)?;
                }
            }
            return Ok(());
        }
    }
    loop {
        let final_poll = tokio::select! {
            _ = tokio::time::sleep(Duration::from_millis(180)) => false,
            _ = &mut stop => true,
        };
        let url = format!(
            "{root}/{}/progress?project_id={project}&request_id={}&after={after}",
            session.id, input.request_id
        );
        let events: Vec<crate::modules::chat_sessions::timeline::TimelineEvent> =
            request::<_, ()>(client, token, Method::GET, &url, None)
                .await
                .map_err(|error| error.to_string())?;
        for event in events {
            after = after.max(event.session_sequence);
            if seen.insert(event.event_id.clone()) {
                if event_text(&event).is_none() {
                    continue;
                }
                // `emit_event` owns correlation and must be the only place that mutates
                // `tool_blocks`; otherwise a result is consumed once here and rendered
                // a second time as a summary-only `project` line.
                emit_event(&event, &input.request_id, sender, &mut tool_blocks)?;
            }
        }
        if final_poll {
            break;
        }
    }
    Ok(())
}

/// Convert a public SSE event back into the renderer's bounded timeline shape.
/// Chuyển SSE event public về dạng timeline bounded dùng chung cho renderer.
fn event_to_timeline(
    event: &crate::modules::chat_sessions::events::ChatEvent,
) -> Option<crate::modules::chat_sessions::timeline::TimelineEvent> {
    use crate::modules::chat_sessions::timeline::TimelinePayload;
    let payload = match event.kind {
        crate::modules::chat_sessions::events::ChatEventKind::ToolStarted => {
            TimelinePayload::ToolCall {
                tool_call_id: event.payload["tool_call_id"].as_str()?.into(),
                name: event.payload["name"].as_str()?.into(),
                arguments: event.payload["arguments"].clone(),
            }
        }
        crate::modules::chat_sessions::events::ChatEventKind::ToolFinished
        | crate::modules::chat_sessions::events::ChatEventKind::ToolFailed => {
            TimelinePayload::ToolResult {
                tool_call_id: event.payload["tool_call_id"].as_str()?.into(),
                summary: event.payload["summary"].as_str()?.into(),
                content: None,
                reference: None,
                is_error: event.kind
                    == crate::modules::chat_sessions::events::ChatEventKind::ToolFailed,
            }
        }
        crate::modules::chat_sessions::events::ChatEventKind::TextDelta => {
            TimelinePayload::AssistantText {
                message: crate::modules::chat_sessions::timeline::MessageRef {
                    sequence: event.turn_sequence,
                    role: "assistant".into(),
                },
                content: event.payload["content"].as_str()?.into(),
                final_segment: event.payload["final_segment"].as_bool().unwrap_or(false),
            }
        }
        _ => return None,
    };
    Some(crate::modules::chat_sessions::timeline::TimelineEvent {
        schema_version: event.schema_version,
        event_id: event.event_id.clone(),
        session_id: event.session_id.clone(),
        session_sequence: event.session_sequence,
        turn_sequence: event.turn_sequence,
        invocation_id: event.invocation_id.clone(),
        request_id: event.request_id.clone(),
        created_at: event.created_at.clone(),
        payload,
    })
}

/// Emit one timeline event through the shared CLI renderer event contract.
/// Phát một timeline event qua contract event chung của CLI renderer.
fn emit_event(
    event: &crate::modules::chat_sessions::timeline::TimelineEvent,
    request_id: &str,
    sender: &UnboundedSender<LiveEvent>,
    tool_blocks: &mut std::collections::HashMap<String, String>,
) -> std::result::Result<(), String> {
    let text = event_text(event).ok_or_else(|| "empty renderer event".to_string())?;
    let (tool_call_id, tool_text) = correlated_tool_block(event, tool_blocks);
    sender
        .send(LiveEvent::Output {
            request_id: request_id.into(),
            text: tool_text.unwrap_or(text),
            tool_call_id,
            final_text: matches!(
                event.payload,
                crate::modules::chat_sessions::timeline::TimelinePayload::AssistantText {
                    final_segment: true,
                    ..
                }
            ),
            activity: event_activity(event),
            append_to_response: matches!(
                event.payload,
                crate::modules::chat_sessions::timeline::TimelinePayload::AssistantText { .. }
            ),
        })
        .map_err(|_| "chat renderer stopped".into())
}

/// Run one message request in the background while the main loop remains interactive.
/// Chạy một request nền trong khi vòng lặp chính vẫn nhận input liên tục.
pub(super) async fn run(
    client: Client,
    token: String,
    root: String,
    project: u64,
    session: SessionInfo,
    input: MessageRequest,
    sender: UnboundedSender<LiveEvent>,
) {
    let url = format!("{root}/{}/messages?project_id={project}", session.id);
    let request_id = input.request_id.clone();
    let send = async {
        request::<ChatTurn, _>(&client, &token, Method::POST, &url, Some(&input))
            .await
            .map_err(|error| error.to_string())
    };
    tokio::pin!(send);
    let (stop_sender, stop_receiver) = oneshot::channel();
    let mut progress = Box::pin(progress_loop(
        &client,
        &token,
        &root,
        project,
        &session,
        &input,
        &sender,
        stop_receiver,
    ));
    let result = tokio::select! {
        result = &mut send => {
            let _ = stop_sender.send(());
            let _ = (&mut progress).await;
            result
        }
        result = &mut progress => {
            let progress_error = result.err();
            let send_result = (&mut send).await;
            send_result.map_err(|error| {
                progress_error
                    .map(|progress_error| format!("{error}; progress: {progress_error}"))
                    .unwrap_or_else(|| error.to_string())
            })
        },
    };
    let _ = sender.send(LiveEvent::Finished { request_id, result });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Keep file-read activity bounded when optional line arguments are absent.
    /// Giữ mô tả file-read bounded khi thiếu line arguments tùy chọn.
    #[test]
    fn file_read_activity_has_no_null_lines() {
        let activity = tool_activity("file_read", &serde_json::json!({"path":"README.md"}));
        assert!(!activity.1.contains("null"));
        assert!(activity.1.contains("bounded range"));
    }

    /// Describe search activity with its query and relative path.
    /// Mô tả hoạt động search bằng query và path tương đối.
    #[test]
    fn search_activity_includes_target() {
        let activity = tool_activity(
            "code_search",
            &serde_json::json!({"query":"ChatSessionService","path":"src/modules"}),
        );
        assert_eq!(activity.0, "Đang tìm code");
        assert!(activity.1.contains("ChatSessionService"));
        assert!(activity.1.contains("src/modules"));
    }

    /// Keep tool results as a separate human-readable two-line timeline block.
    /// Giữ tool result thành block timeline hai dòng dễ đọc riêng biệt.
    #[test]
    fn tool_result_uses_human_readable_block() {
        use crate::modules::chat_sessions::timeline::{TimelineEvent, TimelinePayload};
        let event = TimelineEvent {
            schema_version: 1,
            event_id: "event000001".into(),
            session_id: "session0001".into(),
            session_sequence: 1,
            turn_sequence: 1,
            invocation_id: None,
            request_id: None,
            created_at: "now".into(),
            payload: TimelinePayload::ToolResult {
                tool_call_id: "call000001".into(),
                summary: "code_search · 4 results · 3 files".into(),
                content: None,
                reference: None,
                is_error: false,
            },
        };
        let rendered = event_text(&event).unwrap();
        assert!(rendered.contains("✓ Tool hoàn tất"));
        assert!(rendered.contains("  code_search · 4 results · 3 files"));
    }

    /// Keep every tool result compact even when a backend returns a long summary.
    /// Giữ mọi tool result ngắn gọn kể cả khi backend trả summary dài.
    #[test]
    fn all_tool_summaries_are_bounded() {
        use crate::modules::chat_sessions::timeline::{TimelineEvent, TimelinePayload};
        let event = TimelineEvent {
            schema_version: 1,
            event_id: "event000001".into(),
            session_id: "session0001".into(),
            session_sequence: 1,
            turn_sequence: 1,
            invocation_id: None,
            request_id: None,
            created_at: "now".into(),
            payload: TimelinePayload::ToolResult {
                tool_call_id: "call000001".into(),
                summary: "x".repeat(2_000),
                content: Some("raw body that must stay hidden".into()),
                reference: None,
                is_error: false,
            },
        };
        let text = event_text(&event).unwrap();
        assert!(text.len() < 260);
        assert!(!text.contains("raw body"));
    }
    /// Preserve the call target and bounded result inside one correlated block.
    /// Giữ mục tiêu call và result bounded trong cùng một block correlation.
    #[test]
    fn correlated_result_keeps_target_in_one_block() {
        use crate::modules::chat_sessions::timeline::{TimelineEvent, TimelinePayload};
        let mut event = TimelineEvent {
            schema_version: 1,
            event_id: "000000000001".into(),
            session_id: "000000000002".into(),
            session_sequence: 1,
            turn_sequence: 1,
            invocation_id: None,
            request_id: None,
            created_at: "fixture".into(),
            payload: TimelinePayload::ToolCall {
                tool_call_id: "call1".into(),
                name: "code_search".into(),
                arguments: serde_json::json!({"query":"keyboard input", "path":"src/cli"}),
            },
        };
        let mut calls = std::collections::HashMap::new();
        correlated_tool_block(&event, &mut calls);
        event.payload = TimelinePayload::ToolResult {
            tool_call_id: "call1".into(),
            summary: "project · 3 results".into(),
            content: Some("PRIVATE BODY".into()),
            reference: None,
            is_error: false,
        };
        let (_, result) = correlated_tool_block(&event, &mut calls);
        let text = result.unwrap();
        assert!(text.contains("✓"));
        assert!(text.contains("code_search("));
        assert!(!text.contains("forgerust.code_search("));
        assert!(text.contains("\"query\":\"keyboard input\""));
        assert!(text.contains("\"path\":\"src/cli\""));
        assert!(text.contains("  └ project · 3 results"));
        assert!(!text.contains("PRIVATE BODY"));
        assert!(!text.contains("\n\n"));
        assert!(calls.is_empty());
    }
}
