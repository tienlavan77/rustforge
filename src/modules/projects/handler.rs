use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};

use super::{
    dto::{ProjectListResponse, ProjectResponse},
    model::{NewProject, UpdateProject},
};
use crate::{app_state::AppState, shared::error::AppError};

/// List all projects.
/// Lấy danh sách tất cả project.
pub async fn list(State(state): State<AppState>) -> Result<Json<ProjectListResponse>, AppError> {
    let items = state
        .projects
        .find_all()
        .await?
        .into_iter()
        .map(ProjectResponse::from)
        .collect::<Vec<_>>();
    let total = items.len();
    Ok(Json(ProjectListResponse { items, total }))
}

/// Create a project through the API.
/// Tạo project qua API.
pub async fn create(
    State(state): State<AppState>,
    Json(request): Json<NewProject>,
) -> Result<(StatusCode, Json<ProjectResponse>), AppError> {
    Ok((
        StatusCode::CREATED,
        Json(ProjectResponse::from(
            state.projects.create(&request).await?,
        )),
    ))
}

/// Get a project by ID.
/// Lấy project theo ID.
pub async fn get_by_id(
    State(state): State<AppState>,
    Path(id): Path<u64>,
) -> Result<Json<ProjectResponse>, AppError> {
    Ok(Json(ProjectResponse::from(
        state.projects.find_by_id(id).await?,
    )))
}

/// Update project metadata.
/// Cập nhật metadata project.
pub async fn update(
    State(state): State<AppState>,
    Path(id): Path<u64>,
    Json(request): Json<UpdateProject>,
) -> Result<Json<ProjectResponse>, AppError> {
    Ok(Json(ProjectResponse::from(
        state.projects.update(id, &request).await?,
    )))
}

/// Delete an inactive project.
/// Xóa project không active.
pub async fn delete(
    State(state): State<AppState>,
    Path(id): Path<u64>,
) -> Result<axum::http::StatusCode, AppError> {
    state.projects.delete(id).await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}
