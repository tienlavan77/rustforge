//! Typed errors for skill catalog persistence.
//! Lỗi typed cho persistence catalog skill.

use std::fmt::{Display, Formatter};

/// Describe a bounded skill catalog failure without exposing database secrets.
/// Mô tả lỗi catalog skill bounded mà không lộ secret database.
#[derive(Debug)]
pub enum SkillError {
    NotFound,
    ScopeConflict,
    ReferenceNotFound,
    ProjectNotFound,
    InvalidScope,
    InvalidMetadata(String),
    InvalidReferencePath,
    PathEscapesRoot,
    SizeLimit,
    ReferenceSizeLimit,
    SourceNotFound,
    SourceUnavailable,
    ChecksumMismatch,
    RevisionMismatch,
    Parse(String),
    Repository(String),
}

impl Display for SkillError {
    /// Format a safe skill catalog error.
    /// Định dạng lỗi catalog skill an toàn.
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => write!(f, "Skill not found"),
            Self::ScopeConflict => write!(f, "Skill scope conflict"),
            Self::ReferenceNotFound => write!(f, "Skill reference not found"),
            Self::ProjectNotFound => write!(f, "Skill project not found"),
            Self::InvalidScope => write!(f, "Invalid skill scope"),
            Self::InvalidMetadata(message) => write!(f, "Invalid skill metadata: {message}"),
            Self::InvalidReferencePath => write!(f, "Invalid skill reference path"),
            Self::PathEscapesRoot => write!(f, "Skill path escapes its allowed root"),
            Self::ReferenceSizeLimit => write!(f, "Skill reference size limit exceeded"),
            Self::SourceNotFound => write!(f, "Skill source not found"),
            Self::SourceUnavailable => write!(f, "Skill source unavailable"),
            Self::SizeLimit => write!(f, "Skill scan size limit exceeded"),
            Self::ChecksumMismatch => write!(f, "Skill checksum does not match expected evidence"),
            Self::RevisionMismatch => {
                write!(f, "Skill source revision does not match expected evidence")
            }
            Self::Parse(message) => write!(f, "Skill parse failed: {message}"),
            Self::Repository(message) => write!(f, "Skill repository operation failed: {message}"),
        }
    }
}

impl std::error::Error for SkillError {}
