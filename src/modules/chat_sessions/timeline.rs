//! Canonical timeline codec, legacy projection and bounded pagination; no tool dispatch.
//! Codec timeline canonical, projection cũ và phân trang bounded; không dispatch tool.

use super::{message_store as store, model::ChatTurn};
use crate::{
    modules::files::{error::FileServiceError, service::FileService},
    shared::error::AppError,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const MAX_FILE: usize = 8 * 1024 * 1024;
const MAX_EVENT: usize = 1_100_000;
const MAX_EVENTS: usize = 20_000;

/// Typed payload prevents raw authentication headers or arbitrary execution state.
/// Payload có kiểu, không chứa header xác thực hoặc state thực thi tùy ý.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum TimelinePayload {
    UserMessage {
        #[serde(default)]
        message: MessageRef,
        #[serde(default, skip_serializing)]
        content: String,
    },
    AssistantText {
        #[serde(default)]
        message: MessageRef,
        #[serde(default, skip_serializing)]
        content: String,
        final_segment: bool,
    },
    ToolCall {
        tool_call_id: String,
        name: String,
        arguments: Value,
    },
    ToolResult {
        tool_call_id: String,
        summary: String,
        content: Option<String>,
        reference: Option<ResultReference>,
        is_error: bool,
    },
    TurnStatus {
        status: String,
        error_code: Option<String>,
    },
}

/// Reference to chat content owned by the canonical message JSONL file.
/// Tham chiếu nội dung chat do file message JSONL nguồn chính sở hữu.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct MessageRef {
    #[serde(default)]
    pub sequence: u64,
    #[serde(default)]
    pub role: String,
}

impl Default for MessageRef {
    fn default() -> Self {
        Self {
            sequence: 0,
            role: String::new(),
        }
    }
}

/// A generated, checksum-bound large result, always inside this session directory.
/// Kết quả lớn có checksum và path được sinh trong đúng thư mục session.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ResultReference {
    pub path: String,
    pub sha256: String,
    pub bytes: u64,
    pub truncated: bool,
}

/// An immutable record ordered across all turns of one chat session.
/// Record bất biến có thứ tự xuyên mọi lượt của một chat session.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TimelineEvent {
    pub schema_version: u8,
    pub event_id: String,
    pub session_id: String,
    pub session_sequence: u64,
    pub turn_sequence: u64,
    pub invocation_id: Option<String>,
    #[serde(default)]
    pub request_id: Option<String>,
    pub created_at: String,
    pub payload: TimelinePayload,
}

/// Cursor plus checksum pins every page to the same canonical snapshot.
/// Cursor cùng checksum gắn mọi trang vào cùng snapshot canonical.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimelinePage {
    pub schema_version: u8,
    pub session_id: String,
    pub snapshot_sha256: String,
    pub total_sequence: u64,
    pub next_after: Option<u64>,
    pub events: Vec<TimelineEvent>,
}

/// Return a fixed, content-free corruption diagnostic.
/// Trả chẩn đoán hỏng cố định không kèm nội dung.
#[track_caller]
pub(crate) fn corrupt() -> AppError {
    let location = std::panic::Location::caller();
    tracing::error!(
        target = "forgerust::chat::timeline",
        caller = %format!("{}:{}", location.file(), location.line()),
        "timeline validation rejected a snapshot"
    );
    AppError::Conflict("Session timeline is corrupt or incomplete".into())
}

/// Confine canonical storage to a validated generated session path.
/// Giới hạn kho canonical vào path session được sinh đã validate.
pub(crate) fn path(id: &str) -> Result<String, AppError> {
    store::validate_id(id)?;
    Ok(format!(".forgerust/messages/session-{id}/timeline.jsonl"))
}

/// Generate the only accepted large-result path for a host-issued call.
/// Sinh path kết quả lớn duy nhất được nhận cho call do host cấp.
pub(crate) fn result_path(id: &str, call: &str) -> Result<String, AppError> {
    store::validate_id(id)?;
    store::validate_id(call)?;
    Ok(format!(
        ".forgerust/messages/session-{id}/results/result-{call}.json"
    ))
}

