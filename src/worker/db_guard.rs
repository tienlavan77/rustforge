//! Project-scoped database guard for worker repositories.
//! Database guard giới hạn project scope cho repository của worker.

use sqlx::MySqlPool;

use super::error::WorkerError;

/// Database access wrapper whose project ID cannot be supplied by callers.
/// Wrapper truy cập database có project ID không thể bị caller thay đổi.
#[derive(Clone)]
pub struct WorkerDbGuard {
    pool: MySqlPool,
    project_id: u64,
}

impl WorkerDbGuard {
    /// Create a guard bound to one positive project ID.
    /// Tạo guard gắn với một project ID dương.
    pub fn new(pool: MySqlPool, project_id: u64) -> Self {
        Self { pool, project_id }
    }

    /// Return the immutable project scope owned by this guard.
    /// Trả về project scope bất biến do guard sở hữu.
    pub fn project_id(&self) -> u64 {
        self.project_id
    }

    /// Verify that an external project ID matches the worker scope.
    /// Kiểm tra project ID bên ngoài có khớp worker scope hay không.
    pub fn ensure_scope(&self, requested_project_id: u64) -> Result<(), WorkerError> {
        if requested_project_id == self.project_id {
            Ok(())
        } else {
            Err(WorkerError::ScopeViolation)
        }
    }

    /// Load the scoped project and reject missing records.
    /// Đọc project theo scope và từ chối record không tồn tại.
    pub async fn ensure_project_exists(&self) -> Result<(), WorkerError> {
        let exists: Option<u64> =
            sqlx::query_scalar("SELECT id FROM projects WHERE id = ? LIMIT 1")
                .bind(self.project_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|error| WorkerError::Database(error.to_string()))?;
        exists.map(|_| ()).ok_or(WorkerError::ProjectNotFound)
    }

    /// Ensure the scoped project is active before worker execution.
    /// Kiểm tra project trong scope đang active trước khi worker chạy.
    pub async fn ensure_project_active(&self) -> Result<(), WorkerError> {
        let active: Option<bool> =
            sqlx::query_scalar("SELECT is_active FROM projects WHERE id = ? LIMIT 1")
                .bind(self.project_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|error| WorkerError::Database(error.to_string()))?;
        match active {
            Some(true) => Ok(()),
            Some(false) => Err(WorkerError::ProjectInactive),
            None => Err(WorkerError::ProjectNotFound),
        }
    }
}
