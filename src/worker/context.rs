//! Immutable context shared by one project worker process.
//! Context bất biến dùng chung trong một worker process của project.

use sqlx::MySqlPool;

use crate::modules::files::service::FileService;
use crate::modules::tools::code_read::CodeCache;
use std::sync::Arc;

use super::{db_guard::WorkerDbGuard, error::WorkerError};

/// Runtime context fixing one project ID and its isolated database pool.
/// Context runtime cố định một project ID và pool database riêng.
#[derive(Clone)]
pub struct WorkerContext {
    pub project_id: u64,
    pub pool: MySqlPool,
    pub file_service: FileService,
    pub code_cache: Arc<CodeCache>,
}

impl WorkerContext {
    /// Create a worker context and reject an invalid project scope.
    /// Tạo context worker và từ chối project scope không hợp lệ.
    pub fn new(project_id: u64, pool: MySqlPool) -> Result<Self, WorkerError> {
        if project_id == 0 {
            return Err(WorkerError::InvalidProjectId);
        }
        let file_service = FileService::new(pool.clone());
        Ok(Self {
            project_id,
            pool,
            file_service,
            code_cache: Arc::new(CodeCache::new()),
        })
    }

    /// Create the database guard bound to this context's project ID.
    /// Tạo database guard gắn với project ID của context.
    pub fn db_guard(&self) -> WorkerDbGuard {
        WorkerDbGuard::new(self.pool.clone(), self.project_id)
    }
}
