//! Project-scoped read-only code search and symbol reading HTTP handlers.
//! Handler HTTP tìm kiếm và đọc symbol read-only theo project.

use axum::{
    Json,
    extract::{Path, State},
};
use serde::Deserialize;

use crate::{
    app_state::AppState,
    modules::tools::{code_read, code_search},
    shared::error::AppError,
};

/// Request body for deterministic project code search.
/// Body request cho tìm kiếm code deterministic theo project.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CodeSearchRequest {
    pub query: String,
    pub language: Option<String>,
    pub path: Option<String>,
    pub kind: Option<String>,
    pub limit: Option<u32>,
    pub include_related: Option<bool>,
    pub relation: Option<String>,
    pub related_limit: Option<u32>,
    pub include_non_resolved: Option<bool>,
}

/// Request body for bounded indexed symbol reading.
/// Body request cho đọc symbol indexed có giới hạn.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CodeReadRequest {
    pub path: String,
    pub symbol: String,
    pub expected_sha256: Option<String>,
}

/// Search the authorized project index through the shared domain path.
/// Tìm index project đã được authorize qua domain path dùng chung.
pub async fn search(
    State(state): State<AppState>,
    Path(project_id): Path<u64>,
    Json(request): Json<CodeSearchRequest>,
) -> Result<Json<code_search::SearchResponse>, AppError> {
    let response = code_search::search(
        &state.db,
        code_search::SearchRequest {
            project_id,
            query: request.query,
            language: request.language,
            path_prefix: request.path,
            kind: request.kind,
            limit: request.limit.unwrap_or(10),
            include_related: request.include_related.unwrap_or(false),
            relation: request.relation,
            related_limit: request.related_limit.unwrap_or(10),
            include_non_resolved: request.include_non_resolved.unwrap_or(false),
        },
    )
    .await
    .map_err(|error| AppError::BadRequest(error.to_string()))?;
    Ok(Json(response))
}

/// Read an indexed symbol through FileService and the shared bounded cache.
/// Đọc symbol indexed qua FileService và cache bounded dùng chung.
pub async fn read(
    State(state): State<AppState>,
    Path(project_id): Path<u64>,
    Json(request): Json<CodeReadRequest>,
) -> Result<Json<code_read::ReadCodeResponse>, AppError> {
    let response = code_read::read_indexed_symbol_with_cache(
        &state.files,
        &state.code_cache,
        project_id,
        &request.path,
        &request.symbol,
        request.expected_sha256,
    )
    .await
    .map_err(|error| AppError::BadRequest(error.to_string()))?;
    Ok(Json(response))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reject unknown fields so API callers cannot smuggle project or root overrides.
    /// Từ chối field lạ để caller không chèn override project hoặc root.
    #[test]
    fn request_contract_rejects_scope_overrides() {
        let result = serde_json::from_str::<CodeSearchRequest>(r#"{"query":"x","project_id":99}"#);
        assert!(result.is_err());
        let result = serde_json::from_str::<CodeReadRequest>(
            r#"{"path":"src/lib.rs","symbol":"x","root":"/tmp"}"#,
        );
        assert!(result.is_err());
    }
}
