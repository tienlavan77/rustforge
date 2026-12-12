//! FileService-owned empty ACP scratch directories; never imply these are an OS sandbox.
//! Thư mục scratch ACP rỗng thuộc FileService; không coi đây là sandbox hệ điều hành.

use super::service::FileService;
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use uuid::Uuid;

/// Own a private per-run scratch directory until supervised processes have exited.
/// Sở hữu scratch private mỗi run tới khi process được giám sát đã thoát.
pub(crate) struct AgentWorkspace(PathBuf);

impl AgentWorkspace {
    /// Return the host-selected scratch path, never a project path supplied by a prompt.
    /// Trả path scratch do host chọn, không lấy path project từ prompt.
    pub(crate) fn path(&self) -> &Path {
        &self.0
    }

    /// Remove only this run's owned directory after child cleanup.
    /// Chỉ xóa directory do run này sở hữu sau khi dọn process con.
    pub(crate) fn close(self) -> io::Result<()> {
        fs::remove_dir_all(&self.0)
    }
}

impl Drop for AgentWorkspace {
    /// Clean up failed spawn paths without removing another run's directory.
    /// Dọn đường spawn lỗi mà không xóa directory của run khác.
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl FileService {
    /// Read only the approved provider/model from an operator-selected bounded Codex profile.
    /// Chỉ đọc provider/model đã duyệt từ profile Codex bounded do operator chọn.
    pub(crate) fn agent_gateway_profile(path: &Path) -> io::Result<(String, String, String)> {
        use std::io::Read;
        if !path.is_absolute() {
            return Err(io::Error::other("missing_auth_profile"));
        }
        let mut bytes = Vec::new();
        fs::File::open(path)?.take(65537).read_to_end(&mut bytes)?;
        if bytes.len() > 65536 {
            return Err(io::Error::other("auth_profile_too_large"));
        }
        let profile: toml::Value = toml::from_str(
            std::str::from_utf8(&bytes).map_err(|_| io::Error::other("auth_profile_invalid"))?,
        )
        .map_err(|_| io::Error::other("auth_profile_invalid"))?;
        let provider = profile
            .get("model_provider")
            .and_then(toml::Value::as_str)
            .and_then(|name| profile.get("model_providers")?.get(name))
            .ok_or_else(|| io::Error::other("missing_auth_profile"))?;
        let origin = provider
            .get("base_url")
            .and_then(toml::Value::as_str)
            .ok_or_else(|| io::Error::other("missing_auth_profile"))?
            .to_owned();
        let key = provider
            .get("experimental_bearer_token")
            .and_then(toml::Value::as_str)
            .map(str::to_owned)
            .or_else(|| std::env::var("CODEX_API_KEY").ok())
            .or_else(|| std::env::var("OPENAI_API_KEY").ok())
            .ok_or_else(|| io::Error::other("missing_auth_profile"))?;
        let model = profile
            .get("model")
            .and_then(toml::Value::as_str)
            .ok_or_else(|| io::Error::other("missing_auth_profile"))?
            .to_owned();
        Ok((origin, key, model))
    }

    /// Validate one operator-selected runtime directory without exposing arbitrary project reads.
    /// Kiểm tra directory runtime do operator chọn, không mở quyền đọc project tùy ý.
    pub(crate) fn agent_runtime_directory(path: &Path) -> io::Result<PathBuf> {
        if !path.is_absolute() {
            return Err(io::Error::other("runner_runtime_invalid"));
        }
        let canonical = path.canonicalize()?;
        if !canonical.is_dir() {
            return Err(io::Error::other("runner_runtime_invalid"));
        }
        Ok(canonical)
    }

    /// Validate a trusted executable mount at the FileService bootstrap boundary.
    /// Kiểm tra executable mount tin cậy tại boundary bootstrap FileService.
    pub(crate) fn agent_runtime_executable(path: &Path) -> io::Result<PathBuf> {
        if !path.is_absolute() {
            return Err(io::Error::other("runner_runtime_invalid"));
        }
        let canonical = path.canonicalize()?;
        if !canonical.is_file() {
            return Err(io::Error::other("runner_runtime_invalid"));
        }
        Ok(canonical)
    }

    /// Create private scratch under repository-local .forgerust/tmp with symlinks rejected.
    /// Tạo scratch private trong .forgerust/tmp local và từ chối symlink.
    pub(crate) fn agent_workspace() -> io::Result<AgentWorkspace> {
        use std::os::unix::fs::DirBuilderExt;
        let mut parent = std::env::current_dir()?.canonicalize()?;
        for part in [".forgerust", "tmp"] {
            parent.push(part);
            match fs::DirBuilder::new().mode(0o700).create(&parent) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
            if !fs::symlink_metadata(&parent)?.file_type().is_dir() {
                return Err(io::Error::other(
                    "ACP scratch parent must be a directory, not a symlink",
                ));
            }
        }
        let path = parent.join(format!("agent-{}", Uuid::new_v4()));
        fs::DirBuilder::new().mode(0o700).create(&path)?;
        Ok(AgentWorkspace(path))
    }
}
