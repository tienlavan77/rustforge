//! Errors raised while starting or enforcing a project worker.
//! Các lỗi phát sinh khi khởi động hoặc enforce project worker.

use std::fmt;

/// Worker-specific operational errors.
/// Các lỗi vận hành riêng của worker.
#[derive(Debug)]
pub enum WorkerError {
    InvalidProjectId,
    ProjectNotFound,
    ProjectInactive,
    Database(String),
    ScopeViolation,
}

impl fmt::Display for WorkerError {
    /// Format a worker error for CLI and lifecycle logs.
    /// Định dạng lỗi worker cho CLI và lifecycle log.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidProjectId => write!(formatter, "Project ID must be greater than zero"),
            Self::ProjectNotFound => write!(formatter, "Project not found"),
            Self::ProjectInactive => write!(formatter, "Project is not active"),
            Self::Database(message) => write!(formatter, "Worker database error: {message}"),
            Self::ScopeViolation => write!(formatter, "Worker project scope violation"),
        }
    }
}

impl std::error::Error for WorkerError {}
