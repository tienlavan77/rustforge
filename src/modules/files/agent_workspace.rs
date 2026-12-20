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

    /// Preserve an uncertain invocation root for operator reconciliation without exposing content.
    /// Giữ root invocation chưa rõ cho operator đối soát, không lộ nội dung.
    pub(crate) fn retain(mut self) {
        self.0 = PathBuf::new();
    }

    /// Remove only this run's owned directory after child cleanup.
    /// Chỉ xóa directory do run này sở hữu sau khi dọn process con.
    pub(crate) fn close(mut self) -> io::Result<()> {
        let path = std::mem::take(&mut self.0);
        fs::remove_dir_all(path)
    }
}

impl Drop for AgentWorkspace {
    /// Clean up failed spawn paths without removing another run's directory.
    /// Dọn đường spawn lỗi mà không xóa directory của run khác.
    fn drop(&mut self) {
        if self.0.as_os_str().is_empty() {
            return;
        }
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

    /// Hash a bounded host-selected source inventory without exposing its contents.
    /// Hash inventory source bounded do host chọn, không lộ nội dung.
    pub(crate) fn native_source_manifest_sha(path: &Path) -> io::Result<String> {
        use std::io::Read;
        let canonical = Self::agent_runtime_executable(path)?;
        let mut bytes = Vec::new();
        fs::File::open(canonical)?
            .take(1_048_577)
            .read_to_end(&mut bytes)?;
        if bytes.is_empty() || bytes.len() > 1_048_576 {
            return Err(io::Error::other("native_source_manifest_size"));
        }
        Ok(super::checksum::calculate(&bytes))
    }

    /// Hash a trusted executable in bounded chunks without bypassing the FileService boundary.
    /// Hash executable tin cậy theo chunk bounded qua boundary FileService.
    pub(crate) fn native_artifact_sha(path: &Path) -> io::Result<String> {
        use sha2::{Digest, Sha256};
        use std::io::Read;
        let canonical = Self::agent_runtime_executable(path)?;
        let mut file = fs::File::open(canonical)?;
        if file.metadata()?.len() > 1_073_741_824 {
            return Err(io::Error::other("native_artifact_too_large"));
        }
        let mut hash = Sha256::new();
        let mut bytes = [0; 65536];
        loop {
            let count = file.read(&mut bytes)?;
            if count == 0 {
                break;
            }
            hash.update(&bytes[..count]);
        }
        Ok(format!("sha256:{:x}", hash.finalize()))
    }

    /// Check removal of a UUID-owned invocation root through the filesystem service boundary.
    /// Kiểm tra xóa root invocation UUID qua boundary filesystem service.
    #[cfg(test)]
    pub(crate) fn native_invoke_exists(id: Uuid) -> io::Result<bool> {
        Ok(std::env::current_dir()?
            .join(".forgerust/tmp/native-invoke")
            .join(id.to_string())
            .try_exists()?)
    }

    /// Allocate an invocation-owned scratch directory with validated UUID and no symlink traversal.
    /// Cấp scratch thuộc invocation với UUID hợp lệ và không đi qua symlink.
    pub(crate) fn native_invoke_workspace(id: Uuid) -> io::Result<AgentWorkspace> {
        use std::os::unix::fs::DirBuilderExt;
        let mut parent = std::env::current_dir()?.canonicalize()?;
        for part in [".forgerust", "tmp", "native-invoke"] {
            parent.push(part);
            match fs::DirBuilder::new().mode(0o700).create(&parent) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
            if !fs::symlink_metadata(&parent)?.file_type().is_dir() {
                return Err(io::Error::other("native_invocation_root_invalid"));
            }
        }
        let root = parent.join(id.to_string());
        fs::DirBuilder::new().mode(0o700).create(&root)?;
        Ok(AgentWorkspace(root))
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
