//! HTTP DTOs for skill ingestion without exposing database internals.
//! DTO HTTP cho ingest skill mà không lộ chi tiết database.

use serde::{Deserialize, Serialize};

/// User-provided skill ingestion payload.
/// Payload ingest skill do user cung cấp.
#[derive(Debug, Deserialize)]
pub struct SkillRequest {
    pub scope: Option<String>,
    pub project_id: Option<u64>,
    pub slug: String,
    pub name: String,
    pub description: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default)]
    pub tasks: Vec<String>,
    #[serde(default)]
    pub triggers: Vec<String>,
    #[serde(default)]
    pub priority: i32,
    #[serde(default)]
    pub precedence: Option<String>,
    pub content: String,
    #[serde(default)]
    pub references: Vec<super::model::SkillReferenceInput>,
}

/// Public result returned by skill ingestion endpoints.
/// Kết quả công khai trả về từ endpoint ingest skill.
#[derive(Debug, Serialize)]
pub struct SkillResponse {
    pub outcome: String,
    pub skill_id: u64,
    pub project_id: Option<u64>,
    pub slug: String,
    pub version: String,
    pub content_checksum: String,
    pub reference_count: usize,
}

/// Supply the stable default skill version.
/// Cung cấp version skill mặc định ổn định.
fn default_version() -> String {
    "1".into()
}
