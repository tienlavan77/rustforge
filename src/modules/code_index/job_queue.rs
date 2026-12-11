//! Durable database queue for project-scoped code index jobs.
//! Hàng đợi database bền vững cho job code index theo project.

use sqlx::MySqlPool;

use super::{error::CodeIndexError, model::IndexJob, scope::CodeIndexScope};

/// Database-backed queue that permanently binds every job to one project scope.
/// Queue dựa trên database gắn cố định mọi job với một project scope.
#[derive(Clone)]
pub struct IndexJobQueue {
    pool: MySqlPool,
}

impl IndexJobQueue {
    /// Create a job queue using the shared or worker-specific pool.
    /// Tạo job queue dùng pool chung hoặc pool riêng của worker.
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    /// Append a durable file obligation; never coalesce over processing or newer revisions.
    /// Thêm nghĩa vụ file bền vững; không gộp đè revision đang processing hoặc mới hơn.
    pub async fn enqueue(
        &self,
        scope: CodeIndexScope,
        path: &str,
        event_type: &str,
        source_checksum: Option<&str>,
    ) -> Result<u64, CodeIndexError> {
        if path.is_empty() || event_type.is_empty() {
            return Err(CodeIndexError::InvalidSource(
                "job path and event type are required".to_string(),
            ));
        }
        // Append-only obligations cannot be overwritten by a claim, retry or late watcher event.
        // Nghĩa vụ append-only không bị claim, retry hoặc event watcher trễ ghi đè.
        let result = sqlx::query("INSERT INTO code_index_jobs (project_id, path, event_type, source_checksum) VALUES (?, ?, ?, ?)")
            .bind(scope.project_id())
            .bind(path)
            .bind(event_type)
            .bind(source_checksum)
            .execute(&self.pool)
            .await
            .map_err(|error| CodeIndexError::Database(error.to_string()))?;
        Ok(result.last_insert_id())
    }

    /// Persist an immutable receipt obligation exactly once, including retries after a crash.
    /// Lưu nghĩa vụ receipt bất biến đúng một lần, kể cả retry sau crash.
    pub async fn enqueue_receipt(
        &self,
        scope: CodeIndexScope,
        path: &str,
        event_type: &str,
        source_checksum: Option<&str>,
        request_key: &str,
    ) -> Result<u64, CodeIndexError> {
        if path.is_empty() || request_key.is_empty() || request_key.len() > 100 {
            return Err(CodeIndexError::InvalidSource(
                "invalid receipt obligation".into(),
            ));
        }
        let result = sqlx::query("INSERT INTO code_index_jobs (project_id,path,event_type,source_checksum,request_key) VALUES (?,?,?,?,?) ON DUPLICATE KEY UPDATE id=LAST_INSERT_ID(id)")
            .bind(scope.project_id()).bind(path).bind(event_type).bind(source_checksum).bind(request_key)
            .execute(&self.pool).await.map_err(|error| CodeIndexError::Database(error.to_string()))?;
        let id = result.last_insert_id();
        let saved: (String, String, Option<String>) = sqlx::query_as("SELECT path,event_type,source_checksum FROM code_index_jobs WHERE id=? AND project_id=?")
            .bind(id).bind(scope.project_id()).fetch_one(&self.pool).await
            .map_err(|error| CodeIndexError::Database(error.to_string()))?;
        if saved
            != (
                path.to_owned(),
                event_type.to_owned(),
                source_checksum.map(str::to_owned),
            )
        {
            return Err(CodeIndexError::InvalidSource(
                "receipt identity conflict".into(),
            ));
        }
        Ok(id)
    }

