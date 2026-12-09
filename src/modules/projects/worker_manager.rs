//! Shared CLI/API worker lifecycle with MariaDB ownership and server child tracking.
//! Quản lý vòng đời worker cho CLI/API, với quyền sở hữu trong MariaDB và theo dõi process con.

use std::{collections::HashMap, sync::Arc, time::Duration};

use sqlx::{ConnectOptions, MySql, MySqlPool, Transaction};
use tokio::{
    process::Command,
    sync::Mutex,
    time::{sleep, timeout},
};

use crate::{config::WorkerSettings, shared::error::AppError};

/// Tracks workers launched by this server and serializes project ownership in MariaDB.
/// Theo dõi worker do server mở và đồng bộ quyền sở hữu project trong MariaDB.
#[derive(Clone)]
pub struct WorkerManager {
    pool: MySqlPool,
    settings: WorkerSettings,
    children: Arc<Mutex<HashMap<u64, u32>>>,
}

impl WorkerManager {
    /// Create a manager backed by the shared server database pool.
    /// Tạo manager dùng pool database của server.
    pub fn new(pool: MySqlPool, settings: WorkerSettings) -> Self {
        Self {
            pool,
            settings,
            children: Arc::default(),
        }
    }

    /// Launch and supervise a child, enforcing the configured server capacity.
    /// Mở và giám sát process con, áp dụng giới hạn worker của server.
    pub async fn start(&self, project_id: u64) -> Result<u32, AppError> {
        let mut children = self.children.lock().await;
        if children
            .get(&project_id)
            .copied()
            .is_some_and(process_exists)
        {
            return Err(already_running());
        }
        children.remove(&project_id);
        if children.len() >= self.settings.max_active_workers {
            return Err(AppError::Conflict("Maximum active workers reached".into()));
        }
        let (pid, mut child) = launch(&self.pool, project_id, true, Some(&self.settings)).await?;
        children.insert(project_id, pid);
        drop(children);

        let manager = self.clone();
        tokio::spawn(async move {
            let result = child.wait().await;
            let error = match result {
                Ok(status) if status.success() => None,
                Ok(status) => Some(format!("Worker exited: {status}")),
                Err(error) => Some(format!("Could not wait for worker: {error}")),
            };
            if let Err(error) = finish(&manager.pool, project_id, pid, error.as_deref()).await {
                tracing::error!(project_id, %error, "Could not record worker exit");
            }
            let mut children = manager.children.lock().await;
            if children.get(&project_id) == Some(&pid) {
                children.remove(&project_id);
            }
        });
        Ok(pid)
    }

    /// Stop the current worker and wait for its ownership to be released.
    /// Dừng worker hiện tại và chờ worker trả quyền sở hữu.
    pub async fn stop(&self, project_id: u64) -> Result<(), AppError> {
        request_stop(&self.pool, project_id).await
    }

    /// Stop tracked server children before closing the database pool.
    /// Dừng các worker do server theo dõi trước khi đóng pool database.
    pub async fn stop_all(&self) {
        let children = self.children.lock().await.clone();
        for (id, pid) in children {
            if let Err(error) = stop_owner(&self.pool, id, Some(pid)).await {
                tracing::error!(project_id = id, %error, "Could not stop worker");
            }
        }
    }
}

/// Launch a worker that outlives the CLI invocation.
/// Mở worker tiếp tục chạy sau khi lệnh CLI thoát.
pub async fn start_detached(pool: &MySqlPool, project_id: u64) -> Result<u32, AppError> {
    let (pid, _) = launch(pool, project_id, false, None).await?;
    Ok(pid)
}

