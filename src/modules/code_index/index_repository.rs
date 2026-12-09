//! Transactional persistence for project-scoped file and symbol indexes.
//! Persistence transaction cho file và symbol index theo project scope.

use sqlx::MySqlPool;

use super::{
    error::CodeIndexError,
    file_scanner::ScannedFile,
    graph_reconciliation::{facts_changed, lock_revision},
    model::SymbolIndex,
    scope::CodeIndexScope,
};

/// Replace one file's index projection while enforcing its project scope.
/// Thay projection index của một file và bắt buộc project scope.
pub async fn replace_file(
    scope: CodeIndexScope,
    pool: &MySqlPool,
    scanned: &ScannedFile,
) -> Result<(), CodeIndexError> {
    retry_projection(|| replace_file_once(scope, pool, scanned)).await
}

/// Retry a file projection only for transient MariaDB contention errors.
/// Retry projection file chỉ với lỗi tranh chấp MariaDB tạm thời.
pub(crate) async fn retry_projection<F, Fut>(mut attempt_fn: F) -> Result<(), CodeIndexError>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<(), CodeIndexError>>,
{
    for (attempt, delay) in [0, 100, 250, 500].into_iter().enumerate() {
        if delay > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(
                delay + rand::random::<u64>() % 30,
            ))
            .await;
        }
        match attempt_fn().await {
            Err(CodeIndexError::LockContention(code, message)) if attempt < 3 => {
                tracing::warn!(
                    attempt = attempt + 1,
                    error_code = code,
                    "Retry file index projection"
                );
                let _ = message;
            }
            result => return result,
        }
    }
    attempt_fn().await
}

