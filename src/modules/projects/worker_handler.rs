//! Admin handlers for project worker lifecycle operations.
//! Handler Admin cho các thao tác lifecycle worker của project.

use axum::{
    Json,
    extract::{Path, State},
};
use serde::Serialize;

use crate::{app_state::AppState, shared::error::AppError};

use super::worker_manager;

/// Response describing a worker lifecycle operation.
/// Response mô tả kết quả thao tác lifecycle worker.
#[derive(Debug, Serialize)]
pub struct WorkerActionResponse {
    pub project_id: u64,
    pub status: String,
    pub process_id: Option<u32>,
}

/// Start a worker subprocess for a project.
/// Khởi động subprocess worker cho một project.
pub async fn activate(
    State(state): State<AppState>,
    Path(project_id): Path<u64>,
) -> Result<Json<WorkerActionResponse>, AppError> {
    let pid = state.workers.start(project_id).await?;
    Ok(Json(WorkerActionResponse {
        project_id,
        status: "starting".into(),
        process_id: Some(pid),
    }))
}

/// Stop a worker subprocess for a project.
/// Dừng subprocess worker của một project.
pub async fn deactivate(
    State(state): State<AppState>,
    Path(project_id): Path<u64>,
) -> Result<Json<WorkerActionResponse>, AppError> {
    state.workers.stop(project_id).await?;
    Ok(Json(WorkerActionResponse {
        project_id,
        status: "stopped".into(),
        process_id: None,
    }))
}

/// Restart a project worker subprocess.
/// Restart subprocess worker của project.
pub async fn restart(
    State(state): State<AppState>,
    Path(project_id): Path<u64>,
) -> Result<Json<WorkerActionResponse>, AppError> {
    state.workers.stop(project_id).await?;
    let pid = state.workers.start(project_id).await?;
    Ok(Json(WorkerActionResponse {
        project_id,
        status: "starting".into(),
        process_id: Some(pid),
    }))
}

/// Return the persisted worker status for a project.
/// Trả trạng thái worker đã lưu của project.
pub async fn status(
    State(state): State<AppState>,
    Path(project_id): Path<u64>,
) -> Result<Json<WorkerActionResponse>, AppError> {
    let (status, process_id) = worker_manager::read_status(&state.db, project_id).await?;
    Ok(Json(WorkerActionResponse {
        project_id,
        status,
        process_id,
    }))
}