/// Reserve a project, pin the child's database to the parent's pool and await watcher readiness.
/// Giữ chỗ project, gắn database worker với pool cha và chờ watcher sẵn sàng.
async fn launch(
    pool: &MySqlPool,
    project_id: u64,
    supervised: bool,
    worker_settings: Option<&WorkerSettings>,
) -> Result<(u32, tokio::process::Child), AppError> {
    let mut tx = pool.begin().await.map_err(database_error)?;
    lock_project(&mut tx, project_id).await?;
    ensure_available(&mut tx, project_id).await?;
    let mut command = Command::new(std::env::current_exe()?);
    if let Some(settings) = worker_settings {
        command
            .env(
                "FORGERUST_WORKER_DB_MAX_CONNECTIONS",
                settings.max_connections.to_string(),
            )
            .env(
                "FORGERUST_WORKER_DB_ACQUIRE_TIMEOUT_SECS",
                settings.acquire_timeout_secs.to_string(),
            );
    }
    #[cfg(unix)]
    if !supervised {
        command.process_group(0);
    }
    let mut child = command
        .args(["worker", "--project-id", &project_id.to_string()])
        .env("FORGERUST_MANAGED_WORKER", "1")
        .env(
            "FORGERUST_DATABASE_URL",
            pool.connect_options().to_url_lossy().as_str(),
        )
        .stdin(std::process::Stdio::null())
        .stdout(if supervised {
            std::process::Stdio::inherit()
        } else {
            std::process::Stdio::null()
        })
        .stderr(if supervised {
            std::process::Stdio::inherit()
        } else {
            std::process::Stdio::null()
        })
        .kill_on_drop(supervised)
        .spawn()?;
    let pid = child
        .id()
        .ok_or_else(|| AppError::InternalServerError("Worker has no PID".into()))?;
    let result = async {
        register(&mut tx, project_id, pid).await?;
        tx.commit().await.map_err(database_error)
    }
    .await;
    if let Err(error) = result {
        let _ = child.kill().await;
        return Err(error);
    }
    if let Err(error) = wait_ready(pool, project_id, pid, &mut child).await {
        let _ = child.kill().await;
        finish(pool, project_id, pid, Some(&error.to_string())).await?;
        return Err(error);
    }
    Ok((pid, child))
}

/// Require a live child and its project-scoped watcher acknowledgment before reporting success.
/// Chỉ báo thành công khi process con còn chạy và watcher xác nhận đúng project.
async fn wait_ready(
    pool: &MySqlPool,
    project_id: u64,
    pid: u32,
    child: &mut tokio::process::Child,
) -> Result<(), AppError> {
    timeout(Duration::from_secs(15), async {
        loop {
            let exited = child.try_wait()?;
            let (status, owner, error): (String, Option<u32>, Option<String>) = sqlx::query_as(
                "SELECT status, process_id, error_message FROM project_workers WHERE project_id = ?",
            )
            .bind(project_id)
            .fetch_one(pool)
            .await
            .map_err(database_error)?;
            if let Some(exit) = exited {
                return Err(AppError::InternalServerError(format!(
                    "Worker for project {project_id} exited before ready ({exit}): {}",
                    error.as_deref().unwrap_or("worker startup failed")
                )));
            }
            if owner != Some(pid) || !matches!(status.as_str(), "starting" | "active") {
                return Err(AppError::InternalServerError(format!(
                    "Worker for project {project_id} did not become ready: {}",
                    error.as_deref().unwrap_or(&status)
                )));
            }
            if status == "active" && child.try_wait()?.is_none() {
                return Ok(());
            }
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .map_err(|_| {
        AppError::InternalServerError(format!(
            "Worker for project {project_id} timed out waiting for watcher readiness"
        ))
    })?
}

/// Claim a foreground worker or validate a managed worker after its parent commits.
/// Đăng ký worker chạy trực tiếp hoặc xác minh worker con sau khi process cha commit.
pub async fn claim(pool: &MySqlPool, project_id: u64, managed: bool) -> Result<bool, AppError> {
    let mut tx = pool.begin().await.map_err(database_error)?;
    let active = lock_project(&mut tx, project_id).await?;
    let pid = std::process::id();
    if managed {
        if !active || !owns_project(&mut *tx, project_id, pid).await? {
            return Ok(false);
        }
    } else {
        if !active {
            return Err(AppError::Conflict(
                "Project is not active; run project activate".into(),
            ));
        }
        ensure_available(&mut tx, project_id).await?;
        register(&mut tx, project_id, pid).await?;
    }
    tx.commit().await.map_err(database_error)?;
    Ok(true)
}

/// Check that the current worker still owns this project and has no stop request.
/// Kiểm tra worker còn sở hữu project và chưa nhận yêu cầu dừng.
pub async fn is_current(pool: &MySqlPool, project_id: u64) -> Result<bool, AppError> {
    owns_project(pool, project_id, std::process::id()).await
}

/// Check active ownership for one exact project and process.
/// Kiểm tra quyền sở hữu theo đúng project và process.
async fn owns_project<'a>(
    executor: impl sqlx::Executor<'a, Database = MySql>,
    project_id: u64,
    pid: u32,
) -> Result<bool, AppError> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM project_workers w JOIN projects p ON p.id = w.project_id WHERE w.project_id = ? AND w.process_id = ? AND p.is_active AND w.status IN ('starting', 'active'))")
        .bind(project_id).bind(pid).fetch_one(executor).await.map_err(database_error)
}

