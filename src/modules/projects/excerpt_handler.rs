//! Admin HTTP handlers for the project `.forgerust/excerpt` policy.
//! HTTP handler Admin cho policy `.forgerust/excerpt` của project.

use axum::{
    Json,
    extract::{Path, State},
};

use super::dto_excerpt::{ExcerptPatternRequest, ExcerptPatternResponse};
use crate::{app_state::AppState, shared::error::AppError};

/// List excerpt patterns configured for a project.
/// Liệt kê pattern excerpt đã cấu hình cho project.
pub async fn list(
    State(state): State<AppState>,
    Path(project_id): Path<u64>,
) -> Result<Json<ExcerptPatternResponse>, AppError> {
    let patterns = state.files.read_excerpt(project_id).await?;
    Ok(Json(ExcerptPatternResponse {
        project_id,
        patterns: patterns.into_iter().map(|item| item.pattern).collect(),
    }))
}

/// Add an excerpt pattern as an Admin operation.
/// Thêm pattern excerpt bằng thao tác yêu cầu quyền Admin.
pub async fn add(
    State(state): State<AppState>,
    Path(project_id): Path<u64>,
    Json(request): Json<ExcerptPatternRequest>,
) -> Result<Json<ExcerptPatternResponse>, AppError> {
    let patterns = state
        .files
        .add_excerpt_pattern(project_id, &request.pattern)
        .await?;
    Ok(Json(ExcerptPatternResponse {
        project_id,
        patterns: patterns.into_iter().map(|item| item.pattern).collect(),
    }))
}

/// Remove an excerpt pattern as an Admin operation.
/// Xóa pattern excerpt bằng thao tác yêu cầu quyền Admin.
pub async fn remove(
    State(state): State<AppState>,
    Path(project_id): Path<u64>,
    Json(request): Json<ExcerptPatternRequest>,
) -> Result<Json<ExcerptPatternResponse>, AppError> {
    let patterns = state
        .files
        .remove_excerpt_pattern(project_id, &request.pattern)
        .await?;
    Ok(Json(ExcerptPatternResponse {
        project_id,
        patterns: patterns.into_iter().map(|item| item.pattern).collect(),
    }))
}