/// Reject schema-level secret keys recursively; callers must apply tool-specific content policy too.
/// Từ chối key secret theo schema đệ quy; caller còn phải áp policy nội dung từng tool.
fn safe_arguments(value: &Value, depth: usize) -> bool {
    if depth > 16 {
        return false;
    }
    match value {
        Value::Object(map) => map.iter().all(|(key, value)| {
            !matches!(
                key.to_ascii_lowercase().as_str(),
                "authorization"
                    | "x-api-key"
                    | "api_key"
                    | "token"
                    | "access_token"
                    | "password"
                    | "secret_ref"
                    | "auth_header"
                    | "provider_credential"
            ) && safe_arguments(value, depth + 1)
        }),
        Value::Array(values) => values.iter().all(|value| safe_arguments(value, depth + 1)),
        _ => true,
    }
}

/// Validate schema, project-relative references and payload limits without rejecting multiline text.
/// Kiểm tra schema, reference tương đối và giới hạn payload, giữ text nhiều dòng.
fn validate(event: &TimelineEvent, expected: u64, session: &str) -> Result<(), AppError> {
    let base_invalid = event.schema_version != 1
        || event.session_sequence != expected
        || event.turn_sequence == 0
        || event.session_id != session
        || event.created_at.len() > 64
        || event.created_at.is_empty()
        || store::validate_id(&event.event_id).is_err()
        || store::validate_id(session).is_err()
        || event
            .invocation_id
            .as_ref()
            .is_some_and(|id| store::validate_id(id).is_err())
        || event
            .request_id
            .as_ref()
            .is_some_and(|id| store::validate_id(id).is_err());
    if base_invalid {
        tracing::error!(
            target = "forgerust::chat::timeline",
            expected_sequence = expected,
            event_sequence = event.session_sequence,
            turn_sequence = event.turn_sequence,
            event_id = %event.event_id,
            request_id = ?event.request_id,
            "timeline base validation failed"
        );
        return Err(corrupt());
    }
    let valid = match &event.payload {
        TimelinePayload::UserMessage { message, .. } => {
            message.sequence == event.turn_sequence && message.role == "user"
        }
        TimelinePayload::AssistantText { message, .. } => {
            message.sequence == event.turn_sequence && message.role == "assistant"
        }
        TimelinePayload::ToolCall {
            tool_call_id,
            name,
            arguments,
        } => {
            event.invocation_id.is_some()
                && store::validate_id(tool_call_id).is_ok()
                && crate::modules::mcp::chat_capabilities::is_chat_tool(name)
                && safe_arguments(arguments, 0)
                && serde_json::to_vec(arguments).is_ok_and(|bytes| bytes.len() <= 32768)
        }
        TimelinePayload::ToolResult {
            tool_call_id,
            summary,
            content,
            reference,
            ..
        } => {
            event.invocation_id.is_some()
                && store::validate_id(tool_call_id).is_ok()
                && summary.len() <= 4096
                && (content.is_some() ^ reference.is_some())
                && content.as_ref().is_none_or(|text| text.len() <= 1_048_576)
                && reference.as_ref().is_none_or(|r| {
                    result_path(session, tool_call_id).is_ok_and(|p| p == r.path)
                        && r.bytes <= MAX_FILE as u64
                        && r.sha256.len() == 71
                        && r.sha256.starts_with("sha256:")
                        && r.sha256[7..].bytes().all(|c| c.is_ascii_hexdigit())
                })
        }
        TimelinePayload::TurnStatus { status, error_code } => {
            matches!(
                status.as_str(),
                "pending" | "completed" | "failed" | "cancelled" | "unconfirmed"
            ) && error_code.as_ref().is_none_or(|code| {
                code.len() <= 64
                    && code
                        .bytes()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
            })
        }
    };
    if !valid {
        tracing::error!(
            target = "forgerust::chat::timeline",
            event_sequence = event.session_sequence,
            turn_sequence = event.turn_sequence,
            tool_name = match &event.payload {
                TimelinePayload::ToolCall { name, .. } => Some(name.as_str()),
                _ => None,
            },
            "timeline payload validation failed"
        );
        return Err(corrupt());
    }
    Ok(())
}

