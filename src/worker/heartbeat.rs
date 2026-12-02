//! Worker heartbeat persistence for one project scope.
//! Ghi heartbeat worker cho một project scope.

use sqlx::MySqlPool;

use super::error::WorkerError;

/// Update the current worker heartbeat without crossing project scope.
/// Cập nhật heartbeat worker mà không vượt project scope.
pub async fn update(pool: &MySqlPool, project_id: u64) -> Result<(), WorkerError> {
    sqlx::query("UPDATE projects p JOIN project_workers w ON w.project_id = p.id SET w.last_heartbeat_at = CURRENT_TIMESTAMP(6), w.status = 'active', p.status = 'active' WHERE p.id = ? AND w.process_id = ? AND p.is_active AND w.status IN ('starting', 'active')")
        .bind(project_id).bind(std::process::id()).execute(pool).await
        .map_err(|error| WorkerError::Database(error.to_string()))?;
    Ok(())
}
