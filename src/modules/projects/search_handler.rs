//! Authenticated HTTP adapter for project-scoped Code Search.
//! Adapter HTTP đã xác thực cho Code Search theo phạm vi project.
//!
//! The handler validates bounded query parameters and delegates ranking,
//! graph expansion, and evidence policy to the shared CodeSearchTool.
//! Handler kiểm tra giới hạn request và ủy quyền ranking, graph expansion,
//! cùng policy evidence cho CodeSearchTool dùng chung.

use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    time::{Duration, Instant},
};

use axum::{
    Json,
    extract::{Path, Query, State},
};
use serde::Deserialize;

use crate::{
    app_state::AppState,
    modules::tools::code_search::{SearchRequest, SearchResponse, search},
    shared::error::AppError,
};

/// Query parameters accepted by the project search endpoint.
/// Các query parameter được endpoint search project chấp nhận.
#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    pub q: String,
    pub language: Option<String>,
    pub path: Option<String>,
    pub kind: Option<String>,
    pub limit: Option<u32>,
    pub include_related: Option<bool>,
    pub relation: Option<String>,
    pub related_limit: Option<u32>,
    pub include_non_resolved: Option<bool>,
}

/// Maximum wall-clock time allowed for one HTTP search request.
/// Thời gian tối đa cho phép của một request search HTTP.
pub const SEARCH_TIMEOUT_SECS: u64 = 10;

/// Search one project through the shared deterministic CodeSearchTool.
/// Tìm kiếm trong một project qua CodeSearchTool deterministic dùng chung.
pub async fn search_project(
    State(state): State<AppState>,
    Path(project_id): Path<u64>,
    Query(query): Query<SearchQuery>,
) -> Result<Json<SearchResponse>, AppError> {
    let request = SearchRequest {
        project_id,
        query: query.q,
        language: query.language,
        path_prefix: query.path,
        kind: query.kind,
        limit: query.limit.unwrap_or(10),
        include_related: query.include_related.unwrap_or(false),
        relation: query.relation,
        related_limit: query.related_limit.unwrap_or(10),
        include_non_resolved: query.include_non_resolved.unwrap_or(false),
    };
    let started = Instant::now();
    let mut fingerprint = DefaultHasher::new();
    request.query.hash(&mut fingerprint);
    tracing::info!(project_id, query_fingerprint = %format!("{:x}", fingerprint.finish()), limit = request.limit, include_related = request.include_related, "code search request");
    let response = tokio::time::timeout(
        Duration::from_secs(SEARCH_TIMEOUT_SECS),
        search(&state.db, request),
    )
    .await
    .map_err(|_| AppError::InternalServerError("Code search request timed out".into()))??;
    tracing::info!(project_id, result_count = response.results.len(), duration_ms = started.elapsed().as_millis() as u64, index_version = ?response.index_version, graph_version = ?response.graph_version, "code search completed");
    Ok(Json(response))
}
