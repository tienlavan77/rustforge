//! Project-scoped SQL retrieval for deterministic Code Search.
//! SQL truy xuất theo project cho Code Search deterministic.

use sqlx::MySqlPool;

use super::error::CodeIndexError;

/// One joined file/symbol row used by the search ranking layer.
/// Một row file/symbol đã join dùng cho tầng ranking search.
#[derive(sqlx::FromRow)]
pub struct SearchRow {
    pub path: String,
    pub language: Option<String>,
    pub file_summary: Option<String>,
    pub sha256: String,
    pub index_version: u64,
    pub symbol_key: Option<String>,
    pub name: Option<String>,
    pub kind: Option<String>,
    pub symbol_summary: Option<String>,
    pub signature: Option<String>,
    pub content_sha256: Option<String>,
    pub start_line: Option<u32>,
    pub end_line: Option<u32>,
}

/// One graph relation joined with current file/symbol evidence.
/// Một quan hệ graph kèm evidence file/symbol hiện tại.
#[derive(Debug, Clone)]
pub struct RelatedRow {
    pub edge_id: u64,
    pub path: Option<String>,
    pub symbol_key: Option<String>,
    pub relation: String,
    pub source_path: String,
    pub source_symbol_key: Option<String>,
    pub status: String,
    pub reason: Option<String>,
    pub method: Option<String>,
    pub confidence: Option<String>,
    pub source_sha256: Option<String>,
    pub target_sha256: Option<String>,
    pub target_path_snapshot: Option<String>,
    pub target_symbol_key_snapshot: Option<String>,
    pub index_version: Option<u64>,
    pub graph_version: Option<u64>,
    pub candidates: Vec<CandidateRow>,
}

/// One project-scoped candidate retained for an ambiguous graph edge.
/// Một candidate theo project được lưu lại cho graph edge mơ hồ.
#[derive(Debug, Clone)]
pub struct CandidateRow {
    pub path: Option<String>,
    pub symbol_key: Option<String>,
    pub sha256: Option<String>,
    pub reason: Option<String>,
    pub rank: Option<u32>,
}

/// Build the allowlisted relation query used by production retrieval and EXPLAIN evidence.
/// Xây dựng truy vấn quan hệ trong allowlist dùng chung cho production và evidence EXPLAIN.
pub fn related_query(relation: &str, include_non_resolved: bool) -> Option<String> {
    let (table, target_symbol, source_symbol) = match relation {
        "tests" => ("code_index_tests", "NULL", "NULL"),
        "imports" => ("code_index_imports", "NULL", "NULL"),
        "dependencies" => ("code_index_dependencies", "NULL", "NULL"),
        "calls" => (
            "code_index_calls",
            "e.target_symbol_id",
            "e.caller_symbol_id",
        ),
        "references" => ("code_index_references", "e.target_symbol_id", "NULL"),
        _ => return None,
    };
    let target_file_join = if relation == "tests" {
        "LEFT JOIN code_index_files tf ON tf.id=e.test_file_id AND tf.project_id=e.project_id"
    } else if matches!(relation, "calls" | "references") {
        "LEFT JOIN code_index_files tf ON tf.id=ts.file_id AND tf.project_id=e.project_id"
    } else {
        "LEFT JOIN code_index_files tf ON tf.id=e.target_file_id AND tf.project_id=e.project_id"
    };
    let status = if relation == "tests" {
        if include_non_resolved {
            "1=1"
        } else {
            "e.resolution_status='resolved' AND m.status='ready' AND m.graph_index_version=m.index_version AND e.index_version=m.index_version AND e.test_sha256_snapshot=tf.sha256 AND e.source_sha256_snapshot=sf.sha256"
        }
    } else if include_non_resolved {
        "1=1"
    } else {
        "e.resolution_status='resolved' AND NOT e.is_broken AND m.status='ready' AND m.graph_index_version=m.index_version AND e.index_version=m.index_version AND (e.resolver_version IS NULL OR e.resolver_version=m.resolver_version)"
    };
    let snapshots = if relation == "tests" {
        "NULL,NULL"
    } else if matches!(relation, "calls" | "references") {
        "e.target_path_snapshot,e.target_symbol_key_snapshot"
    } else {
        "e.target_path_snapshot,NULL"
    };
    let edge_evidence = if relation == "tests" {
        "e.test_sha256_snapshot,e.source_sha256_snapshot"
    } else {
        "e.source_sha256,e.target_sha256"
    };
    let relation_metadata = if relation == "tests" {
        "NULL,NULL"
    } else {
        "e.resolution_method,e.confidence"
    };
    let target_snapshot_path = if relation == "tests" {
        "NULL"
    } else {
        "e.target_path_snapshot"
    };
    Some(format!(
        "SELECT e.id,COALESCE(tf.path,{target_snapshot_path}),ts.symbol_key,sf.path,cs.symbol_key,e.resolution_status,e.resolution_reason,{relation_metadata},{edge_evidence},{snapshots},e.index_version,m.graph_version FROM {table} e JOIN code_index_files sf ON sf.id=e.source_file_id AND sf.project_id=e.project_id LEFT JOIN code_index_symbols cs ON cs.id={source_symbol} AND cs.project_id=e.project_id LEFT JOIN code_index_symbols ts ON ts.id={target_symbol} AND ts.project_id=e.project_id {target_file_join} LEFT JOIN code_index_metadata m ON m.project_id=e.project_id WHERE e.project_id=? AND sf.path=? AND {status} ORDER BY e.id LIMIT ?"
    ))
}