/// Commit one file projection transaction without retry orchestration.
/// Ghi một transaction projection file mà không điều phối retry.
async fn replace_file_once(
    scope: CodeIndexScope,
    pool: &MySqlPool,
    scanned: &ScannedFile,
) -> Result<(), CodeIndexError> {
    tracing::debug!(path = %scanned.path, tests_count = scanned.parse_result.tests.len(), "Index projection received parsed test candidates");
    let mut transaction = pool.begin().await?;
    lock_revision(&mut transaction, scope).await?;
    let prior: Option<(u64, String)> = sqlx::query_as(
        "SELECT id, sha256 FROM code_index_files WHERE project_id=? AND BINARY path=?",
    )
    .bind(scope.project_id())
    .bind(&scanned.path)
    .fetch_optional(&mut *transaction)
    .await?;
    if let Some((id, checksum)) = prior {
        if checksum == scanned.checksum {
            let has_stale_test_relation: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM code_index_tests WHERE project_id=? AND test_file_id=? AND resolution_status='stale'",
            )
            .bind(scope.project_id())
            .bind(id)
            .fetch_one(&mut *transaction)
            .await
            .map_err(db_error)?;
            if has_stale_test_relation == 0 {
                transaction.commit().await?;
                return Ok(());
            }
        }
        invalidate_dependents(&mut transaction, scope, id).await?;
        invalidate_test_relations(&mut transaction, scope, id).await?;
    }
    let language = language_for_path(&scanned.path);
    sqlx::query("INSERT INTO code_index_files (project_id, path, language, sha256, size_bytes, summary, indexed_at, index_version) VALUES (?, ?, ?, ?, ?, ?, CURRENT_TIMESTAMP(6), 1) ON DUPLICATE KEY UPDATE language=VALUES(language), sha256=VALUES(sha256), size_bytes=VALUES(size_bytes), summary=VALUES(summary), indexed_at=CURRENT_TIMESTAMP(6), index_version=index_version+1")
        .bind(scope.project_id()).bind(&scanned.path).bind(language).bind(&scanned.checksum).bind(scanned.size_bytes as u64).bind(&scanned.parse_result.file_summary)
        .execute(&mut *transaction).await.map_err(db_error)?;
    let file_id: u64 = sqlx::query_scalar(
        "SELECT id FROM code_index_files WHERE project_id = ? AND path = ? LIMIT 1",
    )
    .bind(scope.project_id())
    .bind(&scanned.path)
    .fetch_one(&mut *transaction)
    .await
    .map_err(db_error)?;
    sqlx::query("DELETE FROM code_index_symbols WHERE project_id = ? AND file_id = ?")
        .bind(scope.project_id())
        .bind(file_id)
        .execute(&mut *transaction)
        .await
        .map_err(db_error)?;
    delete_file_edges(&mut transaction, scope, file_id).await?;
    delete_semantic_facts(&mut transaction, scope, file_id).await?;
    for symbol in &scanned.parse_result.symbols {
        insert_symbol(&mut transaction, scope, file_id, symbol, &scanned.checksum).await?;
    }
    if language == Some("rust") {
        // Match parent keys in the same file, independently of declaration order.
        let symbols: Vec<(u64, String)> = sqlx::query_as(
            "SELECT id, symbol_key FROM code_index_symbols WHERE project_id=? AND file_id=?",
        )
        .bind(scope.project_id())
        .bind(file_id)
        .fetch_all(&mut *transaction)
        .await?;
        let ids: std::collections::BTreeMap<_, _> = symbols
            .iter()
            .map(|(id, key)| (key.as_str(), *id))
            .collect();
        for (id, key) in &symbols {
            let parent = key.rsplit_once("::").and_then(|(key, _)| {
                ids.get(key).copied().or_else(|| {
                    let (module, type_and_trait) = key.split_once("::<")?;
                    let (ty, _) = type_and_trait.split_once(" as ")?;
                    ids.get(format!("{module}::{ty}").as_str()).copied()
                })
            });
            let module = scanned
                .parse_result
                .symbols
                .iter()
                .filter(|s| {
                    s.kind == "module"
                        && key
                            .strip_prefix(&s.symbol_key)
                            .is_some_and(|rest| rest.starts_with("::"))
                })
                .max_by_key(|s| s.symbol_key.len())
                .map_or(scanned.path.as_str(), |s| s.symbol_key.as_str());
            sqlx::query("UPDATE code_index_symbols SET language='rust',parent_symbol_id=?,module_path=? WHERE project_id=? AND file_id=? AND id=?")
                .bind(parent).bind(module).bind(scope.project_id()).bind(file_id).bind(id)
                .execute(&mut *transaction).await?;
        }
    }
    for scope_fact in &scanned.parse_result.scopes {
        sqlx::query("INSERT INTO code_index_scopes (project_id, file_id, scope_kind, name, start_line, end_line) VALUES (?, ?, ?, ?, ?, ?)")
            .bind(scope.project_id()).bind(file_id).bind(&scope_fact.kind).bind(&scope_fact.name)
            .bind(scope_fact.start_line).bind(scope_fact.end_line).execute(&mut *transaction).await.map_err(db_error)?;
    }
    for binding in &scanned.parse_result.bindings {
        sqlx::query("INSERT INTO code_index_bindings (project_id, file_id, local_name, binding_kind, target_module, target_name, source_line, resolution_status) VALUES (?, ?, ?, ?, ?, ?, ?, 'unresolved')")
            .bind(scope.project_id()).bind(file_id).bind(&binding.local_name).bind(&binding.binding_kind)
            .bind(&binding.target_module).bind(&binding.target_name).bind(binding.line)
            .execute(&mut *transaction).await.map_err(db_error)?;
    }
    for edge in &scanned.parse_result.imports {
        sqlx::query("INSERT INTO code_index_imports (project_id, source_file_id, import_name, relation_kind, is_broken, source_end_line) VALUES (?, ?, ?, ?, TRUE, ?)")
            .bind(scope.project_id()).bind(file_id).bind(edge.target.as_deref().unwrap_or(&edge.name))
            .bind(&edge.kind).bind(edge.line).execute(&mut *transaction).await?;
        sqlx::query("INSERT INTO code_index_dependencies (project_id, source_file_id, kind, is_broken, target_specifier) VALUES (?, ?, ?, TRUE, ?)")
            .bind(scope.project_id()).bind(file_id).bind("module_dependency").bind(edge.target.as_deref().unwrap_or(&edge.name))
            .execute(&mut *transaction).await?;
    }
    for edge in &scanned.parse_result.dependencies {
        sqlx::query("INSERT INTO code_index_dependencies (project_id, source_file_id, kind, is_broken, target_specifier) VALUES (?, ?, ?, TRUE, ?)")
            .bind(scope.project_id()).bind(file_id).bind(&edge.kind).bind(edge.target.as_deref().unwrap_or(&edge.name))
            .execute(&mut *transaction).await?;
    }
    for edge in &scanned.parse_result.calls {
        let caller = resolve_caller(&mut transaction, scope, file_id, edge.line).await?;
        sqlx::query("INSERT INTO code_index_calls (project_id, source_file_id, caller_symbol_id, line, is_broken, target_specifier) VALUES (?, ?, ?, ?, TRUE, ?)")
            .bind(scope.project_id()).bind(file_id).bind(caller).bind(edge.line)
            .bind(edge.target.as_deref().unwrap_or(&edge.name)).execute(&mut *transaction).await?;
    }
    for edge in &scanned.parse_result.references {
        sqlx::query("INSERT INTO code_index_references (project_id, source_file_id, line, is_broken, target_specifier) VALUES (?, ?, ?, TRUE, ?)")
            .bind(scope.project_id()).bind(file_id).bind(edge.line)
            .bind(edge.target.as_deref().unwrap_or(&edge.name)).execute(&mut *transaction).await?;
    }
    delete_removed_test_relations(
        &mut transaction,
        scope,
        file_id,
        &scanned.parse_result.tests,
    )
    .await?;
    for test in &scanned.parse_result.tests {
        let source_file_id =
            resolve_test_source(&mut transaction, scope, test.target_hint.as_deref()).await?;
        if let Some(source_file_id) = source_file_id {
            sqlx::query("INSERT INTO code_index_tests (project_id, test_file_id, source_file_id, test_name, resolution_status, test_sha256_snapshot, source_sha256_snapshot, index_version, target_path_hint) SELECT ?, ?, f.id, ?, 'resolved', ?, f.sha256, m.index_version + 1, ? FROM code_index_files f JOIN code_index_metadata m ON m.project_id=f.project_id WHERE f.project_id=? AND f.id=? ON DUPLICATE KEY UPDATE source_file_id=VALUES(source_file_id),resolution_status=VALUES(resolution_status),test_sha256_snapshot=VALUES(test_sha256_snapshot),source_sha256_snapshot=VALUES(source_sha256_snapshot),index_version=VALUES(index_version),target_path_hint=VALUES(target_path_hint)")
                .bind(scope.project_id()).bind(file_id).bind(&test.name)
                .bind(&scanned.checksum).bind(test.target_hint.as_deref()).bind(scope.project_id()).bind(source_file_id)
                .execute(&mut *transaction).await.map_err(db_error)?;
        } else if let Some(target_hint) = test.target_hint.as_deref() {
            sqlx::query("INSERT INTO code_index_tests (project_id,test_file_id,test_name,resolution_status,resolution_reason,test_sha256_snapshot,index_version,target_path_hint) VALUES (?,?,?,'unresolved','target_not_indexed',?,(SELECT index_version FROM code_index_metadata WHERE project_id=?),?)")
                .bind(scope.project_id()).bind(file_id).bind(&test.name).bind(&scanned.checksum).bind(scope.project_id()).bind(target_hint)
                .execute(&mut *transaction).await.map_err(db_error)?;
        }
    }
    resolve_pending_test_relations(&mut transaction, scope, &scanned.path).await?;
    facts_changed(&mut transaction, scope).await?;
    transaction.commit().await.map_err(db_error)
}

