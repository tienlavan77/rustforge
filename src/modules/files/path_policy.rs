//! Project-root path confinement and symlink safety checks.
//! Kiểm tra giới hạn đường dẫn trong project root và an toàn symlink.

use std::{
    fs, io,
    path::{Component, Path, PathBuf},
};

use super::error::FileServiceError;

/// Normalize a project-relative path while preserving root confinement.
/// Chuẩn hóa đường dẫn tương đối trong project và giữ giới hạn root.
pub fn normalize_relative_path(relative_path: &str) -> Result<String, FileServiceError> {
    if relative_path.is_empty() || relative_path.chars().any(char::is_control) {
        return Err(FileServiceError::InvalidRelativePath(
            relative_path.to_string(),
        ));
    }
    let replaced = relative_path.replace('\\', "/");
    let path = Path::new(&replaced);
    if path.is_absolute() || replaced.as_bytes().get(1) == Some(&b':') {
        return Err(FileServiceError::AbsolutePathNotAllowed);
    }
    let mut parts = Vec::new();
    for component in replaced.split('/') {
        match component {
            "" | "." => {}
            ".." => return Err(FileServiceError::PathTraversalNotAllowed),
            value => parts.push(value),
        }
    }
    if parts.is_empty() {
        Ok(String::new())
    } else {
        Ok(parts.join("/"))
    }
}

/// Reject secrets and VCS metadata from every code-grep traversal.
/// Từ chối secret và metadata VCS trong mọi lần duyệt code-grep.
pub fn is_denied_path(relative_path: &str) -> bool {
    let normalized = relative_path.replace('\\', "/").to_ascii_lowercase();
    let segments: Vec<&str> = normalized.split('/').collect();
    segments.contains(&".forgerust")
        || segments.contains(&".git")
        || segments.iter().any(|segment| {
            *segment == ".env"
                || segment.starts_with(".env.")
                || matches!(*segment, "id_rsa" | "id_ed25519" | "id_ecdsa" | "id_dsa")
        })
        || segments.iter().any(|segment| {
            [".pem", ".key", ".p12", ".pfx", ".jks"]
                .iter()
                .any(|suffix| segment.ends_with(suffix))
        })
}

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

#[cfg(test)]
mod tests {
    use super::*;

    /// Verify denied secrets and VCS metadata while allowing ordinary source paths.
    /// Kiểm tra secret/metadata bị chặn và đường dẫn source bình thường được phép.
    #[test]
    fn denied_paths_cover_secrets_and_git() {
        for path in [
            ".git/config",
            ".git/HEAD",
            "sub/.git/index",
            ".env",
            ".env.local",
            "config/.env.production",
            "keys/id_rsa",
            "keys/id_ed25519",
            "keys/id_ecdsa",
            "keys/id_dsa",
            "keys/identity.p12",
            "keys/identity.pfx",
            "keys/store.jks",
            "certs/server.pem",
            "secrets/app.key",
        ] {
            assert!(is_denied_path(path), "{path}");
        }
        for path in [
            "src/main.rs",
            "docs/env-guide.md",
            "src/key_store.rs",
            ".github/workflows/ci.yml",
        ] {
            assert!(!is_denied_path(path), "{path}");
        }
    }

    /// Normalize separators and dot segments without accepting traversal or absolute paths.
    /// Chuẩn hóa separator và dot segment, đồng thời từ chối traversal/absolute path.
    #[test]
    fn normalize_paths_is_bounded() {
        assert_eq!(
            normalize_relative_path("./src\\lib.rs").unwrap(),
            "src/lib.rs"
        );
        assert_eq!(normalize_relative_path(".").unwrap(), "");
        assert!(normalize_relative_path("../outside").is_err());
        assert!(normalize_relative_path("/etc/passwd").is_err());
        assert!(normalize_relative_path("a\0b").is_err());
        assert!(normalize_relative_path(r"C:\secret").is_err());
        assert!(normalize_relative_path(r"\\host\share").is_err());
        assert!(normalize_relative_path("").is_err());
        assert!(normalize_relative_path("src/\nsecret").is_err());
        assert!(normalize_relative_path("src/\u{0085}secret").is_err());
    }
}
