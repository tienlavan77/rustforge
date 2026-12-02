//! Admin project index and exclusion API handlers.
//! Handler API Admin cho index và exclusion của project.

use axum::{
    Json,
    extract::{Path, State},
};
use serde::{Deserialize, Serialize};

use crate::{app_state::AppState, shared::error::AppError};

/// Request payload for adding or removing an exclusion pattern.
/// Payload thêm hoặc xóa pattern loại trừ.
#[derive(Debug, Deserialize)]
pub struct ExcludeRequest {
    pub path: String,
}

/// Response containing project exclusion patterns.
/// Response chứa các pattern loại trừ của project.
#[derive(Debug, Serialize)]
pub struct ExcludeResponse {
    pub project_id: u64,
    pub paths: Vec<String>,
}

/// Return configured watcher/index exclusions.
/// Trả các loại trừ watcher/index đã cấu hình.
pub async fn excludes(
    State(state): State<AppState>,
    Path(project_id): Path<u64>,
) -> Result<Json<ExcludeResponse>, AppError> {
    let paths = state
        .files
        .read_excludes(project_id)
        .await?
        .into_iter()
        .map(|item| item.pattern)
        .collect();
    Ok(Json(ExcludeResponse { project_id, paths }))
}

/// Add one watcher/index exclusion pattern.
/// Thêm một pattern loại trừ watcher/index.
pub async fn add_exclude(
    State(state): State<AppState>,
    Path(project_id): Path<u64>,
    Json(request): Json<ExcludeRequest>,
) -> Result<Json<ExcludeResponse>, AppError> {
    let paths = state
        .files
        .add_exclude(project_id, &request.path)
        .await?
        .into_iter()
        .map(|item| item.pattern)
        .collect();
    Ok(Json(ExcludeResponse { project_id, paths }))
}

/// Remove one watcher/index exclusion pattern.
/// Xóa một pattern loại trừ watcher/index.
pub async fn remove_exclude(
    State(state): State<AppState>,
    Path(project_id): Path<u64>,
    Json(request): Json<ExcludeRequest>,
) -> Result<Json<ExcludeResponse>, AppError> {
    let paths = state
        .files
        .remove_exclude(project_id, &request.path)
        .await?
        .into_iter()
        .map(|item| item.pattern)
        .collect();
    Ok(Json(ExcludeResponse { project_id, paths }))
}

/// Clear all watcher/index exclusions after an explicit confirmation.
/// Xóa toàn bộ loại trừ watcher/index sau khi xác nhận rõ ràng.
pub async fn clear_excludes(
    State(state): State<AppState>,
    Path(project_id): Path<u64>,
    Json(request): Json<serde_json::Value>,
) -> Result<Json<ExcludeResponse>, AppError> {
    if request.get("confirm").and_then(serde_json::Value::as_bool) != Some(true) {
        return Err(AppError::BadRequest("confirm=true is required".into()));
    }
    state.files.clear_excludes(project_id).await?;
    Ok(Json(ExcludeResponse {
        project_id,
        paths: Vec::new(),
    }))
}

/// Return the number of indexed files and symbols for a project.
/// Trả số lượng file và symbol đã index của project.
pub async fn index_status(
    State(state): State<AppState>,
    Path(project_id): Path<u64>,
) -> Result<Json<serde_json::Value>, AppError> {
    let files: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM code_index_files WHERE project_id = ?")
            .bind(project_id)
            .fetch_one(&state.db)
            .await
            .map_err(|error| AppError::InternalServerError(error.to_string()))?;
    let symbols: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM code_index_symbols WHERE project_id = ?")
            .bind(project_id)
            .fetch_one(&state.db)
            .await
            .map_err(|error| AppError::InternalServerError(error.to_string()))?;
    let graph_version: Option<u64> =
        sqlx::query_scalar("SELECT graph_version FROM code_index_metadata WHERE project_id = ?")
            .bind(project_id)
            .fetch_optional(&state.db)
            .await
            .map_err(|error| AppError::InternalServerError(error.to_string()))?;
    Ok(Json(
        serde_json::json!({"project_id": project_id, "files": files, "symbols": symbols, "graph_version": graph_version.unwrap_or(0)}),
    ))
}

