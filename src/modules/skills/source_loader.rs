//! Source loading boundaries for global and project skill files.
//! Boundary tải source skill global và project.

use std::path::{Component, Path, PathBuf};

use crate::modules::files::service::FileService;
use tokio::io::AsyncReadExt;

/// Typed failures from an approved skill source boundary.
/// Lỗi typed từ boundary source skill được phê duyệt.
#[derive(Debug)]
pub enum SkillSourceError {
    Unavailable,
    InvalidPath,
    SizeLimit,
    NotFound,
    Io(String),
}

impl std::fmt::Display for SkillSourceError {
    /// Format source boundary errors without exposing sensitive paths.
    /// Định dạng lỗi source boundary mà không lộ path nhạy cảm.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable => write!(formatter, "Skill source is unavailable"),
            Self::SizeLimit => write!(formatter, "Skill source exceeds the read limit"),
            Self::InvalidPath => write!(formatter, "Invalid skill source path"),
            Self::NotFound => write!(formatter, "Skill source was not found"),
            Self::Io(_) => write!(formatter, "Skill source read failed"),
        }
    }
}

impl std::error::Error for SkillSourceError {}

/// Load bounded bytes from the configured global ForgeRust skill root.
/// Tải bytes bounded từ global skill root đã cấu hình.
pub async fn load_global(root: &Path, relative_path: &str) -> Result<Vec<u8>, SkillSourceError> {
    load_global_bounded(root, relative_path, super::load::MAX_CONTENT_BYTES).await
}

/// Read a confined global Markdown source up to the caller's byte limit.
/// Đọc nguồn Markdown global trong root đến giới hạn byte của bên gọi.
pub(super) async fn load_global_bounded(
    root: &Path,
    relative_path: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, SkillSourceError> {
    let path = safe_skill_path(root, relative_path)?;
    let canonical_root = std::fs::canonicalize(root).map_err(|_| SkillSourceError::Unavailable)?;
    let canonical_path = std::fs::canonicalize(&path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            SkillSourceError::NotFound
        } else {
            SkillSourceError::Io(error.to_string())
        }
    })?;
    if !canonical_path.starts_with(&canonical_root) || !canonical_path.is_file() {
        return Err(SkillSourceError::InvalidPath);
    }
    let file = tokio::fs::File::open(canonical_path)
        .await
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                SkillSourceError::NotFound
            } else {
                SkillSourceError::Io(error.to_string())
            }
        })?;
    let mut bytes = Vec::new();
    file.take((max_bytes as u64).saturating_add(1))
        .read_to_end(&mut bytes)
        .await
        .map_err(|error| SkillSourceError::Io(error.to_string()))?;
    if bytes.len() > max_bytes {
        return Err(SkillSourceError::SizeLimit);
    }
    Ok(bytes)
}

/// Load bounded bytes from the FileService of the selected project.
/// Tải bytes bounded từ FileService của project được chọn.
pub async fn load_project(
    files: &FileService,
    project_id: u64,
    relative_path: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, SkillSourceError> {
    if project_id == 0 || !is_safe_relative(relative_path) {
        return Err(SkillSourceError::InvalidPath);
    }
    files
        .read_file_bounded(project_id, relative_path, max_bytes)
        .await
        .map_err(|error| match error {
            crate::modules::files::error::FileServiceError::ReadLimitExceeded => {
                SkillSourceError::SizeLimit
            }
            crate::modules::files::error::FileServiceError::FileNotFound => {
                SkillSourceError::NotFound
            }
            crate::modules::files::error::FileServiceError::AbsolutePathNotAllowed
            | crate::modules::files::error::FileServiceError::PathTraversalNotAllowed
            | crate::modules::files::error::FileServiceError::SymlinkOutsideProjectRoot
            | crate::modules::files::error::FileServiceError::InvalidRelativePath(_) => {
                SkillSourceError::InvalidPath
            }
            _ => SkillSourceError::Io(error.to_string()),
        })
}

/// Resolve the global root from prefixed environment or trusted ForgeRust config.
/// Resolve root global từ environment có prefix hoặc config ForgeRust tin cậy.
pub fn configured_global_root() -> Result<PathBuf, SkillSourceError> {
    let value = crate::config::control_plane::configured_global_skills_root()
        .map_err(|_| SkillSourceError::Unavailable)?
        .ok_or(SkillSourceError::Unavailable)?;
    let root = std::fs::canonicalize(value).map_err(|_| SkillSourceError::Unavailable)?;
    if !root.is_dir() {
        return Err(SkillSourceError::Unavailable);
    }
    Ok(root)
}

/// Enforce skill-relative paths beneath one approved root.
/// Bảo đảm path skill tương đối nằm dưới root được phê duyệt.
fn safe_skill_path(root: &Path, relative_path: &str) -> Result<PathBuf, SkillSourceError> {
    if !is_safe_relative(relative_path) {
        return Err(SkillSourceError::InvalidPath);
    }
    Ok(root.join(relative_path))
}

/// Reject absolute, traversal, and non-Markdown source paths.
/// Từ chối path absolute, traversal và source path không phải Markdown.
fn is_safe_relative(path: &str) -> bool {
    !path.is_empty()
        && !Path::new(path).is_absolute()
        && path.ends_with(".md")
        && !path.contains(['\\', ':'])
        && Path::new(path).components().all(|component| {
            !matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
}
