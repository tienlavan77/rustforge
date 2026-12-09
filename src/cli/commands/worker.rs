//! Isolated project worker startup using only the ForgeRust control-plane database.
//! Khởi động worker project cô lập, chỉ dùng database control-plane của ForgeRust.

use crate::{
    cli::project_context::create_worker_cli_pool,
    modules::{
        code_index::{job_queue::IndexJobQueue, scope::CodeIndexScope},
        projects::worker_manager,
    },
    shared::error::AppError,
    worker::{context::WorkerContext, file_watcher::SourceWatcher, runner},
};

/// Start a scoped worker without reading the managed application's `.env` or JWT settings.
/// Khởi động worker đúng scope mà không đọc `.env` hay cấu hình JWT của application.
pub async fn execute(project_id: Option<u64>) -> Result<(), Box<dyn std::error::Error>> {
    let pool = create_worker_cli_pool().await?;
    let project_id = match project_id {
        Some(project_id) => project_id,
        None => {
            let files = crate::modules::files::service::FileService::new(pool.clone());
            crate::cli::commands::project::resolve_project_id_for_cli(&pool, &files).await?
        }
    };
    let context = WorkerContext::new(project_id, pool.clone())?;
    let managed = std::env::var_os("FORGERUST_MANAGED_WORKER").is_some();
    let result = async {
        if worker_manager::claim(&pool, project_id, managed).await? {
            run_watcher(&context).await
        } else {
            Err(AppError::Conflict(
                "Worker ownership was not granted".into(),
            ))
        }
    }
    .await;
    let error = result.as_ref().err().map(ToString::to_string);
    let finished =
        worker_manager::finish(&pool, project_id, std::process::id(), error.as_deref()).await;
    pool.close().await;
    result?;
    finished?;
    Ok(())
}

/// Register the watcher, acknowledge readiness, then scan and consume the project queue.
/// Đăng ký watcher, xác nhận sẵn sàng rồi quét và xử lý hàng đợi của project.
async fn run_watcher(context: &WorkerContext) -> Result<(), AppError> {
    let project_id = context.project_id;
    let pool = &context.pool;
    let source_folder: Option<String> =
        sqlx::query_scalar("SELECT source_folder FROM projects WHERE id = ?")
            .bind(project_id)
            .fetch_one(pool)
            .await
            .map_err(|error| {
                AppError::InternalServerError(format!("Source folder lookup failed: {error}"))
            })?;
    let watcher = SourceWatcher::start(context, source_folder).await?;
    crate::worker::heartbeat::update(pool, project_id)
        .await
        .map_err(|error| AppError::InternalServerError(error.to_string()))?;
    tracing::info!(project_id, "Project source watcher registered");

    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let work = async {
        let scope = CodeIndexScope::new(project_id)?;
        let queue = IndexJobQueue::new(pool.clone());
        for path in
            super::project::scan_source_paths(project_id, pool, &context.file_service).await?
        {
            if *shutdown_rx.borrow() || !worker_manager::is_current(pool, project_id).await? {
                return Ok::<(), AppError>(());
            }
            queue.enqueue(scope, &path, "scan", None).await?;
        }
        runner::run(context.clone(), shutdown_rx).await
    };
    let result = {
        tokio::pin!(work);
        tokio::select! {
            result = &mut work => result,
            result = watcher.run(context) => result,
            signal = shutdown_signal() => {
                let _ = shutdown_tx.send(true);
                signal?;
                work.await
            }
        }
    };

    result?;
    tracing::info!(project_id, "Project worker stopped");
    Ok(())
}

/// Wait for either terminal Ctrl+C or the termination signal used by the CLI.
/// Chờ Ctrl+C hoặc tín hiệu dừng mà CLI gửi.
async fn shutdown_signal() -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut terminate = signal(SignalKind::terminate())?;
        tokio::select! {
            result = tokio::signal::ctrl_c() => result,
            _ = terminate.recv() => Ok(()),
        }
    }
    #[cfg(not(unix))]
    tokio::signal::ctrl_c().await
}
