//! Data structures returned by the shared filesystem service.
//! Các cấu trúc dữ liệu được trả về bởi filesystem service dùng chung.

use std::{path::PathBuf, time::SystemTime};

/// A canonical project-root search scope resolved by FileService.
/// Phạm vi tìm kiếm canonical trong project được FileService phân giải.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchScope {
    pub project_root: PathBuf,
    pub target_path: PathBuf,
    pub normalized_prefix: Option<String>,
}

/// A file's content together with its relative path and SHA-256 checksum.
/// Nội dung file cùng relative path và checksum SHA-256.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileContent {
    pub path: String,
    pub content: Vec<u8>,
    pub checksum: String,
}

/// The result returned after an atomic file write.
/// Kết quả trả về sau khi ghi file atomic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileWriteResult {
    pub path: String,
    pub checksum: String,
    pub bytes_written: usize,
}

/// Basic metadata for a file or directory inside a project root.
/// Metadata cơ bản của file hoặc thư mục bên trong project root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileMetadata {
    pub path: String,
    pub is_directory: bool,
    pub size: u64,
    pub modified_at: Option<SystemTime>,
}

/// Project-scoped file metadata used for cache freshness checks.
/// Metadata file theo project dùng để kiểm tra cache còn mới.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileFingerprint {
    pub size: u64,
    pub modified_at: Option<SystemTime>,
}

/// A validated pattern from `.forgerust/excerpt`.
/// Pattern đã được kiểm tra từ file `.forgerust/excerpt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExcerptPattern {
    pub pattern: String,
}