/// Request a cooperative stop using the database; never signal an arbitrary stored PID.
/// Yêu cầu dừng qua database; không gửi tín hiệu tới PID tùy ý trong bản ghi.
pub async fn request_stop(pool: &MySqlPool, project_id: u64) -> Result<(), AppError> {
    stop_owner(pool, project_id, None).await
}

/// Stop the requested owner, optionally requiring a specific supervised child PID.
/// Dừng worker hiện tại, có thể chỉ giới hạn ở PID process con đang được theo dõi.
async fn stop_owner(
    pool: &MySqlPool,
    project_id: u64,
    expected: Option<u32>,
) -> Result<(), AppError> {
    let mut tx = pool.begin().await.map_err(database_error)?;
    lock_project(&mut tx, project_id).await?;
    let pid = worker_pid(&mut tx, project_id).await?;
    if expected.is_some() && expected != pid {
        return Ok(());
    }
    if let Some(pid) = pid {
        sqlx::query("UPDATE project_workers SET status = 'stopping' WHERE project_id = ? AND process_id = ?")
            .bind(project_id).bind(pid).execute(&mut *tx).await.map_err(database_error)?;
        sqlx::query("UPDATE projects SET status = 'stopping' WHERE id = ?")
            .bind(project_id)
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
    } else {
        sqlx::query("UPDATE projects SET is_active = FALSE, status = 'stopped' WHERE id = ?")
            .bind(project_id)
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
    }
    tx.commit().await.map_err(database_error)?;
    if let Some(pid) = pid {
        timeout(Duration::from_secs(20), async {
            while process_exists(pid) {
                // On platforms without process inspection, wait for the worker's acknowledgment.
                if !cfg!(target_os = "linux") && read_status(pool, project_id).await?.1 != Some(pid)
                {
                    break;
                }
                sleep(Duration::from_millis(50)).await;
            }
            Ok::<(), AppError>(())
        })
        .await
        .map_err(|_| AppError::Conflict("Worker has not stopped yet".into()))??;
        finish(pool, project_id, pid, None).await?;
    }
    Ok(())
}

/// Return the persisted lifecycle state and process ID of one project.
/// Trả trạng thái vòng đời và PID đã lưu của một project.
pub async fn read_status(
    pool: &MySqlPool,
    project_id: u64,
) -> Result<(String, Option<u32>), AppError> {
    let (status, process_id): (String, Option<u32>) = sqlx::query_as("SELECT COALESCE(w.status, 'stopped'), w.process_id FROM projects p LEFT JOIN project_workers w ON w.project_id = p.id WHERE p.id = ?")
        .bind(project_id).fetch_optional(pool).await.map_err(database_error)?.ok_or(AppError::NotFound)?;
    let process_id = matches!(status.as_str(), "starting" | "active" | "stopping")
        .then_some(process_id)
        .flatten();
    Ok((status, process_id))
}

