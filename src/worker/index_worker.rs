//! Durable code-index job processor for one project worker.
//! Bộ xử lý durable code-index job cho một worker project.

use sqlx::MySqlPool;

use crate::{
    modules::{
        code_index::{
            file_scanner::parse_scanned_file, graph_reconciliation, index_repository,
            job_queue::IndexJobQueue, model::IndexJob, parser_registry::ParserRegistry,
            scope::CodeIndexScope,
        },
        files::{error::FileServiceError, service::FileService},
    },
    shared::error::AppError,
};

/// Consume one scoped job and persist a terminal status even when indexing fails.
/// Xử lý một job đúng scope và lưu trạng thái kết thúc kể cả khi index lỗi.
pub async fn process_once(
    project_id: u64,
    pool: MySqlPool,
    files: FileService,
    registry: &ParserRegistry,
) -> Result<bool, AppError> {
    // Resume disk/queue obligations even when the session that committed them no longer exists.
    // Resume nghĩa vụ disk/queue kể cả khi session commit đã kết thúc.
    let receipts = match files.recover_workspace_commits(project_id).await {
        Ok(receipts) => receipts,
        Err(FileServiceError::WorkspaceBusy) => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    for receipt in receipts {
        crate::modules::tools::edit_commit::dispatch(&pool, &files, None, &receipt).await?;
    }
    let _read_guard = match files.workspace_read_guard(project_id).await {
        Ok(guard) => guard,
        Err(FileServiceError::WorkspaceBusy) => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    let scope = CodeIndexScope::new(project_id)?;
    let queue = IndexJobQueue::new(pool.clone());
    let Some(job) = queue.claim_next(scope).await? else {
        return Ok(false);
    };
    let outcome = index_job(scope, &pool, &files, registry, &job).await;
    let (status, error) = match &outcome {
        Ok(Some(reason)) => {
            queue.skip(scope, job.id, reason).await?;
            return Ok(true);
        }
        Ok(None) => {
            queue.complete(scope, job.id).await?;
            ("completed", None)
        }
        Err(error) => {
            let message = error.to_string();
            queue.fail(scope, job.id, &message).await?;
            ("failed", Some(message))
        }
    };
    let paths = std::slice::from_ref(&job.path);
    crate::modules::code_index::receipt::record(
        &pool,
        project_id,
        status,
        paths,
        if error.is_none() { paths } else { &[] },
        &[],
        &serde_json::json!({"path": job.path}),
        error.as_deref(),
    )
    .await?;
    outcome.map(|_| true)
}

/// Reconcile a file against its latest bytes, checking scope, excludes and checksum.
/// Đối chiếu file theo nội dung mới nhất, kiểm tra scope, excludes và checksum.
async fn index_job(
    scope: CodeIndexScope,
    pool: &MySqlPool,
    files: &FileService,
    registry: &ParserRegistry,
    job: &IndexJob,
) -> Result<Option<&'static str>, AppError> {
    let project_id = scope.project_id();
    if job.path.starts_with(".forgerust/") {
        return Ok(Some("Path is not supported by the code index"));
    }
    if files.path_matches_exclude(project_id, &job.path).await? {
        return Ok(Some("Path is excluded from watcher and code indexing"));
    }
    let content = match files.read_file(project_id, &job.path).await {
        Ok(content) => content,
        Err(FileServiceError::FileNotFound) => {
            index_repository::remove_file(scope, pool, &job.path).await?;
            return Ok(None);
        }
        Err(error) => return Err(error.into()),
    };
    if job
        .source_checksum
        .as_deref()
        .is_some_and(|sha| sha != content.checksum)
    {
        return Ok(Some("A newer source revision superseded this job"));
    }
    if !matches!(job.event_type.as_str(), "rebuild" | "reconcile") {
        let indexed: Option<String> = sqlx::query_scalar(
            "SELECT sha256 FROM code_index_files WHERE project_id = ? AND path = ?",
        )
        .bind(project_id)
        .bind(&job.path)
        .fetch_optional(pool)
        .await
        .map_err(|error| {
            AppError::InternalServerError(format!("Index checksum lookup failed: {error}"))
        })?;
        if indexed.as_deref() == Some(content.checksum.as_str()) {
            return Ok(Some("Source checksum is unchanged"));
        }
    }
    let scanned = match parse_scanned_file(registry, &job.path, content.checksum, &content.content)
    {
        Ok(scanned) => scanned,
        Err(crate::modules::code_index::error::CodeIndexError::UnsupportedLanguage) => {
            return Ok(Some("Path is not supported by the code index"));
        }
        Err(error) => return Err(error.into()),
    };
    tracing::debug!(project_id, path = %job.path, tests_count = scanned.parse_result.tests.len(), "Worker parsed source file");
    index_repository::replace_file(scope, pool, &scanned).await?;
    Ok(None)
}

/// Drain available code-index jobs until the queue is empty or shutdown arrives.
/// Xử lý hết job code-index tới khi queue rỗng hoặc nhận shutdown.
pub async fn run_until_idle(
    project_id: u64,
    pool: MySqlPool,
    files: crate::modules::files::service::FileService,
    shutdown: &mut tokio::sync::watch::Receiver<bool>,
) -> Result<(), AppError> {
    let registry = ParserRegistry::with_supported_languages();
    loop {
        if *shutdown.borrow() {
            return Ok(());
        }
        if !process_once(project_id, pool.clone(), files.clone(), &registry).await? {
            let _read_guard = files.workspace_read_guard(project_id).await?;
            while graph_reconciliation::process_reconciliation_once(
                &pool,
                CodeIndexScope::new(project_id)?,
            )
            .await?
            {
                if *shutdown.borrow() {
                    return Ok(());
                }
            }
            drop(_read_guard);
            crate::modules::tools::edit_commit::resume(&pool, &files, None, project_id).await?;
            return Ok(());
        }
        tokio::task::yield_now().await;
    }
}