/// Remove only test relations whose candidates disappeared from the replacement file.
/// Chỉ xóa quan hệ test khi candidate biến mất khỏi file được thay projection.
async fn delete_removed_test_relations(
    transaction: &mut sqlx::Transaction<'_, sqlx::MySql>,
    scope: CodeIndexScope,
    file_id: u64,
    tests: &[crate::modules::code_index::model::TestCandidate],
) -> Result<(), CodeIndexError> {
    let names: Vec<&str> = tests.iter().map(|test| test.name.as_str()).collect();
    if names.is_empty() {
        sqlx::query("DELETE FROM code_index_tests WHERE project_id=? AND test_file_id=?")
            .bind(scope.project_id())
            .bind(file_id)
            .execute(&mut **transaction)
            .await
            .map_err(db_error)?;
        return Ok(());
    }
    let placeholders = std::iter::repeat_n("?", names.len())
        .collect::<Vec<_>>()
        .join(",");
    let query = format!(
        "DELETE FROM code_index_tests WHERE project_id=? AND test_file_id=? AND test_name NOT IN ({placeholders})"
    );
    let mut query = sqlx::query(&query).bind(scope.project_id()).bind(file_id);
    for name in &names {
        query = query.bind(name);
    }
    query.execute(&mut **transaction).await.map_err(db_error)?;
    for test in tests {
        let Some(target_hint) = test.target_hint.as_deref() else {
            sqlx::query("DELETE FROM code_index_tests WHERE project_id=? AND test_file_id=? AND test_name=?")
                .bind(scope.project_id())
                .bind(file_id)
                .bind(&test.name)
                .execute(&mut **transaction)
                .await
                .map_err(db_error)?;
            continue;
        };
        sqlx::query("DELETE FROM code_index_tests WHERE project_id=? AND test_file_id=? AND test_name=? AND (target_path_hint IS NULL OR target_path_hint<>?)")
            .bind(scope.project_id())
            .bind(file_id)
            .bind(&test.name)
            .bind(target_hint)
            .execute(&mut **transaction)
            .await
            .map_err(db_error)?;
    }
    Ok(())
}