/// Verify correlation and ordering in a complete snapshot before decoding or writing.
/// Xác minh correlation và thứ tự toàn snapshot trước decode hoặc ghi.
pub(crate) fn validate_all(events: &[TimelineEvent], session: &str) -> Result<(), AppError> {
    if events.len() > MAX_EVENTS {
        return Err(corrupt());
    }
    let mut ids = BTreeSet::new();
    let mut calls = BTreeMap::new();
    let mut results = BTreeSet::new();
    let mut users = BTreeSet::new();
    let mut last_turn = 0;
    for (index, event) in events.iter().enumerate() {
        validate(event, index as u64 + 1, session)?;
        if !ids.insert(&event.event_id) {
            tracing::error!(
                target = "forgerust::chat::timeline",
                event_sequence = event.session_sequence,
                "duplicate timeline event id"
            );
            return Err(corrupt());
        }
        if event.turn_sequence < last_turn || event.turn_sequence > last_turn + 1 {
            tracing::error!(
                target = "forgerust::chat::timeline",
                event_sequence = event.session_sequence,
                turn_sequence = event.turn_sequence,
                previous_turn = last_turn,
                "timeline turn ordering failed"
            );
            return Err(corrupt());
        }
        last_turn = event.turn_sequence;
        match &event.payload {
            TimelinePayload::UserMessage { .. } => {
                if !users.insert(event.turn_sequence) {
                    tracing::error!(
                        target = "forgerust::chat::timeline",
                        event_sequence = event.session_sequence,
                        turn_sequence = event.turn_sequence,
                        "duplicate timeline user message"
                    );
                    return Err(corrupt());
                }
            }
            TimelinePayload::ToolCall { tool_call_id, .. } => {
                if calls
                    .insert(tool_call_id, (&event.invocation_id, event.turn_sequence))
                    .is_some()
                {
                    tracing::error!(target = "forgerust::chat::timeline", event_sequence = event.session_sequence, tool_call_id = %tool_call_id, "timeline tool result correlation failed");
                    return Err(corrupt());
                }
            }
            TimelinePayload::ToolResult { tool_call_id, .. } => {
                if calls.get(tool_call_id) != Some(&(&event.invocation_id, event.turn_sequence))
                    || !results.insert(tool_call_id)
                {
                    tracing::error!(target = "forgerust::chat::timeline", event_sequence = event.session_sequence, turn_sequence = event.turn_sequence, tool_call_id = %tool_call_id, "timeline tool result correlation failed");
                    return Err(corrupt());
                }
            }
            _ => {}
        }
        if !users.contains(&event.turn_sequence) {
            tracing::error!(
                target = "forgerust::chat::timeline",
                event_sequence = event.session_sequence,
                turn_sequence = event.turn_sequence,
                "timeline event appeared before its user message"
            );
            return Err(corrupt());
        }
    }
    Ok(())
}

/// Encode bounded JSONL with escaped multiline strings and no duplicate event IDs.
/// Encode JSONL bounded với string nhiều dòng escape và event ID không trùng.
pub(crate) fn encode(events: &[TimelineEvent], session: &str) -> Result<Vec<u8>, AppError> {
    validate_all(events, session)?;
    let mut bytes = Vec::new();
    for event in events {
        let line = serde_json::to_vec(event).map_err(|_| corrupt())?;
        if line.len() > MAX_EVENT || bytes.len() + line.len() + 1 > MAX_FILE {
            return Err(corrupt());
        }
        bytes.extend(line);
        bytes.push(b'\n');
    }
    Ok(bytes)
}

