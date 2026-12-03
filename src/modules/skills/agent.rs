//! Agent-facing skill discovery adapter bound to the shared search domain.
//! Adapter khám phá skill cho agent gắn với domain search dùng chung.

use sqlx::MySqlPool;

use super::error::SkillError;
use super::load::{SkillDocument, SkillLoadRequest, load};
use crate::modules::tools::skill_search::{SkillSearchRequest, SkillSearchResponse, search};

/// Combined bounded discovery request for search-then-load agent workflows.
/// Request discovery bounded kết hợp cho workflow agent search rồi load.
#[derive(Debug, Clone)]
pub struct AgentSkillDiscoveryRequest {
    pub project_id: Option<u64>,
    pub query: String,
    pub language: Option<String>,
    pub task: Option<String>,
    pub limit: u16,
    pub include_references: bool,
    pub reference_limit: u16,
}

/// Search skills and load one selected result with matching evidence.
/// Tìm skill và tải một kết quả được chọn với evidence tương ứng.
pub async fn discover_and_load(
    pool: &MySqlPool,
    request: AgentSkillDiscoveryRequest,
    selected_skill_id: u64,
) -> Result<SkillDocument, SkillError> {
    let response = discover(
        pool,
        request.project_id,
        request.query,
        request.language,
        request.task,
        request.limit,
    )
    .await?;
    let selected = response
        .results
        .into_iter()
        .find(|item| item.skill_id == selected_skill_id)
        .ok_or(SkillError::NotFound)?;
    load_selected(
        pool,
        SkillLoadRequest {
            skill_id: selected.skill_id,
            project_id: request.project_id,
            expected_checksum: selected.content_checksum,
            expected_revision: selected.source_revision,
            include_references: request.include_references,
            reference_limit: request.reference_limit,
        },
    )
    .await
}

/// Search skills for a server-bound project context without trusting agent scope input.
/// Tìm skill theo project context do server bind mà không tin scope từ agent.
pub async fn discover(
    pool: &MySqlPool,
    project_id: Option<u64>,
    query: String,
    language: Option<String>,
    task: Option<String>,
    limit: u16,
) -> Result<SkillSearchResponse, SkillError> {
    search(
        pool,
        SkillSearchRequest {
            project_id,
            query,
            language,
            task,
            limit,
        },
    )
    .await
}

/// Load selected skill content with server-verified identity and evidence.
/// Tải content skill được chọn với identity và evidence đã server verify.
pub async fn load_selected(
    pool: &MySqlPool,
    request: SkillLoadRequest,
) -> Result<SkillDocument, SkillError> {
    load(pool, request).await
}
