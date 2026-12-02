//! Errors for code index contracts and source parsing.
//! Các lỗi của contract code index và việc parse source.

use std::fmt;

/// Errors returned by code index components.
/// Các lỗi được trả về bởi thành phần code index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodeIndexError {
    UnsupportedLanguage,
    InvalidSource(String),
    ScopeViolation,
    FileService(String),
    Database(String),
    LockContention(u16, String),
    StaleSnapshot,
}

impl fmt::Display for CodeIndexError {
    /// Format a code index error for logs and service boundaries.
    /// Định dạng lỗi code index cho log và ranh giới service.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedLanguage => write!(formatter, "Unsupported source language"),
            Self::InvalidSource(message) => write!(formatter, "Invalid source: {message}"),
            Self::ScopeViolation => write!(formatter, "Code index project scope violation"),
            Self::FileService(message) => write!(formatter, "FileService error: {message}"),
            Self::StaleSnapshot => write!(formatter, "Stale reconciliation snapshot"),
            Self::LockContention(code, message) => write!(
                formatter,
                "Code index database contention ({code}): {message}"
            ),
            Self::Database(message) => write!(formatter, "Code index database error: {message}"),
        }
    }
}

impl std::error::Error for CodeIndexError {}

impl From<sqlx::Error> for CodeIndexError {
    /// Preserve MariaDB deadlock and lock-timeout codes for the retry policy.
    /// Giữ mã deadlock và lock timeout của MariaDB để áp dụng chính sách retry.
    fn from(error: sqlx::Error) -> Self {
        if let Some(db) = error
            .as_database_error()
            .and_then(|error| error.try_downcast_ref::<sqlx::mysql::MySqlDatabaseError>())
            && matches!(db.number(), 1205 | 1213)
        {
            return Self::LockContention(db.number(), error.to_string());
        }
        Self::Database(error.to_string())
    }
}
