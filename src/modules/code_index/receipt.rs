//! Audit receipts for checksum-aware code index executions.
//! Receipt audit cho các lần code index có kiểm tra checksum.

use sqlx::MySqlPool;

use super::error::CodeIndexError;

/// Persist one completed or failed index execution receipt.
/// Lưu receipt cho một lần index hoàn tất hoặc thất bại.
pub async fn record(
    pool: &MySqlPool,
    project_id: u64,
    status: &str,
    changed_paths: &[String],
    indexed_paths: &[String],
    skipped_paths: &[String],
    checksums: &serde_json::Value,
    error_message: Option<&str>,
) -> Result<(), CodeIndexError> {
    sqlx::query("INSERT INTO code_index_receipts (project_id, status, changed_paths, indexed_paths, skipped_paths, source_checksums, error_message, started_at, completed_at) VALUES (?, ?, ?, ?, ?, ?, ?, CURRENT_TIMESTAMP(6), CURRENT_TIMESTAMP(6))")
        .bind(project_id).bind(status).bind(serde_json::to_value(changed_paths).map_err(|error| CodeIndexError::InvalidSource(error.to_string()))?).bind(serde_json::to_value(indexed_paths).map_err(|error| CodeIndexError::InvalidSource(error.to_string()))?).bind(serde_json::to_value(skipped_paths).map_err(|error| CodeIndexError::InvalidSource(error.to_string()))?).bind(checksums).bind(error_message).execute(pool).await.map_err(|error| CodeIndexError::Database(error.to_string()))?;
    Ok(())
}
