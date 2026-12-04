//! Source loading boundaries for global and project skill files.
//! Boundary tải source skill global và project.

use std::path::{Component, Path, PathBuf};

use crate::modules::files::service::FileService;

/// Typed failures from an approved skill source boundary.
/// Lỗi typed từ boundary source skill được phê duyệt.
#[derive(Debug)]
pub enum SkillSourceError {
    Unavailable,
    InvalidPath,
    NotFound,
    Io(String),
}

impl std::fmt::Display for SkillSourceError {
    /// Format source boundary errors without exposing sensitive paths.
    /// Định dạng lỗi source boundary mà không lộ path nhạy cảm.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable => write!(formatter, "Skill source is unavailable"),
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
    tokio::fs::read(canonical_path).await.map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            SkillSourceError::NotFound
        } else {
            SkillSourceError::Io(error.to_string())
        }
    })
}

/// Load bounded bytes from the FileService of the selected project.
/// Tải bytes bounded từ FileService của project được chọn.
pub async fn load_project(
    files: &FileService,
    project_id: u64,
    relative_path: &str,
) -> Result<Vec<u8>, SkillSourceError> {
    if project_id == 0 || !is_safe_relative(relative_path) {
        return Err(SkillSourceError::InvalidPath);
    }
    files
        .read_file(project_id, relative_path)
        .await
        .map(|content| content.content)
        .map_err(|error| match error {
            crate::modules::files::error::FileServiceError::FileNotFound => {
                SkillSourceError::NotFound
            }
            _ => SkillSourceError::Io(error.to_string()),
        })
}

/// Resolve an optional global root from approved application configuration.
/// Resolve global root tùy chọn từ cấu hình ứng dụng được phê duyệt.
pub fn configured_global_root() -> Result<PathBuf, SkillSourceError> {
    let value =
        std::env::var("FORGERUST_GLOBAL_SKILLS_ROOT").map_err(|_| SkillSourceError::Unavailable)?;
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

/// Reject absolute, traversal, and non-skill source paths.
/// Từ chối path absolute, traversal và source path không phải skill.
fn is_safe_relative(path: &str) -> bool {
    !path.is_empty()
        && !Path::new(path).is_absolute()
        && path.ends_with("SKILL.md")
        && Path::new(path).components().all(|component| {
            !matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
}
