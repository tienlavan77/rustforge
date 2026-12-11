//! Error types for project-root confinement and filesystem operations.
//! Các loại lỗi cho việc giới hạn project root và thao tác filesystem.

use std::{fmt, io};

/// Errors exposed by the shared filesystem service.
/// Các lỗi được expose bởi filesystem service dùng chung.
#[derive(Debug)]
pub enum FileServiceError {
    WorkspaceBusy,
    RecoveryRequired,
    ProjectNotFound,
    ProjectRootMissing,
    InvalidRelativePath(String),
    AbsolutePathNotAllowed,
    PathTraversalNotAllowed,
    SymlinkOutsideProjectRoot,
    FileNotFound,
    ReadLimitExceeded,
    PermissionDenied,
    ChecksumMismatch { expected: String, actual: String },
    ProtectedPath(String),
    InvalidExcerptPattern(String),
    AlreadyExists(String),
    Filesystem(io::Error),
    Database(sqlx::Error),
}

impl fmt::Display for FileServiceError {
    /// Format a filesystem service error for logs and CLI output.
    /// Định dạng lỗi filesystem service cho log và CLI output.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WorkspaceBusy => write!(formatter, "Project files are busy"),
            Self::RecoveryRequired => write!(formatter, "Project file recovery is required"),
            Self::ProjectNotFound => write!(formatter, "Project not found"),
            Self::ProjectRootMissing => write!(formatter, "Project root is missing"),
            Self::InvalidRelativePath(path) => write!(formatter, "Invalid relative path: {path}"),
            Self::AbsolutePathNotAllowed => write!(formatter, "Absolute paths are not allowed"),
            Self::PathTraversalNotAllowed => write!(formatter, "Path traversal is not allowed"),
            Self::SymlinkOutsideProjectRoot => write!(formatter, "Path escapes the project root"),
            Self::ReadLimitExceeded => write!(formatter, "File exceeds the read limit"),
            Self::FileNotFound => write!(formatter, "File not found"),
            Self::PermissionDenied => write!(formatter, "Filesystem permission denied"),
            Self::ChecksumMismatch { .. } => write!(formatter, "File checksum mismatch"),
            Self::ProtectedPath(path) => write!(formatter, "Protected path: {path}"),
            Self::InvalidExcerptPattern(pattern) => {
                write!(formatter, "Invalid excerpt pattern: {pattern}")
            }
            Self::AlreadyExists(path) => write!(formatter, "Path already exists: {path}"),
            Self::Filesystem(error) => write!(formatter, "Filesystem operation failed: {error}"),
            Self::Database(error) => write!(formatter, "Project lookup failed: {error}"),
        }
    }
}

impl std::error::Error for FileServiceError {}

impl From<io::Error> for FileServiceError {
    /// Convert an I/O error into a filesystem service error.
    /// Chuyển lỗi I/O thành lỗi filesystem service.
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::NotFound => Self::FileNotFound,
            io::ErrorKind::PermissionDenied => Self::PermissionDenied,
            _ => Self::Filesystem(error),
        }
    }
}

impl From<sqlx::Error> for FileServiceError {
    /// Convert a database lookup error into a filesystem service error.
    /// Chuyển lỗi truy vấn database thành lỗi filesystem service.
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}