/// Load candidate evidence for one edge while enforcing project and edge scope.
/// Đọc evidence candidate của một edge với ràng buộc project và edge.
pub async fn fetch_edge_candidates(
    pool: &MySqlPool,
    project_id: u64,
    edge_type: &str,
    edge_id: u64,
) -> Result<Vec<CandidateRow>, CodeIndexError> {
    let rows: Vec<(
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<u32>,
    )> = sqlx::query_as(
        "SELECT target_path_snapshot,target_symbol_key_snapshot,target_sha256_snapshot,
                candidate_reason,candidate_rank
         FROM code_index_edge_candidates
         WHERE project_id=? AND edge_type=? AND edge_id=?
         ORDER BY candidate_rank ASC,target_path_snapshot ASC,
                  target_symbol_key_snapshot ASC",
    )
    .bind(project_id)
    .bind(edge_type)
    .bind(edge_id)
    .fetch_all(pool)
    .await
    .map_err(|e| CodeIndexError::Database(e.to_string()))?;
    Ok(rows
        .into_iter()
        .map(|(path, symbol_key, sha256, reason, rank)| CandidateRow {
            path,
            symbol_key,
            sha256,
            reason,
            rank,
        })
        .collect())
}

/// Query graph relations for one indexed seed path within the project scope.
/// Truy vấn quan hệ graph cho một seed path trong project scope.
pub async fn fetch_related(
    pool: &MySqlPool,
    project_id: u64,
    source_path: &str,
    relation: Option<&str>,
    include_non_resolved: bool,
    limit: u32,
) -> Result<Vec<RelatedRow>, CodeIndexError> {
    let mut out = Vec::new();
    let relations = relation
        .map(|r| vec![r])
        .unwrap_or_else(|| vec!["imports", "dependencies", "calls", "references"]);
    for rel in relations {
        let Some(q) = related_query(rel, include_non_resolved) else {
            continue;
        };
        let rows: Vec<(
            u64,
            Option<String>,
            Option<String>,
            String,
            Option<String>,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<u64>,
            Option<u64>,
        )> = sqlx::query_as(&q)
            .bind(project_id)
            .bind(source_path)
            .bind(limit)
            .fetch_all(pool)
            .await
            .map_err(|e| CodeIndexError::Database(e.to_string()))?;
        for r in rows {
            let edge_type = match rel {
                "imports" => "import",
                "dependencies" => "dependency",
                "calls" => "call",
                "references" => "reference",
                "tests" => "test",
                _ => rel,
            };
            let candidates = fetch_edge_candidates(pool, project_id, edge_type, r.0).await?;
            if r.1.is_some() || !candidates.is_empty() {
                out.push(RelatedRow {
                    path: r.1,
                    edge_id: r.0,
                    symbol_key: r.2,
                    relation: rel.to_string(),
                    source_path: r.3,
                    source_symbol_key: r.4,
                    status: r.5,
                    reason: r.6,
                    method: r.7,
                    confidence: r.8,
                    source_sha256: r.9,
                    target_sha256: r.10,
                    target_path_snapshot: r.11,
                    target_symbol_key_snapshot: r.12,
                    index_version: r.13,
                    graph_version: r.14,
                    candidates,
                });
            }
        }
    }
    Ok(out)
}

/// Read scoped indexed rows and publication metadata for one search request.
/// Đọc row index theo scope và metadata publication cho một request search.
pub async fn fetch_rows(
    pool: &MySqlPool,
    project_id: u64,
    language: Option<&str>,
    path_prefix: Option<&str>,
    kind: Option<&str>,
) -> Result<
    (
        Vec<SearchRow>,
        Option<(u64, String)>,
        Option<(u64, Option<u64>, Option<String>, String)>,
    ),
    CodeIndexError,
> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|e| CodeIndexError::Database(e.to_string()))?;
    let rows = sqlx::query_as::<_, SearchRow>("SELECT f.path,f.language,f.summary AS file_summary,f.sha256,f.index_version,s.symbol_key,s.name,s.kind,s.summary AS symbol_summary,s.signature,s.content_sha256,s.start_line,s.end_line FROM code_index_files f LEFT JOIN code_index_symbols s ON s.project_id=f.project_id AND s.file_id=f.id WHERE f.project_id=? AND (? IS NULL OR f.language=?) AND (? IS NULL OR f.path=? OR f.path LIKE ?) AND (? IS NULL OR s.kind=?)")
        .bind(project_id)
        .bind(language)
        .bind(language)
        .bind(path_prefix)
        .bind(path_prefix)
        .bind(path_prefix.map(|p| {
            if p.is_empty() || p.ends_with('/') {
                format!("{p}%")
            } else {
                format!("{p}/%")
            }
        }))
        .bind(kind)
        .bind(kind)
        .fetch_all(&mut *tx).await.map_err(|e| CodeIndexError::Database(e.to_string()))?;
    let metadata = sqlx::query_as::<_, (u64, String)>(
        "SELECT index_version,status FROM code_index_metadata WHERE project_id=?",
    )
    .bind(project_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| CodeIndexError::Database(e.to_string()))?;
    let publication = sqlx::query_as(
        "SELECT index_version,graph_version,resolver_version,status FROM code_index_metadata WHERE project_id=?",
    )
    .bind(project_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| CodeIndexError::Database(e.to_string()))?;
    tx.commit()
        .await
        .map_err(|e| CodeIndexError::Database(e.to_string()))?;
    Ok((rows, metadata, publication))
}

/// Read the current published graph revision and resolver version for a project.
/// Đọc graph revision đã publish và resolver version hiện tại của project.
pub async fn fetch_publication(
    pool: &MySqlPool,
    project_id: u64,
) -> Result<Option<(u64, Option<u64>, Option<String>, String)>, CodeIndexError> {
    sqlx::query_as(
        "SELECT index_version,graph_version,resolver_version,status FROM code_index_metadata WHERE project_id=?",
    )
    .bind(project_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| CodeIndexError::Database(e.to_string()))
}