/// Decode complete physical lines, including a valid empty timeline.
/// Decode dòng vật lý hoàn chỉnh, gồm timeline rỗng hợp lệ.
pub(crate) fn decode(bytes: &[u8], session: &str) -> Result<Vec<TimelineEvent>, AppError> {
    if bytes.len() > MAX_FILE || (!bytes.is_empty() && !bytes.ends_with(b"\n")) {
        return Err(corrupt());
    }
    let mut events = Vec::new();
    if !bytes.is_empty() {
        for line in bytes[..bytes.len() - 1].split(|c| *c == b'\n') {
            if line.len() > MAX_EVENT || events.len() >= MAX_EVENTS {
                return Err(corrupt());
            }
            let mut event: TimelineEvent = serde_json::from_slice(line).map_err(|_| corrupt())?;
            normalize_legacy_message_ref(&mut event);
            events.push(event);
        }
    }
    validate_all(&events, session)?;
    Ok(events)
}

/// Upgrade legacy inline user/assistant events to references owned by message_file.
/// Nâng cấp event user/assistant inline cũ thành tham chiếu tới message_file.
fn normalize_legacy_message_ref(event: &mut TimelineEvent) {
    match &mut event.payload {
        TimelinePayload::UserMessage { message, .. }
            if message.sequence == 0 || message.role.is_empty() =>
        {
            *message = MessageRef {
                sequence: event.turn_sequence,
                role: "user".into(),
            };
        }
        TimelinePayload::AssistantText { message, .. }
            if message.sequence == 0 || message.role.is_empty() =>
        {
            *message = MessageRef {
                sequence: event.turn_sequence,
                role: "assistant".into(),
            };
        }
        _ => {}
    }
}

/// Deterministic identity makes old-transcript projection safe to repeat after a crash.
/// Identity xác định giúp projection transcript cũ lặp an toàn sau crash.
fn legacy_event(
    session: &str,
    turn: &ChatTurn,
    sequence: u64,
    label: &str,
    payload: TimelinePayload,
) -> TimelineEvent {
    let identity = store::hash(format!("{session}:{}:{label}", turn.request_id).as_bytes());
    TimelineEvent {
        schema_version: 1,
        event_id: identity[7..19].into(),
        session_id: session.into(),
        session_sequence: sequence,
        turn_sequence: turn.sequence,
        invocation_id: None,
        request_id: Some(turn.request_id.clone()),
        created_at: turn.owner.created_at.clone(),
        payload,
    }
}

/// Extend only missing transcript events, retaining tool/intermediate text order already persisted.
/// Chỉ thêm event transcript còn thiếu, giữ thứ tự tool/text trung gian đã lưu.
pub(crate) fn reconcile(
    events: &mut Vec<TimelineEvent>,
    turns: &[ChatTurn],
    session: &str,
) -> Result<(), AppError> {
    for turn in turns {
        let user = TimelinePayload::UserMessage {
            message: MessageRef {
                sequence: turn.sequence,
                role: "user".into(),
            },
            content: turn.owner.content.clone(),
        };
        let found = events.iter().find(|e| {
            e.turn_sequence == turn.sequence
                && matches!(e.payload, TimelinePayload::UserMessage { .. })
        });
        match found {
            Some(e) if !same_message_ref(&e.payload, &user) => return Err(corrupt()),
            Some(_) => {}
            None => events.push(legacy_event(
                session,
                turn,
                events.len() as u64 + 1,
                "user",
                user,
            )),
        }
        if let Some(agent) = &turn.agent {
            let payload = TimelinePayload::AssistantText {
                message: MessageRef {
                    sequence: turn.sequence,
                    role: "assistant".into(),
                },
                content: agent.content.clone(),
                final_segment: true,
            };
            let found = events.iter().find(|e| {
                e.turn_sequence == turn.sequence
                    && matches!(
                        e.payload,
                        TimelinePayload::AssistantText {
                            final_segment: true,
                            ..
                        }
                    )
            });
            match found {
                Some(e) if !same_message_ref(&e.payload, &payload) => return Err(corrupt()),
                Some(_) => {}
                None => events.push(legacy_event(
                    session,
                    turn,
                    events.len() as u64 + 1,
                    "assistant",
                    payload,
                )),
            }
        }
        let status = TimelinePayload::TurnStatus {
            status: turn.status.clone(),
            error_code: turn.error_code.clone(),
        };
        if !events
            .iter()
            .any(|e| e.turn_sequence == turn.sequence && e.payload == status)
        {
            events.push(legacy_event(
                session,
                turn,
                events.len() as u64 + 1,
                &turn.status,
                status,
            ));
        }
    }
    if events
        .iter()
        .any(|event| event.turn_sequence > turns.len() as u64)
    {
        return Err(corrupt());
    }
    validate_all(events, session)
}

