//! Read-only project graph projections, evidence filters, and bounded traversal.
//! Projection graph chỉ đọc theo project, lọc evidence và duyệt với giới hạn.

use std::collections::{BTreeSet, VecDeque};

use axum::{
    Json,
    extract::{Path, Query, State},
};
use serde::{Deserialize, Serialize};
use sqlx::{MySql, MySqlPool, QueryBuilder};

use crate::{app_state::AppState, shared::error::AppError};

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Filter {
    symbol: Option<String>,
    path: Option<String>,
    include_unresolved: bool,
    include_ambiguous: bool,
    include_stale: bool,
    include_unsupported: bool,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Edge {
    id: u64,
    relation: String,
    source_path: String,
    source_symbol: Option<String>,
    target_path: Option<String>,
    target_symbol: Option<String>,
    line: Option<u32>,
    end_line: Option<u32>,
    status: String,
    reason: Option<String>,
    confidence: String,
    source_sha256: Option<String>,
    target_sha256: Option<String>,
    index_version: Option<u64>,
    graph_version: Option<u64>,
    resolver_version: Option<String>,
}

#[derive(Clone, Copy)]
enum Relation {
    Callers,
    Callees,
    References,
    Dependencies,
    Imports,
    Tests,
}

/// Query only the selected project's edges, applying current revision checks to exact results.
/// Đọc edge chỉ của project đã chọn và kiểm tra phiên bản hiện tại cho kết quả exact.
async fn query_edges(
    pool: &MySqlPool,
    pid: u64,
    relation: Relation,
    filter: &Filter,
    limit: u64,
) -> Result<Vec<Edge>, AppError> {
    let (table, name, source, target, caller, line, end_line) = match relation {
        Relation::Callers | Relation::Callees => (
            "code_index_calls",
            "call",
            "e.source_file_id",
            "ts.file_id",
            "e.caller_symbol_id",
            "e.line",
            "e.source_end_line",
        ),
        Relation::References => (
            "code_index_references",
            "reference",
            "e.source_file_id",
            "ts.file_id",
            "NULL",
            "e.line",
            "e.source_end_line",
        ),
        Relation::Dependencies => (
            "code_index_dependencies",
            "dependency",
            "e.source_file_id",
            "e.target_file_id",
            "NULL",
            "NULL",
            "NULL",
        ),
        Relation::Imports => (
            "code_index_imports",
            "import",
            "e.source_file_id",
            "e.target_file_id",
            "NULL",
            "NULL",
            "e.source_end_line",
        ),
        Relation::Tests => (
            "code_index_tests",
            "test",
            "e.test_file_id",
            "e.source_file_id",
            "NULL",
            "NULL",
            "NULL",
        ),
    };
    let symbol_join = if matches!(
        relation,
        Relation::Callers | Relation::Callees | Relation::References
    ) {
        "e.target_symbol_id"
    } else {
        "NULL"
    };
    let tests = matches!(relation, Relation::Tests);
    let current = "m.graph_index_version=m.index_version AND e.index_version=m.index_version
            AND e.resolver_version=m.resolver_version AND NOT e.is_broken AND tf.id IS NOT NULL
            AND e.source_sha256=sf.sha256 AND e.target_sha256=tf.sha256";
    let status = if tests {
        "'unresolved'".into()
    } else {
        format!(
            "CASE WHEN e.resolution_status='resolved'
          AND NOT COALESCE(({current}),FALSE) THEN 'stale' ELSE e.resolution_status END"
        )
    };
    let (reason, confidence, source_sha, target_sha, index, resolver) = if tests {
        (
            "'legacy_test_mapping'",
            "'low'",
            "sf.sha256",
            "tf.sha256",
            "NULL",
            "NULL",
        )
    } else {
        (
            "e.resolution_reason",
            "e.confidence",
            "e.source_sha256",
            "e.target_sha256",
            "e.index_version",
            "e.resolver_version",
        )
    };
    let snapshot = if tests {
        "NULL"
    } else {
        "e.target_path_snapshot"
    };
    let symbol_snapshot = if matches!(
        relation,
        Relation::Callers | Relation::Callees | Relation::References
    ) {
        "e.target_symbol_key_snapshot"
    } else {
        "NULL"
    };
    let mut q = QueryBuilder::<MySql>::new(format!("SELECT * FROM (SELECT e.id,'{name}' AS relation,sf.path AS source_path,
        cs.symbol_key AS source_symbol,COALESCE(tf.path,{snapshot}) AS target_path,
        COALESCE(ts.symbol_key,{symbol_snapshot}) AS target_symbol,{line} AS line,{end_line} AS end_line,
        {status} AS status,{reason} AS reason,{confidence} AS confidence,
        {source_sha} AS source_sha256,{target_sha} AS target_sha256,{index} AS index_version,
        m.graph_version,{resolver} AS resolver_version FROM {table} e
        JOIN code_index_files sf ON sf.id={source} AND sf.project_id=e.project_id
        LEFT JOIN code_index_symbols cs ON cs.id={caller} AND cs.project_id=e.project_id AND cs.file_id=sf.id
        LEFT JOIN code_index_symbols ts ON ts.id={symbol_join} AND ts.project_id=e.project_id
        LEFT JOIN code_index_files tf ON tf.id={target} AND tf.project_id=e.project_id
        LEFT JOIN code_index_metadata m ON m.project_id=e.project_id WHERE e.project_id="));
    q.push_bind(pid).push(") edges WHERE status IN (");
    let mut statuses = q.separated(",");
    statuses.push_bind("resolved");
    for (include, status) in [
        (filter.include_unresolved, "unresolved"),
        (filter.include_ambiguous, "ambiguous"),
        (filter.include_stale, "stale"),
        (filter.include_unsupported, "unsupported"),
    ] {
        if include {
            statuses.push_bind(status);
        }
    }
    q.push(")");
    if let Some(symbol) = &filter.symbol {
        q.push(if matches!(relation, Relation::Callees) {
            " AND BINARY source_symbol="
        } else {
            " AND BINARY target_symbol="
        })
        .push_bind(symbol);
    }
    if let Some(path) = &filter.path {
        if matches!(relation, Relation::Imports | Relation::Tests) {
            q.push(" AND BINARY target_path=").push_bind(path);
        } else {
            q.push(" AND BINARY source_path=").push_bind(path);
        }
    }
    q.push(" ORDER BY id LIMIT ").push_bind(limit);
    q.build_query_as()
        .fetch_all(pool)
        .await
        .map_err(database_error)
}

/// Convert SQL failures into the common application error.
/// Chuyển lỗi SQL sang lỗi ứng dụng chung.
fn database_error(error: sqlx::Error) -> AppError {
    AppError::InternalServerError(format!("Graph projection query failed: {error}"))
}

macro_rules! relation_handler {
    ($handler:ident, $relation:ident, $en:literal, $vi:literal) => {
        #[doc=$en]
        #[doc=$vi]
        pub async fn $handler(
            State(state): State<AppState>,
            Path(pid): Path<u64>,
            Query(filter): Query<Filter>,
        ) -> Result<Json<Vec<Edge>>, AppError> {
            Ok(Json(
                query_edges(&state.db, pid, Relation::$relation, &filter, 500).await?,
            ))
        }
    };
}

relation_handler!(
    callers,
    Callers,
    "List incoming calls supported by the current graph revision.",
    "Liệt kê lời gọi đến có bằng chứng trong phiên bản graph hiện tại."
);
relation_handler!(
    callees,
    Callees,
    "List outgoing calls for the selected caller.",
    "Liệt kê lời gọi đi của caller đã chọn."
);
relation_handler!(
    references,
    References,
    "List references for the selected project symbol.",
    "Liệt kê reference cho symbol của project."
);
relation_handler!(
    dependencies,
    Dependencies,
    "List direct file dependencies.",
    "Liệt kê phụ thuộc file trực tiếp."
);
relation_handler!(
    tests,
    Tests,
    "List coverage evidence and optionally legacy test candidates.",
    "Liệt kê bằng chứng coverage và tùy chọn candidate test cũ."
);

/// Group graph impact without merging exact edges with candidates.
/// Phân nhóm tác động graph và giữ riêng edge exact với candidate.
pub async fn impact(
    State(state): State<AppState>,
    Path(pid): Path<u64>,
    Query(filter): Query<Filter>,
) -> Result<Json<serde_json::Value>, AppError> {
    if filter.path.is_none() && filter.symbol.is_none() {
        return Err(AppError::BadRequest("path or symbol is required".into()));
    }
    let file_filter = Filter {
        path: filter.path.clone(),
        include_ambiguous: filter.include_ambiguous,
        include_stale: filter.include_stale,
        ..Default::default()
    };
    let symbol_filter = Filter {
        symbol: filter.symbol.clone(),
        include_ambiguous: filter.include_ambiguous,
        include_stale: filter.include_stale,
        ..Default::default()
    };
    let mut result = serde_json::Map::new();
    let mut ambiguous = Vec::new();
    let mut stale = Vec::new();
    for (name, relation, filter, enabled) in [
        (
            "direct_importers",
            Relation::Imports,
            &file_filter,
            file_filter.path.is_some(),
        ),
        (
            "callers",
            Relation::Callers,
            &symbol_filter,
            symbol_filter.symbol.is_some(),
        ),
        (
            "references",
            Relation::References,
            &symbol_filter,
            symbol_filter.symbol.is_some(),
        ),
        (
            "tests",
            Relation::Tests,
            &file_filter,
            file_filter.path.is_some(),
        ),
    ] {
        let mut exact = Vec::new();
        if enabled {
            for edge in query_edges(&state.db, pid, relation, filter, 500).await? {
                match edge.status.as_str() {
                    "ambiguous" => ambiguous.push(edge),
                    "stale" => stale.push(edge),
                    _ => exact.push(edge),
                }
            }
        }
        result.insert(name.into(), serde_json::json!(exact));
    }
    result.insert("ambiguous_candidates".into(), serde_json::json!(ambiguous));
    result.insert("stale_edges".into(), serde_json::json!(stale));
    Ok(Json(result.into()))
}

#[derive(Deserialize)]
pub struct TraceRequest {
    root_symbol: String,
    max_depth: Option<usize>,
    max_nodes: Option<usize>,
    max_edges: Option<usize>,
    max_files: Option<usize>,
    timeout: Option<u64>,
}

/// Traverse scoped calls within bounds and report the first limit reached.
/// Duyệt lời gọi theo project trong giới hạn và báo giới hạn đầu tiên chạm tới.
pub async fn trace(
    State(state): State<AppState>,
    Path(pid): Path<u64>,
    Json(request): Json<TraceRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    let deadline = tokio::time::Instant::now()
        + std::time::Duration::from_millis(request.timeout.unwrap_or(1000).clamp(1, 5000));
    let root = tokio::time::timeout_at(
        deadline,
        sqlx::query_scalar(
            "SELECT f.path FROM code_index_symbols s
        JOIN code_index_files f ON f.id=s.file_id AND f.project_id=s.project_id
        WHERE s.project_id=? AND BINARY s.symbol_key=?",
        )
        .bind(pid)
        .bind(&request.root_symbol)
        .fetch_optional(&state.db),
    )
    .await;
    let root: Option<String> = match root {
        Ok(result) => result.map_err(database_error)?,
        Err(_) => {
            return Ok(Json(serde_json::json!({
                "root_symbol":request.root_symbol,"nodes":[],"edges":[],"truncated":true,"truncation_reason":"timeout"
            })));
        }
    };
    let root = root.ok_or(AppError::NotFound)?;
    let depth_limit = request.max_depth.unwrap_or(3).min(10);
    let node_limit = request.max_nodes.unwrap_or(100).clamp(1, 500);
    let edge_limit = request.max_edges.unwrap_or(300).clamp(1, 1000);
    let file_limit = request.max_files.unwrap_or(50).clamp(1, 200);
    let mut queue = VecDeque::from([(request.root_symbol.clone(), 0)]);
    let mut nodes = BTreeSet::from([request.root_symbol.clone()]);
    let mut files = BTreeSet::from([root]);
    let mut edges = Vec::new();
    let mut reason = None;
    'walk: while let Some((symbol, depth)) = queue.pop_front() {
        let filter = Filter {
            symbol: Some(symbol),
            ..Default::default()
        };
        let remaining = (edge_limit - edges.len() + 1) as u64;
        let batch = match tokio::time::timeout_at(
            deadline,
            query_edges(&state.db, pid, Relation::Callees, &filter, remaining),
        )
        .await
        {
            Ok(result) => result?,
            Err(_) => {
                reason = Some("timeout");
                break;
            }
        };
        if depth == depth_limit {
            if !batch.is_empty() {
                reason.get_or_insert("max_depth");
            }
            continue;
        }
        for edge in batch {
            let (Some(symbol), Some(path)) = (&edge.target_symbol, &edge.target_path) else {
                continue;
            };
            if edges.len() == edge_limit {
                reason = Some("max_edges");
                break 'walk;
            }
            if !nodes.contains(symbol) && nodes.len() == node_limit {
                reason = Some("max_nodes");
                break 'walk;
            }
            if !files.contains(path) && files.len() == file_limit {
                reason = Some("max_files");
                break 'walk;
            }
            files.insert(path.clone());
            if nodes.insert(symbol.clone()) {
                queue.push_back((symbol.clone(), depth + 1));
            }
            edges.push(edge);
        }
    }
    Ok(Json(
        serde_json::json!({"root_symbol":request.root_symbol,"nodes":nodes,"edges":edges,"truncated":reason.is_some(),"truncation_reason":reason}),
    ))
}

/// List the retained targets for an ambiguous edge in the requested project.
/// Liệt kê các đích lưu lại của một edge mơ hồ trong project được yêu cầu.
pub async fn candidates(
    State(state): State<AppState>,
    Path((pid, relation, id)): Path<(u64, String, u64)>,
) -> Result<Json<Vec<serde_json::Value>>, AppError> {
    let rows: Vec<(String, Option<String>, String, String, u32)> = sqlx::query_as(
        "SELECT target_path_snapshot,target_symbol_key_snapshot,
        target_sha256_snapshot,candidate_reason,candidate_rank FROM code_index_edge_candidates
        WHERE project_id=? AND edge_type=? AND edge_id=? ORDER BY candidate_rank LIMIT 500",
    )
    .bind(pid)
    .bind(&relation)
    .bind(id)
    .fetch_all(&state.db)
    .await
    .map_err(database_error)?;
    Ok(Json(rows.into_iter().map(|(path,symbol,sha,reason,rank)|serde_json::json!({"path":path,"symbol":symbol,"sha256":sha,"reason":reason,"rank":rank})).collect()))
}