/// Finalize only the exact worker that owned the project, even after a replacement.
/// Chỉ kết thúc bản ghi của đúng worker sở hữu project, kể cả khi đã có worker thay thế.
pub async fn finish(
    pool: &MySqlPool,
    project_id: u64,
    pid: u32,
    error: Option<&str>,
) -> Result<(), AppError> {
    let mut tx = pool.begin().await.map_err(database_error)?;
    match lock_project(&mut tx, project_id).await {
        Ok(_) => {}
        Err(AppError::NotFound) => return Ok(()),
        Err(error) => return Err(error),
    }
    let status = if error.is_some() { "error" } else { "stopped" };
    let updated = sqlx::query("UPDATE project_workers SET process_id = NULL, status = ?, stopped_at = CURRENT_TIMESTAMP(6), error_message = ? WHERE project_id = ? AND process_id = ?")
        .bind(status).bind(error).bind(project_id).bind(pid).execute(&mut *tx).await.map_err(database_error)?;
    if updated.rows_affected() != 0 {
        sqlx::query("UPDATE projects SET is_active = FALSE, status = ? WHERE id = ?")
            .bind(status)
            .bind(project_id)
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
    }
    tx.commit().await.map_err(database_error)
}

/// Serialize lifecycle changes for an existing project.
/// Đồng bộ các thay đổi vòng đời cho project đang tồn tại.
async fn lock_project(tx: &mut Transaction<'_, MySql>, project_id: u64) -> Result<bool, AppError> {
    sqlx::query_scalar("SELECT is_active FROM projects WHERE id = ? FOR UPDATE")
        .bind(project_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(database_error)?
        .ok_or(AppError::NotFound)
}

/// Read the stored owner while the project is locked by the caller.
/// Đọc process sở hữu khi project đang được caller khóa.
async fn worker_pid(
    tx: &mut Transaction<'_, MySql>,
    project_id: u64,
) -> Result<Option<u32>, AppError> {
    Ok(sqlx::query_scalar("SELECT process_id FROM project_workers WHERE project_id = ? AND status IN ('starting', 'active', 'stopping')")
        .bind(project_id).fetch_optional(&mut **tx).await.map_err(database_error)?.flatten())
}

/// Reject an existing live owner, allowing recovery of stale process records on Linux.
/// Từ chối nếu worker hiện tại còn chạy; cho phục hồi bản ghi cũ trên Linux.
async fn ensure_available(
    tx: &mut Transaction<'_, MySql>,
    project_id: u64,
) -> Result<(), AppError> {
    if worker_pid(tx, project_id)
        .await?
        .is_some_and(process_exists)
    {
        return Err(already_running());
    }
    Ok(())
}

/// Persist project and worker registration in the same transaction.
/// Lưu trạng thái project và worker cùng một transaction.
async fn register(
    tx: &mut Transaction<'_, MySql>,
    project_id: u64,
    pid: u32,
) -> Result<(), AppError> {
    sqlx::query("UPDATE projects SET is_active = TRUE, status = 'starting' WHERE id = ?")
        .bind(project_id)
        .execute(&mut **tx)
        .await
        .map_err(database_error)?;
    sqlx::query("INSERT INTO project_workers (project_id, process_id, status, started_at) VALUES (?, ?, 'starting', CURRENT_TIMESTAMP(6)) ON DUPLICATE KEY UPDATE process_id = VALUES(process_id), status = 'starting', started_at = VALUES(started_at), stopped_at = NULL, last_heartbeat_at = NULL, error_message = NULL")
        .bind(project_id).bind(pid).execute(&mut **tx).await.map_err(database_error)?;
    Ok(())
}

/// Check local Linux process liveness without sending a signal.
/// Kiểm tra process Linux cục bộ còn chạy mà không gửi tín hiệu.
fn process_exists(pid: u32) -> bool {
    if !cfg!(target_os = "linux") {
        return true;
    }
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => !matches!(
            stat.rsplit_once(") ")
                .and_then(|(_, tail)| tail.chars().next()),
            Some('Z' | 'X')
        ),
        Err(error) => error.kind() != std::io::ErrorKind::NotFound,
    }
}

/// Build the common duplicate-worker conflict.
/// Tạo lỗi conflict dùng chung khi worker bị mở trùng.
fn already_running() -> AppError {
    AppError::Conflict("Worker is already running".into())
}

/// Route lifecycle database errors through the shared application error.
/// Chuyển lỗi database của vòng đời worker qua lỗi ứng dụng dùng chung.
fn database_error(error: sqlx::Error) -> AppError {
    AppError::InternalServerError(format!(
        "Worker lifecycle database operation failed: {error}"
    ))
}