    /// Claim the next pending or interrupted job for this project.
    /// Nhận job pending hoặc bị gián đoạn tiếp theo của project này.
    pub async fn claim_next(
        &self,
        scope: CodeIndexScope,
    ) -> Result<Option<IndexJob>, CodeIndexError> {
        let mut transaction = self
            .pool
            .begin()
            .await
            .map_err(|error| CodeIndexError::Database(error.to_string()))?;
        let job = sqlx::query_as::<_, IndexJobRow>("SELECT id, project_id, path, event_type, source_checksum, status, attempts FROM code_index_jobs WHERE project_id = ? AND ((status = 'pending') OR (status = 'processing' AND locked_at < CURRENT_TIMESTAMP(6) - INTERVAL 60 SECOND)) AND attempts < max_attempts ORDER BY id ASC LIMIT 1 FOR UPDATE")
            .bind(scope.project_id())
            .fetch_optional(&mut *transaction)
            .await
            .map_err(|error| CodeIndexError::Database(error.to_string()))?;
        let Some(job) = job else {
            transaction
                .commit()
                .await
                .map_err(|error| CodeIndexError::Database(error.to_string()))?;
            return Ok(None);
        };
        sqlx::query("UPDATE code_index_jobs SET status = 'processing', locked_at = CURRENT_TIMESTAMP(6), attempts = attempts + 1 WHERE id = ? AND project_id = ? AND attempts < max_attempts")
            .bind(job.id)
            .bind(scope.project_id())
            .execute(&mut *transaction)
            .await
            .map_err(|error| CodeIndexError::Database(error.to_string()))?;
        transaction
            .commit()
            .await
            .map_err(|error| CodeIndexError::Database(error.to_string()))?;
        Ok(Some(job.into()))
    }

    /// Mark a scoped job completed after a successful index transaction.
    /// Đánh dấu job hoàn tất sau khi transaction index thành công.
    pub async fn complete(&self, scope: CodeIndexScope, job_id: u64) -> Result<(), CodeIndexError> {
        self.update_status(scope, job_id, "completed", None).await
    }

    /// Mark a scoped job failed while preserving its error for recovery.
    /// Đánh dấu job lỗi và giữ error để khôi phục về sau.
    pub async fn fail(
        &self,
        scope: CodeIndexScope,
        job_id: u64,
        error: &str,
    ) -> Result<(), CodeIndexError> {
        self.update_status(scope, job_id, "failed", Some(error))
            .await
    }

    /// Mark a scoped job skipped because its path is excluded from indexing.
    /// Đánh dấu job bị bỏ qua vì path bị loại trừ khỏi indexing.
    pub async fn skip(
        &self,
        scope: CodeIndexScope,
        job_id: u64,
        reason: &str,
    ) -> Result<(), CodeIndexError> {
        self.update_status(scope, job_id, "skipped", Some(reason))
            .await
    }

    /// Update a job status while enforcing the immutable project scope.
    /// Cập nhật trạng thái job và bắt buộc project scope bất biến.
    async fn update_status(
        &self,
        scope: CodeIndexScope,
        job_id: u64,
        status: &str,
        error: Option<&str>,
    ) -> Result<(), CodeIndexError> {
        sqlx::query("UPDATE code_index_jobs SET status = ?, locked_at = NULL, error_message = ?, processed_at = IF(? = 'completed', CURRENT_TIMESTAMP(6), processed_at) WHERE id = ? AND project_id = ?")
            .bind(status)
            .bind(error)
            .bind(status)
            .bind(job_id)
            .bind(scope.project_id())
            .execute(&self.pool)
            .await
            .map_err(|error| CodeIndexError::Database(error.to_string()))?;
        Ok(())
    }
}

#[derive(Debug, sqlx::FromRow)]
struct IndexJobRow {
    id: u64,
    project_id: u64,
    path: String,
    event_type: String,
    source_checksum: Option<String>,
    status: String,
    attempts: u32,
}

impl From<IndexJobRow> for IndexJob {
    /// Convert a database job row into the domain job model.
    /// Chuyển row database thành domain job model.
    fn from(row: IndexJobRow) -> Self {
        Self {
            id: row.id,
            project_id: row.project_id,
            path: row.path,
            event_type: row.event_type,
            source_checksum: row.source_checksum,
            status: row.status,
            attempts: row.attempts,
        }
    }
}
