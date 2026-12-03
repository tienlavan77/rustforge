//! Authenticated HTTP adapter for project-scoped skill search.
//! Adapter HTTP đã xác thực cho skill search theo project.

use axum::{
    Json,
    extract::{Path, Query, State},
};
use serde::Deserialize;

use crate::{
    app_state::AppState,
    modules::tools::skill_search::{SkillSearchRequest, SkillSearchResponse, search},
    shared::error::AppError,
};

/// Bounded query parameters accepted by the skill search endpoint.
/// Query parameter bounded được endpoint skill search chấp nhận.
#[derive(Debug, Deserialize)]
pub struct SkillSearchQuery {
    pub query: String,
    pub language: Option<String>,
    pub task: Option<String>,
    pub limit: Option<u16>,
}

/// Search skills visible to the selected project through the shared domain.
/// Tìm skill visible với project qua domain dùng chung.
pub async fn project_search(
    State(state): State<AppState>,
    Path(project_id): Path<u64>,
    Query(query): Query<SkillSearchQuery>,
) -> Result<Json<SkillSearchResponse>, AppError> {
    state.projects.find_by_id(project_id).await?;
    let response = search(
        &state.db,
        SkillSearchRequest {
            project_id: Some(project_id),
            query: query.query,
            language: query.language,
            task: query.task,
            limit: query.limit.unwrap_or(10),
        },
    )
    .await?;
    Ok(Json(response))
}
