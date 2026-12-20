//! Agent profile records, safe responses, and request DTOs.
//! Bản ghi profile, response an toàn và DTO request.

use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize, Serializer};

/// Serialize database timestamps as stable API strings.
/// Tuần tự hóa timestamp database thành chuỗi API ổn định.
fn serialize_timestamp<S>(value: &NaiveDateTime, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    serializer.serialize_str(&value.format("%Y-%m-%dT%H:%M:%S%.f").to_string())
}

/// Internal profile record used by repository and admission.
/// Bản ghi nội bộ dùng bởi repository và admission.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct AgentProfileRecord {
    pub id: u64,
    pub name: String,
    pub enabled: bool,
    pub provider: String,
    pub gateway: String,
    pub model: String,
    pub effort: Option<String>,
    pub secret_ref: String,
    pub version: u64,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

/// Redacted profile response that never exposes secret references.
/// Response profile đã lọc, không bao giờ lộ tham chiếu secret.
#[derive(Debug, Clone, Serialize)]
pub struct AgentProfileResponse {
    pub id: u64,
    pub name: String,
    pub enabled: bool,
    pub provider: String,
    pub gateway: String,
    pub model: String,
    pub effort: Option<String>,
    pub version: u64,
    #[serde(serialize_with = "serialize_timestamp")]
    pub created_at: NaiveDateTime,
    #[serde(serialize_with = "serialize_timestamp")]
    pub updated_at: NaiveDateTime,
}

impl From<AgentProfileRecord> for AgentProfileResponse {
    /// Redact secret metadata before returning a profile response.
    /// Lọc metadata secret trước khi trả response profile.
    fn from(value: AgentProfileRecord) -> Self {
        Self {
            id: value.id,
            name: value.name,
            enabled: value.enabled,
            provider: value.provider,
            gateway: value.gateway,
            model: value.model,
            effort: value.effort,
            version: value.version,
            created_at: value.created_at,
            updated_at: value.updated_at,
        }
    }
}

/// Input used to create an agent profile.
/// Dữ liệu dùng để tạo hồ sơ agent.
#[derive(Debug, Deserialize)]
pub struct CreateAgentProfile {
    pub name: String,
    pub provider: String,
    pub gateway: String,
    pub model: String,
    pub effort: Option<String>,
    pub secret_ref: String,
    pub enabled: Option<bool>,
}

/// Full replacement input guarded by the version read by the client.
/// Dữ liệu thay thế đầy đủ, được bảo vệ bởi version client đã đọc.
#[derive(Debug, Deserialize)]
pub struct UpdateAgentProfile {
    pub name: String,
    pub provider: String,
    pub gateway: String,
    pub model: String,
    pub effort: Option<String>,
    pub secret_ref: String,
    pub enabled: bool,
    pub version: u64,
}

/// Stable, bounded page response for profile listing.
/// Response phân trang ổn định và có giới hạn.
#[derive(Debug, Serialize)]
pub struct AgentProfileList {
    pub items: Vec<AgentProfileResponse>,
    pub page: u64,
    pub limit: u64,
    pub total: u64,
}
