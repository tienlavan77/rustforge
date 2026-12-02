//! Project-root path confinement and symlink safety checks.
//! Kiểm tra giới hạn đường dẫn trong project root và an toàn symlink.

use std::{
    fs, io,
    path::{Component, Path, PathBuf},
};

use super::error::FileServiceError;

/// Resolve a relative project path without allowing it to escape the root.
/// Resolve relative path trong project mà không cho phép thoát root.
pub fn resolve(root: &Path, relative_path: &str) -> Result<PathBuf, FileServiceError> {
    if relative_path.is_empty()
        || relative_path
            .bytes()
            .any(|byte| byte == 0 || byte.is_ascii_control())
    {
        return Err(FileServiceError::InvalidRelativePath(
            relative_path.to_string(),
        ));
    }
    let requested = Path::new(relative_path);
    if requested.is_absolute() {
        return Err(FileServiceError::AbsolutePathNotAllowed);
    }
    if requested
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(FileServiceError::PathTraversalNotAllowed);
    }
    let root = fs::canonicalize(root).map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            FileServiceError::ProjectRootMissing
        } else {
            error.into()
        }
    })?;
    let candidate = root.join(requested);
    let resolved = if candidate.exists() {
        fs::canonicalize(&candidate)?
    } else {
        let parent = candidate
            .parent()
            .ok_or_else(|| FileServiceError::InvalidRelativePath(relative_path.to_string()))?;
        let resolved_parent = fs::canonicalize(parent)?;
        resolved_parent.join(
            candidate
                .file_name()
                .ok_or_else(|| FileServiceError::InvalidRelativePath(relative_path.to_string()))?,
        )
    };
    if !resolved.starts_with(&root) {
        return Err(FileServiceError::SymlinkOutsideProjectRoot);
    }
    Ok(resolved)
}

/// Reject deletion of the project root and protected ForgeRust metadata.
/// Từ chối xóa project root và metadata ForgeRust được bảo vệ.
pub fn ensure_deletable(root: &Path, path: &Path) -> Result<(), FileServiceError> {
    let root = fs::canonicalize(root)?;
    let path = fs::canonicalize(path)?;
    if path == root {
        return Err(FileServiceError::ProtectedPath("project root".to_string()));
    }
    if path == root.join(".forgerust") || path == root.join(".forgerust/project.json") {
        return Err(FileServiceError::ProtectedPath(path.display().to_string()));
    }
    Ok(())
}
