//! CLI entrypoint for one isolated project worker process.
//! Entry point CLI cho một process worker project được cô lập.

use crate::{
    config::Settings,
    infrastructure::database::pool::create_pool,
    modules::{
        code_index::{job_queue::IndexJobQueue, scope::CodeIndexScope},
        projects::worker_manager,
    },
    shared::error::AppError,
    worker::{context::WorkerContext, file_watcher::SourceWatcher, runner},
};

/// Start a worker process after validating its project scope and active state.
/// Khởi động worker sau khi kiểm tra scope và trạng thái active của project.
pub async fn execute(project_id: Option<u64>) -> Result<(), Box<dyn std::error::Error>> {
    let settings = Settings::from_env()?;
    let worker_database = crate::config::DatabaseSettings {
        url: settings.database.url.clone(),
        max_connections: settings.worker.max_connections,
        acquire_timeout_secs: settings.worker.acquire_timeout_secs,
    };
    let pool = create_pool(&worker_database).await?;
    let project_id = match project_id {
        Some(project_id) => project_id,
        None => {
            let files = crate::modules::files::service::FileService::new(pool.clone());
            crate::cli::commands::project::resolve_project_id_for_cli(&pool, &files).await?
        }
    };
    let context = WorkerContext::new(project_id, pool.clone())?;
    let managed = std::env::var_os("FORGERUST_MANAGED_WORKER").is_some();
    let result = if worker_manager::claim(&pool, project_id, managed).await? {
        run_watcher(&context).await
    } else {
        Ok(())
    };
    let error = result.as_ref().err().map(ToString::to_string);
    let finished =
        worker_manager::finish(&pool, project_id, std::process::id(), error.as_deref()).await;
    pool.close().await;
    result?;
    finished?;
    Ok(())
}

/// Run the watcher and queue consumer until ownership is released or a signal arrives.
/// Chạy watcher và bộ xử lý hàng đợi tới khi mất quyền sở hữu hoặc nhận tín hiệu.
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
