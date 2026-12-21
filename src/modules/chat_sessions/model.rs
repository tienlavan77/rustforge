//! Project-bound session metadata and versioned JSONL exchanges.
//! Metadata session theo project và lượt JSONL có version.

use serde::{Deserialize, Serialize};

/// Private metadata; transcript contents never enter database columns.
/// Metadata private; nội dung hội thoại không lưu trong cột database.
#[derive(Clone, sqlx::FromRow)]
pub struct ChatSession {
    pub id: String,
    pub owner_user_id: u64,
    pub project_id: u64,
    pub profile_id: u64,
    pub profile_version: Option<u64>,
    pub title: Option<String>,
    pub status: String,
    pub message_file: String,
    pub file_sha256: Option<String>,
    pub last_sequence: u64,
    pub timeline_sequence: u64,
    pub timeline_sha256: Option<String>,
    pub timeline_pending_sha256: Option<String>,
    pub timeline_pending_sequence: Option<u64>,
    pub deleting: bool,
    pub pending_sha256: Option<String>,
    pub pending_sequence: Option<u64>,
}

/// Public metadata independent from SQL timestamps and pending recovery state.
/// Metadata public tách khỏi timestamp SQL và trạng thái recovery.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionInfo {
    pub id: String,
    pub project_id: u64,
    pub profile_id: u64,
    pub profile_version: Option<u64>,
    pub title: Option<String>,
    pub status: String,
    pub message_file: String,
    pub last_sequence: u64,
    #[serde(default)]
    pub timeline_sequence: u64,
}
impl From<ChatSession> for SessionInfo {
    /// Omit internal commit intent and owner identity from client metadata.
    /// Bỏ intent commit nội bộ và identity owner khỏi metadata client.
    fn from(row: ChatSession) -> Self {
        Self {
            id: row.id,
            project_id: row.project_id,
            profile_id: row.profile_id,
            profile_version: row.profile_version,
            title: row.title,
            status: row.status,
            message_file: row.message_file,
            last_sequence: row.last_sequence,
            timeline_sequence: row.timeline_sequence,
        }
    }
}

/// One complete or pending exchange, encoded as one physical JSONL line.
/// Một lượt hoàn chỉnh hoặc pending, encode thành một dòng JSONL vật lý.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChatTurn {
    pub schema_version: u8,
    pub sequence: u64,
    pub request_id: String,
    pub owner: ChatTurnOwner,
    pub agent: Option<ChatTurnAgent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<ChatUsage>,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
}

/// Owner text and arrival timestamp.
/// Text owner và timestamp tiếp nhận.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChatTurnOwner {
    pub content: String,
    pub created_at: String,
}

/// Completed text and actual profile snapshot used for the provider call.
/// Text hoàn chỉnh và snapshot profile thực dùng gọi provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChatTurnAgent {
    pub content: String,
    pub profile_id: u64,
    pub provider: String,
    pub model: String,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<ChatUsage>,
}

/// Normalized provider usage and ForgeRust timing for one completed turn.
/// Usage provider chuẩn hóa và timing ForgeRust của một lượt hoàn tất.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ChatUsage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_write_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_latency_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_elapsed_ms: Option<u64>,
    #[serde(default)]
    pub rounds: u64,
    #[serde(default)]
    pub round_usage: Vec<super::usage::ChatRoundUsage>,
    #[serde(default)]
    pub incomplete: bool,
}

/// Owner identity is supplied by the authenticated handler, never the DTO.
/// Identity owner do handler xác thực cấp, không từ DTO.
pub struct CreateChatSession {
    pub owner_user_id: u64,
    pub project_id: u64,
    pub profile_id: u64,
    pub title: Option<String>,
}

/// Create DTO rejecting owner or filesystem-path injection.
/// DTO tạo từ chối chèn owner hoặc path filesystem.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateRequest {
    pub project_id: u64,
    pub profile_id: u64,
    pub title: Option<String>,
}

/// Idempotent message input; retries must reuse the same request ID.
/// Input message idempotent; retry phải dùng lại request ID.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MessageRequest {
    pub content: String,
    pub request_id: String,
}

/// Session plus complete bounded transcript for reopen.
/// Session và transcript bounded đầy đủ để mở lại session.
#[derive(Serialize, Deserialize)]
pub struct SessionHistory {
    pub session: SessionInfo,
    pub turns: Vec<ChatTurn>,
    #[serde(default)]
    pub timeline_available: bool,
}