/// Hydrate transient user/assistant text from the canonical message transcript.
/// Nạp text tạm thời của user/assistant từ transcript message canonical.
pub(crate) fn hydrate_messages(events: &mut [TimelineEvent], turns: &[ChatTurn]) {
    for event in events {
        let Some(turn) = turns
            .iter()
            .find(|turn| turn.sequence == event.turn_sequence)
        else {
            continue;
        };
        match &mut event.payload {
            TimelinePayload::UserMessage { content, .. } => {
                *content = turn.owner.content.clone();
            }
            TimelinePayload::AssistantText { content, .. } => {
                *content = turn
                    .agent
                    .as_ref()
                    .map(|agent| agent.content.clone())
                    .unwrap_or_default();
            }
            _ => {}
        }
    }
}

/// Compare persisted message references without treating transient live text as stored data.
/// So sánh tham chiếu message đã lưu, không coi text runtime là dữ liệu persisted.
fn same_message_ref(left: &TimelinePayload, right: &TimelinePayload) -> bool {
    match (left, right) {
        (
            TimelinePayload::UserMessage { message: a, .. },
            TimelinePayload::UserMessage { message: b, .. },
        ) => a == b,
        (
            TimelinePayload::AssistantText {
                message: a,
                final_segment: af,
                ..
            },
            TimelinePayload::AssistantText {
                message: b,
                final_segment: bf,
                ..
            },
        ) => a == b && af == bf,
        _ => left == right,
    }
}

/// Read bounded canonical data through FileService only.
/// Đọc dữ liệu canonical bounded chỉ qua FileService.
pub(crate) async fn read(
    files: &FileService,
    project: u64,
    id: &str,
) -> Result<Vec<u8>, FileServiceError> {
    files
        .read_file_bounded(
            project,
            &path(id).map_err(|_| FileServiceError::FileNotFound)?,
            MAX_FILE,
        )
        .await
}

/// Atomically replace one verified snapshot through FileService compare-and-swap.
/// Thay snapshot atomic qua so sánh checksum FileService.
pub(crate) async fn write(
    files: &FileService,
    project: u64,
    id: &str,
    bytes: &[u8],
    expected: Option<&str>,
) -> Result<(), AppError> {
    decode(bytes, id)?;
    files
        .write_file(project, &path(id)?, bytes, expected)
        .await
        .map(|_| ())
        .map_err(store::file_error)
}

