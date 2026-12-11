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