/// Resolve persisted test target hints after the referenced source file is indexed.
/// Resolve target hint test đã lưu sau khi source file được index.
async fn resolve_pending_test_relations(
    transaction: &mut sqlx::Transaction<'_, sqlx::MySql>,
    scope: CodeIndexScope,
    path: &str,
) -> Result<(), CodeIndexError> {
    sqlx::query("UPDATE code_index_tests t JOIN code_index_files f ON f.project_id=t.project_id AND f.path=t.target_path_hint SET t.source_file_id=f.id,t.source_sha256_snapshot=f.sha256,t.resolution_status='resolved',t.resolution_reason=NULL,t.index_version=f.index_version,t.graph_version=NULL WHERE t.project_id=? AND t.target_path_hint=? AND t.resolution_status='unresolved'")
        .bind(scope.project_id()).bind(path).execute(&mut **transaction).await.map_err(db_error)?;
    Ok(())
}

/// Invalidate test relations when either endpoint file is re-indexed.
/// Vô hiệu hóa quan hệ test khi một trong hai file endpoint được index lại.
async fn invalidate_test_relations(
    transaction: &mut sqlx::Transaction<'_, sqlx::MySql>,
    scope: CodeIndexScope,
    file_id: u64,
) -> Result<(), CodeIndexError> {
    sqlx::query("UPDATE code_index_tests SET resolution_status='stale',resolution_reason='endpoint_file_changed' WHERE project_id=? AND (test_file_id=? OR source_file_id=?)")
        .bind(scope.project_id()).bind(file_id).bind(file_id).execute(&mut **transaction).await.map_err(db_error)?;
    Ok(())
}

/// Resolve test coverage only from an explicit target hint, never from the test file itself.
/// Resolve coverage chỉ từ target hint rõ ràng, không tự gán test file làm source.
async fn resolve_test_source(
    transaction: &mut sqlx::Transaction<'_, sqlx::MySql>,
    scope: CodeIndexScope,
    target_hint: Option<&str>,
) -> Result<Option<u64>, CodeIndexError> {
    let Some(path) = target_hint else {
        return Ok(None);
    };
    sqlx::query_scalar("SELECT id FROM code_index_files WHERE project_id = ? AND path = ? LIMIT 1")
        .bind(scope.project_id())
        .bind(path)
        .fetch_optional(&mut **transaction)
        .await
        .map_err(db_error)
}

/// Resolve the unique symbol containing a graph edge line in its source file.
/// Resolve symbol duy nhất bao quanh dòng graph edge trong file nguồn.
async fn resolve_caller(
    transaction: &mut sqlx::Transaction<'_, sqlx::MySql>,
    scope: CodeIndexScope,
    file_id: u64,
    line: Option<u32>,
) -> Result<Option<u64>, CodeIndexError> {
    let Some(line) = line else {
        return Ok(None);
    };
    let rows: Vec<(u64, u32, u32)> = sqlx::query_as(
        "SELECT id,start_line,end_line FROM code_index_symbols WHERE project_id=? AND file_id=?
         AND start_line<=? AND end_line>=? AND kind IN ('function','method','associated_function')
         ORDER BY (end_line-start_line) LIMIT 2",
    )
    .bind(scope.project_id())
    .bind(file_id)
    .bind(line)
    .bind(line)
    .fetch_all(&mut **transaction)
    .await?;
    Ok(match rows.as_slice() {
        [(_, start, end), (_, second_start, second_end)]
            if end - start == second_end - second_start =>
        {
            None
        }
        [(id, _, _), ..] => Some(*id),
        [] => None,
    })
}