/// List project symbols with path, range, summary and checksum evidence.
/// Liệt kê symbol project cùng path, range, summary và evidence checksum.
pub async fn index_symbols(
    State(state): State<AppState>,
    Path(project_id): Path<u64>,
) -> Result<Json<Vec<serde_json::Value>>, AppError> {
    let rows: Vec<(u64, String, String, String, String, Option<u32>, Option<u32>, Option<String>, Option<String>)> = sqlx::query_as("SELECT s.id, f.path, s.symbol_key, s.name, s.kind, s.start_line, s.end_line, s.summary, s.content_sha256 FROM code_index_symbols s JOIN code_index_files f ON f.id=s.file_id AND f.project_id=s.project_id WHERE s.project_id=? ORDER BY f.path,s.start_line,s.name")
        .bind(project_id).fetch_all(&state.db).await.map_err(|error| AppError::InternalServerError(error.to_string()))?;
    Ok(Json(rows.into_iter().map(|(id,path,key,name,kind,start,end,summary,sha)| serde_json::json!({"id":id,"path":path,"symbol_key":key,"name":name,"kind":kind,"start_line":start,"end_line":end,"summary":summary,"sha256":sha})).collect()))
}

/// List indexed files and their source checksums for a project.
/// Liệt kê file đã index và checksum source của project.
pub async fn index_files(
    State(state): State<AppState>,
    Path(project_id): Path<u64>,
) -> Result<Json<Vec<serde_json::Value>>, AppError> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT path, sha256 FROM code_index_files WHERE project_id = ? ORDER BY path",
    )
    .bind(project_id)
    .fetch_all(&state.db)
    .await
    .map_err(|error| AppError::InternalServerError(error.to_string()))?;
    Ok(Json(
        rows.into_iter()
            .map(|(path, checksum)| serde_json::json!({"path": path, "sha256": checksum}))
            .collect(),
    ))
}

/// List unresolved import/dependency edges for a project file.
/// Liệt kê import/dependency edge chưa resolve của file project.
pub async fn graph_edges(
    State(state): State<AppState>,
    Path(project_id): Path<u64>,
) -> Result<Json<Vec<serde_json::Value>>, AppError> {
    let imports: Vec<(u64, u64, Option<u64>, String, String, bool, String, Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, source_file_id, target_file_id, import_name, relation_kind, is_broken, resolution_status, resolution_reason, resolution_method, confidence FROM code_index_imports WHERE project_id = ? ORDER BY id",
    ).bind(project_id).fetch_all(&state.db).await.map_err(|error| AppError::InternalServerError(error.to_string()))?;
    let calls: Vec<(u64, u64, Option<u64>, Option<u64>, Option<u32>, bool, String, Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, source_file_id, caller_symbol_id, target_symbol_id, line, is_broken, resolution_status, resolution_reason, resolution_method, confidence FROM code_index_calls WHERE project_id = ? ORDER BY id",
    ).bind(project_id).fetch_all(&state.db).await.map_err(|error| AppError::InternalServerError(error.to_string()))?;
    let references: Vec<(u64, u64, Option<u64>, Option<u32>, bool, String, Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, source_file_id, target_symbol_id, line, is_broken, resolution_status, resolution_reason, resolution_method, confidence FROM code_index_references WHERE project_id = ? ORDER BY id",
    ).bind(project_id).fetch_all(&state.db).await.map_err(|error| AppError::InternalServerError(error.to_string()))?;
    let dependencies: Vec<(u64, u64, Option<u64>, String, bool, String, Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, source_file_id, target_file_id, kind, is_broken, resolution_status, resolution_reason, resolution_method, confidence FROM code_index_dependencies WHERE project_id = ? ORDER BY id",
    ).bind(project_id).fetch_all(&state.db).await.map_err(|error| AppError::InternalServerError(error.to_string()))?;
    let mut result = Vec::new();
    result.extend(imports.into_iter().map(|(id,source,target,name,kind,broken,status,reason,method,confidence)| serde_json::json!({"id":id,"type":"import","source_file_id":source,"target_file_id":target,"name":name,"kind":kind,"is_broken":broken,"resolution_status":status,"resolution_reason":reason,"resolution_method":method,"confidence":confidence})));
    result.extend(calls.into_iter().map(|(id,source,caller,target,line,broken,status,reason,method,confidence)| serde_json::json!({"id":id,"type":"call","source_file_id":source,"caller_symbol_id":caller,"target_symbol_id":target,"line":line,"is_broken":broken,"resolution_status":status,"resolution_reason":reason,"resolution_method":method,"confidence":confidence})));
    result.extend(references.into_iter().map(|(id,source,target,line,broken,status,reason,method,confidence)| serde_json::json!({"id":id,"type":"reference","source_file_id":source,"target_symbol_id":target,"line":line,"is_broken":broken,"resolution_status":status,"resolution_reason":reason,"resolution_method":method,"confidence":confidence})));
    result.extend(dependencies.into_iter().map(|(id,source,target,kind,broken,status,reason,method,confidence)| serde_json::json!({"id":id,"type":"dependency","source_file_id":source,"target_file_id":target,"kind":kind,"is_broken":broken,"resolution_status":status,"resolution_reason":reason,"resolution_method":method,"confidence":confidence})));
    Ok(Json(result))
}