/// Return a bounded page pinned to an exact checksum, never silently mixing snapshots.
/// Trả trang bounded gắn checksum chính xác, không trộn snapshot âm thầm.
pub(crate) fn page(
    events: &[TimelineEvent],
    session: &str,
    sha: String,
    after: u64,
    limit: usize,
    expected: Option<&str>,
) -> Result<TimelinePage, AppError> {
    if expected.is_some_and(|old| old != sha) {
        return Err(AppError::Conflict(
            "Timeline snapshot changed; reload history".into(),
        ));
    }
    if limit == 0 || limit > 100 || after > events.len() as u64 {
        return Err(AppError::BadRequest(
            "Invalid timeline cursor or limit".into(),
        ));
    }
    let mut selected = Vec::new();
    let mut bytes = 0;
    for event in events.iter().skip(after as usize).take(limit) {
        let size = serde_json::to_vec(event).map_err(|_| corrupt())?.len();
        if bytes + size > 2 * 1_048_576 && !selected.is_empty() {
            break;
        }
        bytes += size;
        selected.push(event.clone());
    }
    let end = after + selected.len() as u64;
    Ok(TimelinePage {
        schema_version: 1,
        session_id: session.into(),
        snapshot_sha256: sha,
        total_sequence: events.len() as u64,
        next_after: (end < events.len() as u64).then_some(end),
        events: selected,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn event(session: &str, sequence: u64, payload: TimelinePayload) -> TimelineEvent {
        TimelineEvent {
            schema_version: 1,
            event_id: format!("{sequence:012x}"),
            session_id: session.into(),
            session_sequence: sequence,
            turn_sequence: 1,
            invocation_id: None,
            request_id: None,
            created_at: "now".into(),
            payload,
        }
    }
    /// Round-trip multiline text and reject sequence gaps.
    /// Round-trip text nhiều dòng và từ chối gap sequence.
    #[test]
    fn timeline_roundtrip_and_sequence_guard() {
        let session = "abcdefabcdef";
        let events = vec![
            event(
                session,
                1,
                TimelinePayload::UserMessage {
                    message: MessageRef {
                        sequence: 1,
                        role: "user".into(),
                    },
                    content: "hello\nworld".into(),
                },
            ),
            event(
                session,
                2,
                TimelinePayload::AssistantText {
                    message: MessageRef {
                        sequence: 1,
                        role: "assistant".into(),
                    },
                    content: "reply".into(),
                    final_segment: true,
                },
            ),
        ];
        let bytes = encode(&events, session).unwrap();
        let decoded = decode(&bytes, session).unwrap();
        assert_eq!(
            decoded[0].payload,
            TimelinePayload::UserMessage {
                message: MessageRef {
                    sequence: 1,
                    role: "user".into()
                },
                content: String::new(),
            }
        );
        assert_eq!(
            decoded[1].payload,
            TimelinePayload::AssistantText {
                message: MessageRef {
                    sequence: 1,
                    role: "assistant".into()
                },
                content: String::new(),
                final_segment: true,
            }
        );
        let mut gap = events.clone();
        gap[1].session_sequence = 3;
        assert!(encode(&gap, session).is_err());
    }

    /// Accept numeric upstream HTTP codes produced during recovery.
    /// Chấp nhận mã HTTP upstream có chữ số được tạo trong lúc recovery.
    #[test]
    fn turn_status_accepts_numeric_upstream_error_code() {
        let session = "abcdefabcdef";
        let events = vec![
            event(
                session,
                1,
                TimelinePayload::UserMessage {
                    message: MessageRef {
                        sequence: 1,
                        role: "user".into(),
                    },
                    content: "request".into(),
                },
            ),
            event(
                session,
                2,
                TimelinePayload::TurnStatus {
                    status: "failed".into(),
                    error_code: Some("UPSTREAM_HTTP_502".into()),
                },
            ),
        ];

        assert!(encode(&events, session).is_ok());

        let mut invalid = events;
        if let TimelinePayload::TurnStatus { error_code, .. } = &mut invalid[1].payload {
            *error_code = Some("upstream_http_502".into());
        }
        assert!(encode(&invalid, session).is_err());
    }

    /// Accept legacy inline message events and normalize them to message references.
    /// Chấp nhận event inline cũ và chuẩn hóa thành tham chiếu message.
    #[test]
    fn legacy_inline_messages_are_upgraded_on_decode() {
        let session = "abcdefabcdef";
        let bytes = br#"{"schema_version":1,"event_id":"000000000001","session_id":"abcdefabcdef","session_sequence":1,"turn_sequence":1,"invocation_id":null,"request_id":null,"created_at":"now","payload":{"type":"user_message","content":"hello"}}
{"schema_version":1,"event_id":"000000000002","session_id":"abcdefabcdef","session_sequence":2,"turn_sequence":1,"invocation_id":null,"request_id":null,"created_at":"now","payload":{"type":"assistant_text","content":"reply","final_segment":true}}
"#;
        let events = decode(bytes, session).unwrap();
        assert!(
            matches!(&events[0].payload, TimelinePayload::UserMessage { message, content } if message.sequence == 1 && message.role == "user" && content == "hello")
        );
        assert!(
            matches!(&events[1].payload, TimelinePayload::AssistantText { message, content, .. } if message.sequence == 1 && message.role == "assistant" && content == "reply")
        );
    }
    /// Persist each chat tool call/result and reject unknown names and broken correlation.
    /// Lưu call/result của mọi tool chat, từ chối tên lạ và correlation sai.
    #[test]
    fn chat_tools_roundtrip_preserves_guards() {
        let session = "abcdefabcdef";
        for name in crate::modules::mcp::chat_capabilities::READ_TOOLS
            .iter()
            .chain(crate::modules::mcp::chat_capabilities::EDIT_TOOLS.iter())
            .chain(crate::modules::mcp::chat_capabilities::EXECUTION_TOOLS.iter())
            .chain(crate::modules::mcp::chat_capabilities::HISTORY_TOOLS.iter())
        {
            let mut events = vec![event(
                session,
                1,
                TimelinePayload::UserMessage {
                    message: MessageRef {
                        sequence: 1,
                        role: "user".into(),
                    },
                    content: "test tools".into(),
                },
            )];
            let mut call = event(
                session,
                2,
                TimelinePayload::ToolCall {
                    tool_call_id: "000000000abc".into(),
                    name: (*name).into(),
                    arguments: serde_json::json!({"query":"rust"}),
                },
            );
            call.invocation_id = Some("000000000def".into());
            events.push(call);
            let mut result = event(
                session,
                3,
                TimelinePayload::ToolResult {
                    tool_call_id: "000000000abc".into(),
                    summary: "success".into(),
                    content: Some("{}".into()),
                    reference: None,
                    is_error: false,
                },
            );
            result.invocation_id = Some("000000000def".into());
            events.push(result);
            let bytes = encode(&events, session).unwrap_or_else(|error| panic!("{name}: {error}"));
            let decoded = decode(&bytes, session).unwrap();
            assert!(
                matches!(&decoded[0].payload, TimelinePayload::UserMessage { message: MessageRef { sequence: 1, role }, content } if role == "user" && content.is_empty())
            );
            let mut invalid = events.clone();
            if let TimelinePayload::ToolCall { name, .. } = &mut invalid[1].payload {
                *name = "unknown_tool".into();
            }
            assert!(encode(&invalid, session).is_err());
            let mut invalid = events.clone();
            invalid[2].invocation_id = Some("000000000bad".into());
            assert!(encode(&invalid, session).is_err());
            if let TimelinePayload::ToolCall { arguments, .. } = &mut events[1].payload {
                *arguments = serde_json::json!({"api_key":"forbidden"});
            }
            assert!(encode(&events, session).is_err());
        }
    }
    /// Legacy projection is idempotent and does not fabricate tool events.
    /// Projection cũ idempotent và không bịa tool event.
    #[test]
    fn legacy_projection_is_idempotent() {
        let session = "abcdefabcdef";
        let turn = ChatTurn {
            usage: None,
            schema_version: 1,
            sequence: 1,
            request_id: "0123456789ab".into(),
            owner: super::super::model::ChatTurnOwner {
                content: "ask".into(),
                created_at: "now".into(),
            },
            agent: Some(super::super::model::ChatTurnAgent {
                content: "answer".into(),
                profile_id: 1,
                provider: "openai".into(),
                model: "fixture".into(),
                created_at: "now".into(),
                usage: None,
            }),
            status: "completed".into(),
            error_code: None,
        };
        let mut events = Vec::new();
        reconcile(&mut events, &[turn.clone()], session).unwrap();
        let first = events.clone();
        reconcile(&mut events, &[turn], session).unwrap();
        assert_eq!(events, first);
        assert!(events.iter().all(|e| !matches!(
            e.payload,
            TimelinePayload::ToolCall { .. } | TimelinePayload::ToolResult { .. }
        )));
    }
}