/// Delete all graph edges emitted by one source file before replacement.
/// Xóa toàn bộ graph edge của file nguồn trước khi ghi lại projection mới.
async fn delete_file_edges(
    transaction: &mut sqlx::Transaction<'_, sqlx::MySql>,
    scope: CodeIndexScope,
    file_id: u64,
) -> Result<(), CodeIndexError> {
    for table in [
        "code_index_edge_candidates",
        "code_index_imports",
        "code_index_calls",
        "code_index_references",
        "code_index_dependencies",
    ] {
        let query = if table == "code_index_edge_candidates"
            || table == "code_index_imports"
            || table == "code_index_calls"
            || table == "code_index_references"
            || table == "code_index_dependencies"
        {
            format!("DELETE FROM {table} WHERE project_id = ? AND source_file_id = ?")
        } else {
            format!("DELETE FROM {table} WHERE project_id = ? AND test_file_id = ?")
        };
        sqlx::query(&query)
            .bind(scope.project_id())
            .bind(file_id)
            .execute(&mut **transaction)
            .await
            .map_err(db_error)?;
    }
    Ok(())
}

/// Delete semantic scope and binding facts before replacing one file projection.
/// Xóa scope và binding facts trước khi thay projection của một file.
async fn delete_semantic_facts(
    transaction: &mut sqlx::Transaction<'_, sqlx::MySql>,
    scope: CodeIndexScope,
    file_id: u64,
) -> Result<(), CodeIndexError> {
    for table in ["code_index_bindings", "code_index_scopes"] {
        let query = format!("DELETE FROM {table} WHERE project_id = ? AND file_id = ?");
        sqlx::query(&query)
            .bind(scope.project_id())
            .bind(file_id)
            .execute(&mut **transaction)
            .await
            .map_err(db_error)?;
    }
    Ok(())
}

