//! Durable graph consumption and atomic publication for a single project revision.
//! Xử lý job graph bền vững và publish nguyên tử theo phiên bản của từng project.

use sqlx::{MySql, MySqlPool, Transaction};
use std::{collections::BTreeMap, time::Duration};

use super::{
    error::CodeIndexError,
    graph_resolver::{self, IndexedFile, IndexedSymbol, RustModules},
    scope::CodeIndexScope,
};

const RESOLVER: &str = "r6-conservative-v1";

#[derive(Clone)]
pub struct GraphReconciliationService {
    pool: MySqlPool,
}

impl GraphReconciliationService {
    /// Bind reconciliation to the supplied project database pool.
    /// Gắn reconciliation với pool database được chỉ định.
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    /// Reconcile the current snapshot without duplicating a published revision.
    /// Reconcile snapshot hiện tại mà không publish lặp lại cùng phiên bản.
    pub async fn reconcile_project(
        &self,
        scope: CodeIndexScope,
    ) -> Result<GraphReconciliationReport, CodeIndexError> {
        reconcile_project(&self.pool, scope).await
    }
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
struct Revision {
    index_version: u64,
    graph_version: u64,
    graph_index_version: Option<u64>,
    resolver_version: Option<String>,
}

#[derive(Debug, Clone, Copy, sqlx::FromRow)]
pub struct ReconciliationJob {
    pub id: u64,
    pub project_id: u64,
    pub base_index_version: u64,
    pub base_graph_version: u64,
    pub attempts: u32,
    pub max_attempts: u32,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize)]
pub struct GraphReconciliationReport {
    pub project_id: u64,
    pub index_version: u64,
    pub graph_version: u64,
    pub resolved: u64,
    pub ambiguous: u64,
    pub unresolved: u64,
    pub stale: u64,
    pub unsupported: u64,
}

