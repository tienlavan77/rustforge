//! Typed errors for safe project-local Git operations.
//! Lỗi typed cho thao tác Git an toàn trong project.

use std::fmt::{Display, Formatter};

/// Describe a Git installation failure without exposing secrets.
/// Mô tả lỗi cài đặt Git mà không lộ secret.
#[derive(Debug)]
pub enum GitError {
    ProjectRoot(String),
    GitUnavailable,
    AlreadyInitialized,
    WorktreePointer,
    GitMetadataSymlink,
    ConfirmationRequired,
    InvalidRemoteName,
    InvalidRemoteUrl,
    RemoteExists,
    Persistence(String),
    CommandFailed { operation: String, details: String },
    CommandTimedOut { operation: String },
    Io(std::io::Error),
}

impl Display for GitError {
    /// Format a redacted Git error for CLI output.
    /// Định dạng lỗi Git đã loại secret cho CLI.
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ProjectRoot(message) => write!(formatter, "Project root error: {message}"),
            Self::GitUnavailable => write!(formatter, "Git executable was not found in PATH"),
            Self::AlreadyInitialized => write!(formatter, "Git metadata already exists"),
            Self::WorktreePointer => write!(
                formatter,
                "Git worktree pointer detected; it was not modified"
            ),
            Self::GitMetadataSymlink => write!(formatter, ".git symlink is not allowed"),
            Self::ConfirmationRequired => {
                write!(formatter, "Confirmation required; rerun with --yes")
            }
            Self::InvalidRemoteName => write!(formatter, "Invalid Git remote name"),
            Self::InvalidRemoteUrl => write!(
                formatter,
                "Only credential-free HTTPS or SSH remotes are allowed"
            ),
            Self::RemoteExists => write!(
                formatter,
                "Git remote already exists; it was not overwritten"
            ),
            Self::Persistence(message) => {
                write!(formatter, "Git metadata persistence failed: {message}")
            }
            Self::CommandFailed { operation, details } => {
                write!(formatter, "Git {operation} failed: {details}")
            }
            Self::CommandTimedOut { operation } => write!(formatter, "Git {operation} timed out"),
            Self::Io(error) => Display::fmt(error, formatter),
        }
    }
}

impl std::error::Error for GitError {}

impl From<std::io::Error> for GitError {
    /// Convert filesystem errors into Git service errors.
    /// Chuyển lỗi filesystem thành lỗi service Git.
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}