/// Remove one file projection and its dependent symbols by project scope.
/// Xóa projection file và symbol phụ thuộc theo project scope.
pub async fn remove_file(
    scope: CodeIndexScope,
    pool: &MySqlPool,
    path: &str,
) -> Result<(), CodeIndexError> {
    let mut tx = pool.begin().await?;
    lock_revision(&mut tx, scope).await?;
    let id: Option<u64> =
        sqlx::query_scalar("SELECT id FROM code_index_files WHERE project_id=? AND BINARY path=?")
            .bind(scope.project_id())
            .bind(path)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some(id) = id {
        invalidate_dependents(&mut tx, scope, id).await?;
        invalidate_test_relations(&mut tx, scope, id).await?;
        sqlx::query("DELETE FROM code_index_files WHERE project_id=? AND id=?")
            .bind(scope.project_id())
            .bind(id)
            .execute(&mut *tx)
            .await?;
        facts_changed(&mut tx, scope).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Clear the project's file projections without resetting graph or facts versions.
/// Xóa projection file của project và giữ nguyên thứ tự tăng phiên bản graph/facts.
pub async fn clear_project(scope: CodeIndexScope, pool: &MySqlPool) -> Result<(), CodeIndexError> {
    let mut tx = pool.begin().await?;
    lock_revision(&mut tx, scope).await?;
    let deleted = sqlx::query("DELETE FROM code_index_files WHERE project_id=?")
        .bind(scope.project_id())
        .execute(&mut *tx)
        .await?;
    if deleted.rows_affected() > 0 {
        facts_changed(&mut tx, scope).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Mark reverse links stale and retain target checksum before replacing or deleting a file.
/// Đánh dấu liên kết ngược đã cũ và giữ checksum đích trước khi thay hoặc xóa file.
async fn invalidate_dependents(
    tx: &mut sqlx::Transaction<'_, sqlx::MySql>,
    scope: CodeIndexScope,
    target_id: u64,
) -> Result<(), CodeIndexError> {
    for table in ["code_index_imports", "code_index_dependencies"] {
        let q = format!("UPDATE {table} e JOIN code_index_files f ON f.project_id=e.project_id AND f.id=e.target_file_id
            SET e.resolution_status='stale',e.resolution_reason='target_file_changed',e.is_broken=TRUE,e.target_sha256=f.sha256,e.target_path_snapshot=f.path
            WHERE e.project_id=? AND e.target_file_id=?");
        sqlx::query(&q)
            .bind(scope.project_id())
            .bind(target_id)
            .execute(&mut **tx)
            .await?;
    }
    for table in ["code_index_calls", "code_index_references"] {
        let q = format!("UPDATE {table} e JOIN code_index_symbols s ON s.project_id=e.project_id AND s.id=e.target_symbol_id
            JOIN code_index_files f ON f.project_id=s.project_id AND f.id=s.file_id
            SET e.resolution_status='stale',e.resolution_reason='target_symbol_changed',e.is_broken=TRUE,e.target_sha256=f.sha256,e.target_path_snapshot=f.path,e.target_symbol_key_snapshot=s.symbol_key
            WHERE e.project_id=? AND f.id=?");
        sqlx::query(&q)
            .bind(scope.project_id())
            .bind(target_id)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

/// Insert one symbol with the source checksum of its file revision.
/// Thêm một symbol cùng checksum revision source của file.
async fn insert_symbol(
    transaction: &mut sqlx::Transaction<'_, sqlx::MySql>,
    scope: CodeIndexScope,
    file_id: u64,
    symbol: &SymbolIndex,
    checksum: &str,
) -> Result<(), CodeIndexError> {
    sqlx::query("INSERT INTO code_index_symbols (project_id, file_id, symbol_key, name, kind, start_line, end_line, summary, signature, signature_hash, content_sha256) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, SHA2(?,256), ?)")
        .bind(scope.project_id()).bind(file_id).bind(&symbol.symbol_key).bind(&symbol.name).bind(&symbol.kind).bind(symbol.start_line).bind(symbol.end_line).bind(&symbol.summary).bind(&symbol.signature).bind(&symbol.signature).bind(checksum)
        .execute(&mut **transaction).await.map_err(db_error)?;
    Ok(())
}

/// Infer a normalized language identifier from a project-relative extension.
/// Suy ra định danh ngôn ngữ chuẩn từ extension relative path.
fn language_for_path(path: &str) -> Option<&'static str> {
    match path.rsplit('.').next().unwrap_or_default() {
        "rs" => Some("rust"),
        "js" | "mjs" | "cjs" => Some("javascript"),
        "jsx" => Some("jsx"),
        "ts" => Some("typescript"),
        "tsx" => Some("tsx"),
        "php" => Some("php"),
        "css" => Some("css"),
        _ => None,
    }
}

/// Convert a SQLx failure into a scoped code index error.
/// Chuyển lỗi SQLx thành lỗi code index theo scope.
fn db_error(error: sqlx::Error) -> CodeIndexError {
    error.into()
}

#[cfg(test)]
mod retry_tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    /// Verify transient deadlock retries and commits once after recovery.
    /// Kiểm tra deadlock tạm thời được retry và commit một lần sau khi hồi phục.
    #[tokio::test]
    async fn retry_1213_then_success() {
        let n = Arc::new(AtomicUsize::new(0));
        let seen = n.clone();
        retry_projection(move || {
            let seen = seen.clone();
            async move {
                if seen.fetch_add(1, Ordering::SeqCst) < 2 {
                    Err(CodeIndexError::LockContention(1213, "deadlock".into()))
                } else {
                    Ok(())
                }
            }
        })
        .await
        .unwrap();
        assert_eq!(n.load(Ordering::SeqCst), 3);
    }

    /// Verify lock timeout retries and permanent parser errors stop immediately.
    /// Kiểm tra lock timeout được retry và lỗi parser dừng ngay lập tức.
    #[tokio::test]
    async fn retry_1205_and_permanent_error() {
        let n = Arc::new(AtomicUsize::new(0));
        let seen = n.clone();
        retry_projection(move || {
            let seen = seen.clone();
            async move {
                if seen.fetch_add(1, Ordering::SeqCst) < 1 {
                    Err(CodeIndexError::LockContention(1205, "timeout".into()))
                } else {
                    Ok(())
                }
            }
        })
        .await
        .unwrap();
        assert_eq!(n.load(Ordering::SeqCst), 2);
        let n = Arc::new(AtomicUsize::new(0));
        let seen = n.clone();
        assert!(matches!(
            retry_projection(move || {
                let seen = seen.clone();
                async move {
                    seen.fetch_add(1, Ordering::SeqCst);
                    Err(CodeIndexError::InvalidSource("bad".into()))
                }
            })
            .await,
            Err(CodeIndexError::InvalidSource(_))
        ));
        assert_eq!(n.load(Ordering::SeqCst), 1);
    }

    /// Verify bounded exhaustion returns the final transient error without extra attempts.
    /// Kiểm tra hết số lần retry trả lỗi cuối và không thử thêm.
    #[tokio::test]
    async fn retry_exhaustion_is_bounded() {
        let n = Arc::new(AtomicUsize::new(0));
        let seen = n.clone();
        assert!(matches!(
            retry_projection(move || {
                let seen = seen.clone();
                async move {
                    seen.fetch_add(1, Ordering::SeqCst);
                    Err(CodeIndexError::LockContention(1213, "deadlock".into()))
                }
            })
            .await,
            Err(CodeIndexError::LockContention(1213, _))
        ));
        assert_eq!(n.load(Ordering::SeqCst), 4);
    }
}