/// Take the shared project revision lock before any file or graph write.
/// Khóa phiên bản project trước mọi thao tác ghi file hoặc graph.
pub(super) async fn lock_revision(
    tx: &mut Transaction<'_, MySql>,
    scope: CodeIndexScope,
) -> Result<(), CodeIndexError> {
    sqlx::query(
        "INSERT INTO code_index_metadata (project_id, updated_at) VALUES (?, CURRENT_TIMESTAMP(6))
                 ON DUPLICATE KEY UPDATE project_id=VALUES(project_id)",
    )
    .bind(scope.project_id())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Advance the facts revision and commit its durable graph request with the facts.
/// Tăng phiên bản facts và ghi yêu cầu graph bền vững trong cùng transaction.
pub(super) async fn facts_changed(
    tx: &mut Transaction<'_, MySql>,
    scope: CodeIndexScope,
) -> Result<(), CodeIndexError> {
    let project_id = scope.project_id();
    sqlx::query("UPDATE code_index_metadata SET index_version=index_version+1, status='stale', updated_at=CURRENT_TIMESTAMP(6) WHERE project_id=?")
        .bind(project_id).execute(&mut **tx).await?;
    sqlx::query("INSERT INTO code_graph_reconciliation_jobs
                 (project_id, scope_kind, requested_index_version, resolver_version)
                 SELECT project_id, 'project', index_version, ? FROM code_index_metadata WHERE project_id=?")
        .bind(RESOLVER).bind(project_id).execute(&mut **tx).await?;
    Ok(())
}

/// Claim one job with a new attempt token and freeze its project snapshot.
/// Nhận một job với token attempt mới và cố định snapshot của project.
pub async fn claim_job(
    pool: &MySqlPool,
    scope: CodeIndexScope,
) -> Result<Option<ReconciliationJob>, CodeIndexError> {
    for (attempt, delay) in [0, 100, 250, 500].into_iter().enumerate() {
        if delay > 0 {
            tokio::time::sleep(Duration::from_millis(delay)).await;
        }
        match claim_job_once(pool, scope).await {
            Err(CodeIndexError::LockContention(code, message)) if attempt < 3 => {
                tracing::warn!(
                    project_id = scope.project_id(),
                    attempt = attempt + 1,
                    code,
                    "Retry graph job claim"
                );
                let _ = message;
                continue;
            }
            result => return result,
        }
    }
    unreachable!("claim retry loop always returns")
}

/// Claim one reconciliation job transactionally without retry orchestration.
/// Nhận một job reconciliation trong transaction mà không điều phối retry.
async fn claim_job_once(
    pool: &MySqlPool,
    scope: CodeIndexScope,
) -> Result<Option<ReconciliationJob>, CodeIndexError> {
    let mut tx = pool.begin().await?;
    let pid = scope.project_id();
    lock_revision(&mut tx, scope).await?;
    sqlx::query("UPDATE code_graph_reconciliation_jobs
        SET status='failed', locked_at=NULL, completed_at=CURRENT_TIMESTAMP(6), error_message='Reconciliation lease exhausted'
        WHERE project_id=? AND attempts>=max_attempts AND (status='pending' OR
        (status='processing' AND (locked_at IS NULL OR locked_at < CURRENT_TIMESTAMP(6)-INTERVAL 60 SECOND)))")
        .bind(pid).execute(&mut *tx).await?;
    // Existing snapshots also need a durable request when resolver logic changes.
    sqlx::query("INSERT INTO code_graph_reconciliation_jobs
        (project_id,scope_kind,requested_index_version,resolver_version)
        SELECT m.project_id,'project',m.index_version,? FROM code_index_metadata m
        WHERE m.project_id=? AND m.index_version>0 AND (m.resolver_version IS NULL OR m.resolver_version<>?)
        AND NOT EXISTS (SELECT 1 FROM code_graph_reconciliation_jobs j WHERE j.project_id=m.project_id
        AND j.requested_index_version=m.index_version AND j.resolver_version=?)")
        .bind(RESOLVER).bind(pid).bind(RESOLVER).bind(RESOLVER).execute(&mut *tx).await?;
    let row: Option<(u64, u32, u32)> = sqlx::query_as("SELECT id, attempts, max_attempts FROM code_graph_reconciliation_jobs
        WHERE project_id=? AND attempts<max_attempts AND (status='pending' OR
        (status='processing' AND (locked_at IS NULL OR locked_at < CURRENT_TIMESTAMP(6)-INTERVAL 60 SECOND)))
        ORDER BY id DESC LIMIT 1 FOR UPDATE").bind(pid).fetch_optional(&mut *tx).await?;
    let Some((id, attempts, max_attempts)) = row else {
        tx.commit().await?;
        return Ok(None);
    };
    let revision = read_revision(&mut tx, scope).await?;
    // A project-wide claim subsumes older pending project jobs, but never active leases.
    sqlx::query("UPDATE code_graph_reconciliation_jobs SET status='superseded', completed_at=CURRENT_TIMESTAMP(6)
        WHERE project_id=? AND id<>? AND scope_kind='project' AND status='pending' AND
        (requested_index_version IS NULL OR requested_index_version<=?)")
        .bind(pid).bind(id).bind(revision.index_version).execute(&mut *tx).await?;
    sqlx::query("UPDATE code_graph_reconciliation_jobs SET status='processing', attempts=attempts+1,
        locked_at=CURRENT_TIMESTAMP(6), base_index_version=?, base_graph_version=?, resolver_version=?
        WHERE project_id=? AND id=?")
        .bind(revision.index_version).bind(revision.graph_version).bind(RESOLVER).bind(pid).bind(id)
        .execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Some(ReconciliationJob {
        id,
        project_id: pid,
        base_index_version: revision.index_version,
        base_graph_version: revision.graph_version,
        attempts: attempts + 1,
        max_attempts,
    }))
}

/// Read the current metadata while the calling transaction owns the revision lock.
/// Đọc metadata hiện tại khi transaction gọi đã giữ khóa phiên bản.
async fn read_revision(
    tx: &mut Transaction<'_, MySql>,
    scope: CodeIndexScope,
) -> Result<Revision, CodeIndexError> {
    Ok(sqlx::query_as(
        "SELECT index_version, graph_version, graph_index_version, resolver_version
        FROM code_index_metadata WHERE project_id=? FOR UPDATE",
    )
    .bind(scope.project_id())
    .fetch_one(&mut **tx)
    .await?)
}

/// Publish the current snapshot, keeping an already published revision unchanged.
/// Publish snapshot hiện tại và giữ nguyên phiên bản đã được publish.
pub async fn reconcile_project(
    pool: &MySqlPool,
    scope: CodeIndexScope,
) -> Result<GraphReconciliationReport, CodeIndexError> {
    publish(pool, scope, None).await
}

/// Publish only if the claim and both captured versions still match.
/// Chỉ publish khi token claim và cả hai phiên bản đã chụp vẫn khớp.
pub async fn publish_claim(
    pool: &MySqlPool,
    scope: CodeIndexScope,
    job: ReconciliationJob,
) -> Result<GraphReconciliationReport, CodeIndexError> {
    if job.project_id != scope.project_id() {
        return Err(CodeIndexError::ScopeViolation);
    }
    publish(pool, scope, Some(job)).await
}

/// Commit edges, metadata and the owning job receipt in one transaction.
/// Commit edges, metadata và receipt của job sở hữu trong cùng transaction.
async fn publish(
    pool: &MySqlPool,
    scope: CodeIndexScope,
    job: Option<ReconciliationJob>,
) -> Result<GraphReconciliationReport, CodeIndexError> {
    let mut tx = pool.begin().await?;
    let result = publish_in_transaction(&mut tx, scope, job).await;
    match result {
        Ok(report) => {
            tx.commit().await?;
            Ok(report)
        }
        Err(error) => {
            tx.rollback().await?;
            Err(error)
        }
    }
}

/// Validate the lease and publish a graph only for the locked facts revision.
/// Xác minh lease và chỉ publish graph của phiên bản facts đang khóa.
async fn publish_in_transaction(
    tx: &mut Transaction<'_, MySql>,
    scope: CodeIndexScope,
    job: Option<ReconciliationJob>,
) -> Result<GraphReconciliationReport, CodeIndexError> {
    lock_revision(tx, scope).await?;
    let revision = read_revision(tx, scope).await?;
    let pid = scope.project_id();
    if let Some(job) = job {
        if (job.base_index_version, job.base_graph_version)
            != (revision.index_version, revision.graph_version)
        {
            return Err(CodeIndexError::StaleSnapshot);
        }
        let owned: Option<u64> = sqlx::query_scalar(
            "SELECT id FROM code_graph_reconciliation_jobs
            WHERE project_id=? AND id=? AND status='processing' AND attempts=? FOR UPDATE",
        )
        .bind(pid)
        .bind(job.id)
        .bind(job.attempts)
        .fetch_optional(&mut **tx)
        .await?;
        if owned.is_none() {
            return Err(CodeIndexError::StaleSnapshot);
        }
    }
    let mut version = revision.graph_version;
    if revision.graph_index_version != Some(revision.index_version)
        || revision.resolver_version.as_deref() != Some(RESOLVER)
    {
        reconcile_tables(tx, pid, revision.index_version).await?;
        version = version
            .checked_add(1)
            .ok_or_else(|| CodeIndexError::Database("Graph version exhausted".into()))?;
        let update = sqlx::query(
            "UPDATE code_index_metadata SET graph_version=?, graph_index_version=?,
            resolver_version=?, status='ready', updated_at=CURRENT_TIMESTAMP(6)
            WHERE project_id=? AND index_version=? AND graph_version=?",
        )
        .bind(version)
        .bind(revision.index_version)
        .bind(RESOLVER)
        .bind(pid)
        .bind(revision.index_version)
        .bind(revision.graph_version)
        .execute(&mut **tx)
        .await?;
        if update.rows_affected() != 1 {
            return Err(CodeIndexError::StaleSnapshot);
        }
    }
    let report = counts(tx, pid, revision.index_version, version).await?;
    if let Some(job) = job {
        let encoded =
            serde_json::to_value(&report).map_err(|e| CodeIndexError::Database(e.to_string()))?;
        sqlx::query("UPDATE code_graph_reconciliation_jobs SET status='completed', locked_at=NULL,
            completed_at=CURRENT_TIMESTAMP(6), error_message=NULL, published_graph_version=?, resolution_counts=?
            WHERE project_id=? AND id=? AND attempts=? AND status='processing'")
            .bind(version).bind(encoded).bind(pid).bind(job.id).bind(job.attempts).execute(&mut **tx).await?;
    }
    Ok(report)
}

/// Consume one claim and retry only MariaDB lock errors without holding a transaction.
/// Xử lý một claim và chỉ retry lỗi khóa MariaDB sau khi trả transaction.
pub async fn process_reconciliation_once(
    pool: &MySqlPool,
    scope: CodeIndexScope,
) -> Result<bool, CodeIndexError> {
    let Some(job) = claim_job(pool, scope).await? else {
        return Ok(false);
    };
    let outcome = retry_publish(job, || publish_claim(pool, scope, job)).await;
    if let Err(error) = outcome {
        let retry_snapshot =
            matches!(error, CodeIndexError::StaleSnapshot) && job.attempts < job.max_attempts;
        sqlx::query(
            "UPDATE code_graph_reconciliation_jobs SET status=?, locked_at=NULL,
            completed_at=IF(?, NULL, CURRENT_TIMESTAMP(6)), error_message=?
            WHERE project_id=? AND id=? AND attempts=? AND status='processing'",
        )
        .bind(if retry_snapshot { "pending" } else { "failed" })
        .bind(retry_snapshot)
        .bind(error.to_string())
        .bind(job.project_id)
        .bind(job.id)
        .bind(job.attempts)
        .execute(pool)
        .await?;
        if !retry_snapshot {
            return Err(error);
        }
    }
    Ok(true)
}

/// Apply bounded retry after each failed transaction has been released.
/// Retry có giới hạn sau khi mỗi transaction lỗi đã được trả về.
async fn retry_publish<F, Fut>(
    job: ReconciliationJob,
    mut publish: F,
) -> Result<GraphReconciliationReport, CodeIndexError>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<GraphReconciliationReport, CodeIndexError>>,
{
    for (attempt, backoff) in [100, 250, 500].into_iter().enumerate() {
        match publish().await {
            Err(CodeIndexError::LockContention(code, _)) => {
                let backoff = backoff + rand::random::<u64>() % 30;
                tracing::warn!(
                    project_id = job.project_id,
                    job_id = job.id,
                    attempt = attempt + 1,
                    code,
                    backoff_ms = backoff,
                    "Retry graph publish"
                );
                tokio::time::sleep(Duration::from_millis(backoff)).await;
            }
            result => return result,
        }
    }
    publish().await
}

#[derive(sqlx::FromRow)]
struct CandidateEdge {
    id: u64,
    source_file_id: u64,
    kind: String,
    specifier: Option<String>,
    resolution_status: String,
}

/// Recompute edges from stored AST candidates on the locked project revision.
/// Tính lại edges từ candidate AST đã lưu trên phiên bản project đang khóa.
async fn reconcile_tables(
    tx: &mut Transaction<'_, MySql>,
    pid: u64,
    version: u64,
) -> Result<(), CodeIndexError> {
    let files: BTreeMap<String, IndexedFile> = sqlx::query_as::<_, IndexedFile>(
        "SELECT id,path,sha256 FROM code_index_files WHERE project_id=?",
    )
    .bind(pid)
    .fetch_all(&mut **tx)
    .await?
    .into_iter()
    .map(|file| (file.path.clone(), file))
    .collect();
    let by_id: BTreeMap<_, _> = files.values().map(|file| (file.id, file)).collect();
    let symbols: Vec<IndexedSymbol> = sqlx::query_as(
        "SELECT s.id,s.file_id,s.symbol_key,s.kind FROM code_index_symbols s JOIN code_index_files f
         ON f.id=s.file_id AND f.project_id=s.project_id WHERE s.project_id=? AND f.language='rust'")
        .bind(pid).fetch_all(&mut **tx).await?;
    let rust = RustModules::new(&files, &symbols);
    for (table, relation, target, specifier) in [
        (
            "code_index_imports",
            "import",
            "target_file_id",
            "import_name",
        ),
        (
            "code_index_dependencies",
            "dependency",
            "target_file_id",
            "target_specifier",
        ),
        (
            "code_index_calls",
            "call",
            "target_symbol_id",
            "target_specifier",
        ),
        (
            "code_index_references",
            "reference",
            "target_symbol_id",
            "target_specifier",
        ),
    ] {
        let file_edge = target == "target_file_id";
        let mut seen_dependencies = std::collections::BTreeSet::new();
        if relation == "dependency" {
            sqlx::query(
                "UPDATE code_index_dependencies SET target_file_id=NULL WHERE project_id=?",
            )
            .bind(pid)
            .execute(&mut **tx)
            .await?;
        }
        let kind = if relation == "dependency" {
            "kind"
        } else {
            "''"
        };
        let query = format!(
            "SELECT id,source_file_id,{kind} AS kind,{specifier} AS specifier,resolution_status FROM {table} WHERE project_id=? ORDER BY id"
        );
        let rows = sqlx::query_as::<_, CandidateEdge>(&query)
            .bind(pid)
            .fetch_all(&mut **tx)
            .await?;
        for edge in rows {
            let Some(source) = by_id.get(&edge.source_file_id) else {
                continue;
            };
            let expr = edge.specifier.as_deref().unwrap_or("");
            let typed = expr
                .strip_prefix("@typed:")
                .and_then(|value| value.split_once(':'))
                .map(|(_, path)| path);
            let mut method_candidates = false;
            let mut candidates = if source.path.ends_with(".rs") {
                rust.resolve(source.id, typed.unwrap_or(expr), file_edge)
            } else if file_edge
                && matches!(
                    source.path.rsplit('.').next(),
                    Some("css" | "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs")
                )
            {
                graph_resolver::file_candidates(&source.path, expr)
                    .into_iter()
                    .filter_map(|path| files.get(&path).map(|file| (file, None)))
                    .collect()
            } else {
                Vec::new()
            };
            if !file_edge && relation == "call" && candidates.is_empty() && expr.contains('.') {
                // Preserve method candidates when receiver type evidence is missing.
                // Lưu các method candidate khi thiếu bằng chứng kiểu receiver.
                if let Some(method_name) = expr.rsplit('.').next() {
                    candidates = symbols
                        .iter()
                        .filter(|symbol| {
                            symbol.kind == "method"
                                && symbol.symbol_key.ends_with(&format!("::{method_name}"))
                        })
                        .filter_map(|symbol| {
                            files
                                .values()
                                .find(|file| file.id == symbol.file_id)
                                .map(|file| (file, Some(symbol)))
                        })
                        .collect();
                    method_candidates = !candidates.is_empty();
                }
            }
            if !file_edge {
                candidates.retain(|(_, symbol)| {
                    symbol.is_some_and(|s| {
                        relation != "call"
                            || if typed.is_some() {
                                s.kind == "method"
                            } else if method_candidates {
                                matches!(s.kind.as_str(), "method" | "associated_function")
                            } else {
                                matches!(s.kind.as_str(), "function" | "associated_function")
                            }
                    })
                });
            }
            candidates.sort_by_key(|(file, symbol)| (&file.path, symbol.map(|s| s.id)));
            candidates.dedup_by_key(|(file, symbol)| (file.id, symbol.map(|s| s.id)));
            let (status, method, reason) = match candidates.len() {
                1 => (
                    "resolved",
                    Some(if typed.is_some() {
                        "typed_receiver"
                    } else if source.path.ends_with(".rs") {
                        "qualified_module_path"
                    } else {
                        "relative_module_path"
                    }),
                    None,
                ),
                2.. => ("ambiguous", None, Some("multiple_matching_targets")),
                _ if edge.resolution_status == "stale" => {
                    ("stale", None, Some("target_revision_changed"))
                }
                _ => (
                    "unresolved",
                    None,
                    Some(if !file_edge && (expr.contains('.') || typed.is_some()) {
                        "missing_type_evidence"
                    } else {
                        "semantic_evidence_required"
                    }),
                ),
            };
            let resolved = if candidates.len() == 1 {
                candidates.first().copied()
            } else {
                None
            };
            if status != "stale" {
                sqlx::query("DELETE FROM code_index_edge_candidates WHERE project_id=? AND edge_type=? AND edge_id=?")
                    .bind(pid).bind(relation).bind(edge.id).execute(&mut **tx).await?;
            }
            if status == "ambiguous" {
                for (rank, (file, symbol)) in candidates.iter().enumerate() {
                    sqlx::query("INSERT INTO code_index_edge_candidates (project_id,source_file_id,edge_type,edge_id,
                        target_file_id,target_symbol_id,target_path_snapshot,target_symbol_key_snapshot,target_sha256_snapshot,candidate_reason,candidate_rank)
                        VALUES (?,?,?,?,?,?,?,?,?,'multiple_matching_targets',?)")
                        .bind(pid).bind(source.id).bind(relation).bind(edge.id).bind(file.id).bind(symbol.map(|s|s.id))
                        .bind(&file.path).bind(symbol.map(|s| s.symbol_key.as_str())).bind(&file.sha256).bind(rank as u32+1)
                        .execute(&mut **tx).await?;
                }
            }
            let target_id = resolved.and_then(|(file, symbol)| {
                if file_edge {
                    Some(file.id)
                } else {
                    symbol.map(|s| s.id)
                }
            });
            if relation == "dependency"
                && target_id.is_some_and(|target| {
                    !seen_dependencies.insert((source.id, target, edge.kind.clone()))
                })
            {
                sqlx::query("DELETE FROM code_index_dependencies WHERE project_id=? AND id=?")
                    .bind(pid)
                    .bind(edge.id)
                    .execute(&mut **tx)
                    .await?;
                continue;
            }
            let identity = if file_edge {
                ""
            } else {
                ", target_symbol_key_snapshot=COALESCE(?,target_symbol_key_snapshot)"
            };
            let query = format!("UPDATE {table} SET {target}=?,resolution_status=?,resolution_reason=?,resolution_method=?,is_broken=?,
                 confidence=?,resolver_version=?,index_version=?,source_sha256=?,target_sha256=COALESCE(?,target_sha256),
                 target_path_snapshot=COALESCE(?,target_path_snapshot){identity} WHERE project_id=? AND id=?");
            let mut update = sqlx::query(&query)
                .bind(target_id)
                .bind(status)
                .bind(reason)
                .bind(method)
                .bind(status != "resolved")
                .bind(if status == "resolved" { "high" } else { "low" })
                .bind(RESOLVER)
                .bind(version)
                .bind(&source.sha256)
                .bind(resolved.map(|(f, _)| f.sha256.as_str()))
                .bind(resolved.map(|(f, _)| f.path.as_str()));
            if !file_edge {
                update = update.bind(resolved.and_then(|(_, s)| s.map(|s| s.symbol_key.as_str())));
            }
            update.bind(pid).bind(edge.id).execute(&mut **tx).await?;
        }
    }
    Ok(())
}

/// Count mutually exclusive statuses in the published revision.
/// Đếm các trạng thái loại trừ lẫn nhau trong phiên bản đã publish.
async fn counts(
    tx: &mut Transaction<'_, MySql>,
    pid: u64,
    index_version: u64,
    graph_version: u64,
) -> Result<GraphReconciliationReport, CodeIndexError> {
    let mut result = GraphReconciliationReport {
        project_id: pid,
        index_version,
        graph_version,
        ..Default::default()
    };
    for table in [
        "code_index_imports",
        "code_index_dependencies",
        "code_index_calls",
        "code_index_references",
    ] {
        let query = format!(
            "SELECT resolution_status, COUNT(*) FROM {table} WHERE project_id=? GROUP BY resolution_status"
        );
        for (status, count) in sqlx::query_as::<_, (String, i64)>(&query)
            .bind(pid)
            .fetch_all(&mut **tx)
            .await?
        {
            match status.as_str() {
                "resolved" => result.resolved += count as u64,
                "ambiguous" => result.ambiguous += count as u64,
                "stale" => result.stale += count as u64,
                "unsupported" => result.unsupported += count as u64,
                _ => result.unresolved += count as u64,
            }
        }
    }
    Ok(result)
}
