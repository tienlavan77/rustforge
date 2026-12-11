//! Durable edit journals, guarded publication and checksum-based restart rollback inside FileService.
//! Journal edit bền vững, publish có guard và rollback restart bằng checksum trong FileService.

use super::{checksum, error::FileServiceError, path_policy, service::FileService};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use uuid::Uuid;

const FILE_LIMIT: usize = 8 * 1024 * 1024;
const JOURNAL_LIMIT: usize = 256;

/// A frozen generation's requested change; bytes stay out of manifests and responses.
/// Thay đổi thuộc generation đã đóng băng; bytes không vào manifest hoặc response.
#[derive(Debug, Clone)]
pub struct WorkspaceChange {
    pub path: String,
    pub base_sha256: Option<String>,
    pub content: Option<Vec<u8>>,
}

/// Recovery states refer to durable disk progress, independently of RAM staging.
/// State recovery mô tả tiến độ đĩa bền vững, độc lập với staging RAM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransactionState {
    Prepared,
    Publishing,
    Committed,
    RolledBack,
    RecoveryRequired,
}

/// Exact operation evidence and durable post-processing acknowledgement for one path.
/// Evidence operation chính xác và xác nhận hậu xử lý bền vững cho một path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommittedPath {
    pub path: String,
    pub event: String,
    pub old_sha256: Option<String>,
    pub new_sha256: Option<String>,
    pub queued: bool,
    #[serde(default)]
    pub acknowledged: bool,
}

/// Metadata-only receipt persisted before publication and retained until jobs are durable.
/// Receipt chỉ có metadata được lưu trước publish và giữ đến khi job bền vững.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitReceipt {
    pub transaction_id: String,
    pub project_id: u64,
    pub workspace_id: String,
    pub generation: u64,
    pub state: TransactionState,
    pub paths: Vec<CommittedPath>,
}

/// Hold a cooperative cross-process disk gate for the full reader or publisher lifetime.
/// Giữ gate đĩa liên process cho toàn bộ thời gian đọc hoặc publish có hợp tác.
#[derive(Debug)]
pub struct ProjectReadGuard {
    _lock: File,
}

/// Pinned directory handles keep operations from following attacker-controlled path components.
/// Handle thư mục được pin ngăn operation theo component path do bên ngoài kiểm soát.
struct Directory {
    file: File,
}

impl Directory {
    /// Open a directory without following the final component; Linux is the supported contract.
    /// Mở thư mục không theo symlink cuối; Linux là platform được hỗ trợ.
    fn open(path: &Path) -> Result<Self, FileServiceError> {
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::OpenOptionsExt;
            Ok(Self {
                file: OpenOptions::new()
                    .read(true)
                    .custom_flags(0x10000 | 0x20000)
                    .open(path)?,
            })
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = path;
            Err(FileServiceError::RecoveryRequired)
        }
    }

    /// Address children relative to a pinned directory rather than a mutable ancestor pathname.
    /// Truy cập con tương đối với thư mục pin thay vì pathname cha có thể thay đổi.
    fn path(&self) -> PathBuf {
        use std::os::fd::AsRawFd;
        PathBuf::from(format!("/proc/self/fd/{}", self.file.as_raw_fd()))
    }

    /// Open or securely create one directory child, synchronizing its parent entry.
    /// Mở hoặc tạo an toàn thư mục con, sync entry ở thư mục cha.
    fn child(&self, name: &str, create: bool) -> Result<Self, FileServiceError> {
        let path = self.path().join(name);
        if create {
            use std::os::unix::fs::DirBuilderExt;
            match fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => self.file.sync_all()?,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
        }
        Self::open(&path)
    }

    /// Reject handles moved outside the canonical project before acting on source paths.
    /// Từ chối handle bị chuyển ra ngoài project canonical trước thao tác source.
    fn confined(&self, root: &Path) -> Result<(), FileServiceError> {
        if !fs::read_link(self.path())?.starts_with(root) {
            return Err(FileServiceError::SymlinkOutsideProjectRoot);
        }
        Ok(())
    }
}

/// Open a regular, non-symlink file with bounded allocation; explicit absence stays distinct.
/// Mở file thường không symlink với cấp phát bounded; phân biệt rõ file không tồn tại.
fn read_at(dir: &Directory, name: &str, limit: usize) -> Result<Option<Vec<u8>>, FileServiceError> {
    use std::os::unix::fs::OpenOptionsExt;
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(0x20000 | 0x800)
        .open(dir.path().join(name))
    {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    if !file.metadata()?.is_file() {
        return Err(FileServiceError::RecoveryRequired);
    }
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(FileServiceError::ReadLimitExceeded);
    }
    Ok(Some(bytes))
}

/// Create private bytes exclusively and sync before their directory is published.
/// Tạo bytes private theo create-only và sync trước khi publish thư mục.
fn artifact(dir: &Directory, name: &str, bytes: &[u8]) -> Result<(), FileServiceError> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(0x20000)
        .open(dir.path().join(name))?;
    file.write_all(bytes)?;
    file.sync_all()?;
    dir.file.sync_all()?;
    Ok(())
}

/// Persist metadata with file fsync, atomic rename, then directory fsync on Linux.
/// Lưu metadata bằng fsync file, rename atomic rồi fsync thư mục trên Linux.
fn save(dir: &Directory, receipt: &CommitReceipt) -> Result<(), FileServiceError> {
    let bytes = serde_json::to_vec(receipt).map_err(io::Error::other)?;
    let temp = format!("manifest-{}", Uuid::new_v4());
    artifact(dir, &temp, &bytes)?;
    fs::rename(dir.path().join(temp), dir.path().join("manifest.json"))?;
    dir.file.sync_all()?;
    Ok(())
}

/// Resolve only normalized source paths with no-follow parents, optionally creating directories.
/// Resolve riêng path source chuẩn hóa với cha no-follow, tùy chọn tạo thư mục.
fn source_parent(
    root: &Path,
    path: &str,
    create: bool,
) -> Result<(Directory, String), FileServiceError> {
    let normalized = path_policy::normalize_relative_path(path)?;
    if normalized != path
        || path.is_empty()
        || path.len() > 4096
        || path_policy::is_denied_path(path)
    {
        return Err(FileServiceError::ProtectedPath("edit path".into()));
    }
    let mut parts = path.split('/').collect::<Vec<_>>();
    let name = parts
        .pop()
        .ok_or(FileServiceError::RecoveryRequired)?
        .to_owned();
    let mut dir = Directory::open(root)?;
    for part in parts {
        dir = dir.child(part, create)?;
    }
    dir.confined(root)?;
    Ok((dir, name))
}

/// Read source using the same no-follow boundary used during publication and recovery.
/// Đọc source qua cùng boundary no-follow được dùng khi publish và recovery.
fn source(root: &Path, path: &str) -> Result<Option<Vec<u8>>, FileServiceError> {
    let (dir, name) = match source_parent(root, path, false) {
        Ok(value) => value,
        Err(FileServiceError::FileNotFound) => return Ok(None),
        Err(e) => return Err(e),
    };
    read_at(&dir, &name, FILE_LIMIT)
}

/// Compute optional existence/checksum evidence without conflating errors with absence.
/// Tính evidence tồn tại/checksum tùy chọn, không đánh đồng lỗi với file thiếu.
fn sha(bytes: &Option<Vec<u8>>) -> Option<String> {
    bytes.as_deref().map(checksum::calculate)
}

/// Open private journals and lock the stable project inode before scanning any journal.
/// Mở journal private và khóa inode ổn định của project trước khi quét journal.
fn gate(root: &Path, exclusive: bool) -> Result<(Directory, File), FileServiceError> {
    use std::os::unix::fs::OpenOptionsExt;
    let root_dir = Directory::open(root).map_err(|e| match e {
        FileServiceError::FileNotFound => FileServiceError::ProjectRootMissing,
        other => other,
    })?;
    let dir = root_dir
        .child(".forgerust", true)?
        .child("edit-transactions", true)?;
    dir.confined(root)?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(0x20000)
        .open(dir.path().join("lock"))?;
    let result = if exclusive {
        lock.try_lock()
    } else {
        lock.try_lock_shared()
    };
    result.map_err(|_| FileServiceError::WorkspaceBusy)?;
    Ok((dir, lock))
}

/// Validate untrusted restart metadata before any source operation is attempted.
/// Xác minh metadata restart không tin cậy trước mọi operation source.
fn load(dir: &Directory, id: &str, project_id: u64) -> Result<CommitReceipt, FileServiceError> {
    let bytes =
        read_at(dir, "manifest.json", 512 * 1024)?.ok_or(FileServiceError::RecoveryRequired)?;
    let receipt: CommitReceipt =
        serde_json::from_slice(&bytes).map_err(|_| FileServiceError::RecoveryRequired)?;
    if receipt.transaction_id != id
        || Uuid::parse_str(id).is_err()
        || receipt.project_id != project_id
        || receipt.paths.len() > 256
        || Uuid::parse_str(&receipt.workspace_id).is_err()
    {
        return Err(FileServiceError::RecoveryRequired);
    }
    let mut last: Option<&str> = None;
    for entry in &receipt.paths {
        if path_policy::normalize_relative_path(&entry.path)? != entry.path
            || entry.path.is_empty()
            || entry.path.len() > 4096
            || path_policy::is_denied_path(&entry.path)
            || last.is_some_and(|s| s >= entry.path.as_str())
        {
            return Err(FileServiceError::RecoveryRequired);
        }
        if entry.event
            != match (&entry.old_sha256, &entry.new_sha256) {
                (None, Some(_)) => "create",
                (Some(_), Some(_)) => "modify",
                (Some(_), None) => "delete",
                _ => return Err(FileServiceError::RecoveryRequired),
            }
        {
            return Err(FileServiceError::RecoveryRequired);
        }
        for digest in [&entry.old_sha256, &entry.new_sha256].into_iter().flatten() {
            if digest.len() != 71
                || !digest.starts_with("sha256:")
                || !digest[7..].bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err(FileServiceError::RecoveryRequired);
            }
        }
        last = Some(&entry.path);
    }
    Ok(receipt)
}

/// Enumerate bounded transaction IDs; private incomplete directories never become source input.
/// Liệt kê ID transaction bounded; thư mục private chưa hoàn tất không thành input source.
fn journals(dir: &Directory) -> Result<Vec<String>, FileServiceError> {
    let mut ids = Vec::new();
    for entry in fs::read_dir(dir.path())? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == "lock" {
            continue;
        }
        if !entry.file_type()?.is_dir() || Uuid::parse_str(&name).is_err() {
            return Err(FileServiceError::RecoveryRequired);
        }
        if ids.len() >= JOURNAL_LIMIT {
            return Err(FileServiceError::ReadLimitExceeded);
        }
        ids.push(name);
    }
    ids.sort();
    Ok(ids)
}

/// Roll back only known old/new states; unknown external bytes are preserved and block readiness.
/// Chỉ rollback state old/new đã biết; giữ bytes ngoài transaction và chặn readiness.
fn rollback(
    root: &Path,
    dir: &Directory,
    receipt: &mut CommitReceipt,
) -> Result<(), FileServiceError> {
    for (index, entry) in receipt.paths.iter().enumerate().rev() {
        let current = sha(&source(root, &entry.path)?);
        if current == entry.old_sha256 {
            continue;
        }
        if current != entry.new_sha256 {
            receipt.state = TransactionState::RecoveryRequired;
            save(dir, receipt)?;
            return Err(FileServiceError::RecoveryRequired);
        }
        let (parent, name) = source_parent(root, &entry.path, entry.old_sha256.is_some())?;
        parent.confined(root)?;
        if entry.new_sha256.is_some() {
            use std::os::unix::fs::MetadataExt;
            let target = fs::symlink_metadata(parent.path().join(&name))?;
            let published = fs::symlink_metadata(dir.path().join(format!("new-{index}")))?;
            if target.dev() != published.dev() || target.ino() != published.ino() {
                receipt.state = TransactionState::RecoveryRequired;
                save(dir, receipt)?;
                return Err(FileServiceError::RecoveryRequired);
            }
        }

        if let Some(expected) = &entry.old_sha256 {
            let backup = read_at(dir, &format!("old-{index}"), FILE_LIMIT)?
                .ok_or(FileServiceError::RecoveryRequired)?;
            if checksum::calculate(&backup) != *expected {
                return Err(FileServiceError::RecoveryRequired);
            }
            let target = parent.path().join(&name);
            if entry.new_sha256.is_none() {
                fs::hard_link(dir.path().join(format!("old-{index}")), target)?;
            } else {
                let temp = format!("rollback-{}", Uuid::new_v4());
                fs::hard_link(
                    dir.path().join(format!("old-{index}")),
                    dir.path().join(&temp),
                )?;
                fs::rename(dir.path().join(temp), target)?;
            }
        } else {
            fs::remove_file(parent.path().join(name))?;
        }
        parent.file.sync_all()?;
    }
    receipt.state = TransactionState::RolledBack;
    save(dir, receipt)
}

impl FileService {
    /// Read only protected project identity without taking the source publication gate.
    /// Chỉ đọc identity project được bảo vệ mà không lấy gate publication source.
    /// Edit journals cannot mutate this fixed path; no caller-supplied path is accepted.
    /// Journal edit không được sửa path cố định này; không nhận path từ caller.
    pub async fn read_project_metadata(
        &self,
        project_id: u64,
    ) -> Result<super::model::FileContent, FileServiceError> {
        let root = self.root(project_id).await?;
        tokio::task::spawn_blocking(move || {
            let content = Self::project_metadata_at(&root)?;
            Ok(super::model::FileContent {
                path: ".forgerust/project.json".into(),
                checksum: checksum::calculate(&content),
                content,
            })
        })
        .await
        .map_err(|e| FileServiceError::Filesystem(io::Error::other(e)))?
    }

    /// Open fixed metadata through pinned no-follow directories with a bounded read.
    /// Mở metadata cố định qua directory pin no-follow và đọc có giới hạn.
    fn project_metadata_at(root: &Path) -> Result<Vec<u8>, FileServiceError> {
        let root = fs::canonicalize(root)?;
        let dir = Directory::open(&root)?.child(".forgerust", false)?;
        dir.confined(&root)?;
        read_at(&dir, "project.json", 64 * 1024)?.ok_or(FileServiceError::FileNotFound)
    }

    /// Block readers while publication is active or an interrupted journal needs recovery.
    /// Chặn reader khi publish đang chạy hoặc journal gián đoạn cần recovery.
    pub async fn workspace_read_guard(
        &self,
        project_id: u64,
    ) -> Result<ProjectReadGuard, FileServiceError> {
        let root = self.root(project_id).await?;
        Self::workspace_read_guard_at(&root, project_id)
    }

    /// Acquire the synchronous FileService readiness boundary for one resolved project root.
    /// Nhận boundary readiness FileService đồng bộ cho root project đã resolve.
    pub(super) fn workspace_read_guard_at(
        root: &Path,
        project_id: u64,
    ) -> Result<ProjectReadGuard, FileServiceError> {
        let (dir, lock) = gate(root, false)?;
        for id in journals(&dir)? {
            let child = dir.child(&id, false)?;
            let receipt = load(&child, &id, project_id)?;
            if !matches!(
                receipt.state,
                TransactionState::Committed | TransactionState::RolledBack
            ) {
                return Err(FileServiceError::RecoveryRequired);
            }
        }
        Ok(ProjectReadGuard { _lock: lock })
    }

    /// Retry only cooperative gate contention with a bounded async delay and no held lock.
    /// Chỉ retry tranh chấp gate hợp tác bằng delay async bounded, không giữ lock.
    pub(super) async fn workspace_write_guard_wait(
        root: &Path,
        project_id: u64,
    ) -> Result<ProjectReadGuard, FileServiceError> {
        for attempt in 0..=20 {
            match Self::workspace_write_guard_at(root, project_id) {
                Err(FileServiceError::WorkspaceBusy) if attempt < 20 => {
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
                result => return result,
            }
        }
        Err(FileServiceError::WorkspaceBusy)
    }

    /// Serialize ordinary ForgeRust writers with journal publication and reject interrupted batches.
    /// Tuần tự hóa writer ForgeRust thông thường với publish journal và chặn batch gián đoạn.
    pub(super) fn workspace_write_guard_at(
        root: &Path,
        project_id: u64,
    ) -> Result<ProjectReadGuard, FileServiceError> {
        let (dir, lock) = gate(root, true)?;
        for id in journals(&dir)? {
            let receipt = load(&dir.child(&id, false)?, &id, project_id)?;
            if !matches!(
                receipt.state,
                TransactionState::Committed | TransactionState::RolledBack
            ) {
                return Err(FileServiceError::RecoveryRequired);
            }
        }
        Ok(ProjectReadGuard { _lock: lock })
    }

    /// Read an optional edit base with the publication no-follow, denylist and bounded-read policy.
    /// Đọc edit base tùy chọn theo cùng policy no-follow, denylist và bounded của publish.
    pub async fn read_workspace_base(
        &self,
        project_id: u64,
        path: &str,
    ) -> Result<Option<Vec<u8>>, FileServiceError> {
        let root = self.root(project_id).await?;
        let _guard = Self::workspace_read_guard_at(&root, project_id)?;
        source(&fs::canonicalize(root)?, path)
    }

    /// Commit one frozen generation using durable preimages, manifest, guarded publish and rollback.
    /// Commit generation đóng băng bằng preimage bền vững, manifest, publish guard và rollback.
    pub async fn commit_workspace(
        &self,
        project_id: u64,
        workspace_id: &str,
        generation: u64,
        changes: Vec<WorkspaceChange>,
    ) -> Result<CommitReceipt, FileServiceError> {
        let root = self.root(project_id).await?;
        let workspace_id = workspace_id.to_owned();
        tokio::task::spawn_blocking(move || {
            Self::commit_workspace_at(&root, project_id, &workspace_id, generation, changes, None)
        })
        .await
        .map_err(|e| FileServiceError::Filesystem(io::Error::other(e)))?
    }

    /// Execute the journal protocol; fault injection is private and used only by FileService tests.
    /// Thực thi giao thức journal; fault injection private chỉ dành cho test FileService.
    fn commit_workspace_at(
        root: &Path,
        project_id: u64,
        workspace_id: &str,
        generation: u64,
        mut changes: Vec<WorkspaceChange>,
        fault_after: Option<usize>,
    ) -> Result<CommitReceipt, FileServiceError> {
        if changes.is_empty() || changes.len() > 256 || Uuid::parse_str(workspace_id).is_err() {
            return Err(FileServiceError::RecoveryRequired);
        }
        let root = fs::canonicalize(root)?;
        let (journals_dir, _lock) = gate(&root, true)?;
        Self::recover_at(&root, &journals_dir, project_id)?;
        if journals(&journals_dir)?.len() >= JOURNAL_LIMIT - 1 {
            return Err(FileServiceError::ReadLimitExceeded);
        }
        changes.sort_by(|a, b| a.path.cmp(&b.path));
        let mut total = 0usize;
        let mut old_bytes = Vec::new();
        let mut paths = Vec::new();
        for (i, change) in changes.iter().enumerate() {
            if i > 0 && changes[i - 1].path == change.path {
                return Err(FileServiceError::RecoveryRequired);
            }
            let old = source(&root, &change.path)?;
            if sha(&old) != change.base_sha256 {
                return Err(FileServiceError::ChecksumMismatch {
                    expected: change.base_sha256.clone().unwrap_or_default(),
                    actual: sha(&old).unwrap_or_default(),
                });
            }
            let new = change.content.as_ref();
            total = total.saturating_add(new.map_or(0, Vec::len));
            if total > 32 * 1024 * 1024
                || new.is_some_and(|b| b.len() > FILE_LIMIT)
                || (old.is_none() && new.is_none())
            {
                return Err(FileServiceError::ReadLimitExceeded);
            }
            paths.push(CommittedPath {
                path: change.path.clone(),
                event: if new.is_none() {
                    "delete"
                } else if old.is_none() {
                    "create"
                } else {
                    "modify"
                }
                .into(),
                old_sha256: change.base_sha256.clone(),
                new_sha256: new.map(|b| checksum::calculate(b)),
                queued: false,
                acknowledged: false,
            });
            old_bytes.push(old);
        }
        let id = Uuid::new_v4().to_string();
        let dir = journals_dir.child(&id, true)?;
        // Publish Prepared only after all bounded artifacts are synced. No source mutation precedes it.
        // Chỉ publish Prepared khi mọi artifact bounded đã sync. Không đổi source trước mốc này.
        for (i, change) in changes.iter().enumerate() {
            if let Some(bytes) = &old_bytes[i] {
                artifact(&dir, &format!("old-{i}"), bytes)?;
                let (parent, name) = source_parent(&root, &changes[i].path, false)?;
                let permissions = fs::metadata(parent.path().join(name))?.permissions();
                fs::set_permissions(dir.path().join(format!("old-{i}")), permissions.clone())?;
                File::open(dir.path().join(format!("old-{i}")))?.sync_all()?;
            }
            if let Some(bytes) = &change.content {
                artifact(&dir, &format!("new-{i}"), bytes)?;
                use std::os::unix::fs::PermissionsExt;
                let mode = if old_bytes[i].is_some() {
                    fs::metadata(dir.path().join(format!("old-{i}")))?.permissions()
                } else {
                    fs::Permissions::from_mode(0o644)
                };
                fs::set_permissions(dir.path().join(format!("new-{i}")), mode)?;
                File::open(dir.path().join(format!("new-{i}")))?.sync_all()?;
            }
        }
        let mut receipt = CommitReceipt {
            transaction_id: id,
            project_id,
            workspace_id: workspace_id.into(),
            generation,
            state: TransactionState::Prepared,
            paths,
        };
        save(&dir, &receipt)?;
        receipt.state = TransactionState::Publishing;
        save(&dir, &receipt)?;
        let outcome = (|| {
            for (i, entry) in receipt.paths.iter().enumerate() {
                if fault_after == Some(i) {
                    return Err(FileServiceError::Filesystem(io::Error::other(
                        "injected publish failure",
                    )));
                }
                #[cfg(test)]
                if fault_after == Some(4000 + i) && entry.old_sha256.is_none() {
                    let bytes = read_at(&dir, &format!("new-{i}"), FILE_LIMIT)?
                        .ok_or(FileServiceError::RecoveryRequired)?;
                    let (parent, name) = source_parent(&root, &entry.path, true)?;
                    artifact(&parent, &name, &bytes)?;
                }
                if sha(&source(&root, &entry.path)?) != entry.old_sha256 {
                    return Err(FileServiceError::RecoveryRequired);
                }
                let (parent, name) = source_parent(&root, &entry.path, entry.new_sha256.is_some())?;
                parent.confined(&root)?;
                let target = parent.path().join(name);
                if entry.new_sha256.is_none() {
                    // Retain the removed inode until finalize/recovery, with durable rename evidence.
                    // Giữ inode bị xóa đến finalize/recovery, có evidence rename bền vững.
                    fs::rename(target, dir.path().join(format!("removed-{i}")))?;
                    dir.file.sync_all()?;
                } else if entry.old_sha256.is_none() {
                    fs::hard_link(dir.path().join(format!("new-{i}")), target)?;
                } else {
                    let temp = format!("publish-{i}");
                    fs::hard_link(dir.path().join(format!("new-{i}")), dir.path().join(&temp))?;
                    fs::rename(dir.path().join(temp), target)?;
                }
                parent.file.sync_all()?;
                #[cfg(test)]
                if fault_after == Some(1000 + i) {
                    std::process::exit(86);
                }
            }
            for entry in &receipt.paths {
                if sha(&source(&root, &entry.path)?) != entry.new_sha256 {
                    return Err(FileServiceError::RecoveryRequired);
                }
            }
            if fault_after == Some(receipt.paths.len()) {
                return Err(FileServiceError::Filesystem(io::Error::other(
                    "injected terminal failure",
                )));
            }
            Ok(())
        })();
        if let Err(error) = outcome {
            rollback(&root, &dir, &mut receipt)?;
            return Err(error);
        }
        receipt.state = TransactionState::Committed;
        save(&dir, &receipt)?;
        #[cfg(test)]
        if fault_after == Some(3000) {
            std::process::exit(86);
        }
        Ok(receipt)
    }

    /// Roll back interrupted disk transactions and return durable committed receipts needing jobs.
    /// Rollback transaction đĩa gián đoạn và trả receipt committed bền vững còn cần job.
    pub async fn recover_workspace_commits(
        &self,
        project_id: u64,
    ) -> Result<Vec<CommitReceipt>, FileServiceError> {
        let root = self.root(project_id).await?;
        tokio::task::spawn_blocking(move || {
            let root = fs::canonicalize(root)?;
            let (dir, _lock) = gate(&root, true)?;
            Self::recover_at(&root, &dir, project_id)
        })
        .await
        .map_err(|e| FileServiceError::Filesystem(io::Error::other(e)))?
    }

    /// Recover solely from checked metadata and actual checksums, never from RAM or progress guesses.
    /// Recovery chỉ theo metadata kiểm chứng và checksum thật, không dựa RAM hay đoán progress.
    fn recover_at(
        root: &Path,
        journals_dir: &Directory,
        project_id: u64,
    ) -> Result<Vec<CommitReceipt>, FileServiceError> {
        let mut pending = Vec::new();
        let ids = journals(journals_dir)?;
        let mut prune_budget = ids.len().saturating_sub(64);
        for id in ids {
            let dir = journals_dir.child(&id, false)?;
            // A crash before Prepared cannot have touched source. Remove only this private directory.
            // Crash trước Prepared chưa thể đổi source. Chỉ xóa thư mục private này.
            if read_at(&dir, "manifest.json", 512 * 1024)?.is_none() {
                fs::remove_dir_all(journals_dir.path().join(id))?;
                journals_dir.file.sync_all()?;
                continue;
            }
            let mut receipt = load(&dir, &id, project_id)?;
            if matches!(
                receipt.state,
                TransactionState::Prepared
                    | TransactionState::Publishing
                    | TransactionState::RecoveryRequired
            ) {
                rollback(root, &dir, &mut receipt)?;
            }
            if receipt.state == TransactionState::Committed
                && receipt.paths.iter().any(|p| !p.acknowledged)
            {
                pending.push(receipt);
            } else if prune_budget > 0
                && (receipt.state == TransactionState::RolledBack
                    || (receipt.state == TransactionState::Committed
                        && receipt.paths.iter().all(|p| p.acknowledged)))
            {
                fs::remove_dir_all(journals_dir.path().join(id))?;
                journals_dir.file.sync_all()?;
                prune_budget -= 1;
            }
        }
        Ok(pending)
    }

    /// Acknowledge one queue path idempotently; revalidate scope and avoid repeated durable writes.
    /// Xác nhận path queue idempotent; kiểm chứng scope và tránh lặp ghi bền vững.
    pub async fn acknowledge_workspace_job(
        &self,
        project_id: u64,
        id: &str,
        path: &str,
    ) -> Result<(), FileServiceError> {
        if Uuid::parse_str(id).is_err()
            || path_policy::normalize_relative_path(path).ok().as_deref() != Some(path)
        {
            return Err(FileServiceError::RecoveryRequired);
        }
        let root = self.root(project_id).await?;
        let (journals_dir, _lock) = gate(&root, true)?;
        let dir = journals_dir.child(id, false)?;
        let mut receipt = load(&dir, id, project_id)?;
        if receipt.state != TransactionState::Committed {
            return Err(FileServiceError::RecoveryRequired);
        }
        let item = receipt
            .paths
            .iter_mut()
            .find(|item| item.path == path)
            .ok_or(FileServiceError::RecoveryRequired)?;
        if item.queued {
            return Ok(());
        }
        item.queued = true;
        save(&dir, &receipt)
    }

    /// Persist publication acknowledgement once per path, separately from durable queue delivery.
    /// Chỉ lưu xác nhận publication một lần mỗi path, tách biệt với giao queue bền vững.
    pub async fn acknowledge_workspace_publication(
        &self,
        project_id: u64,
        id: &str,
        path: &str,
    ) -> Result<(), FileServiceError> {
        if Uuid::parse_str(id).is_err() {
            return Err(FileServiceError::RecoveryRequired);
        }
        let root = self.root(project_id).await?;
        let (journals_dir, _lock) = gate(&root, true)?;
        let dir = journals_dir.child(id, false)?;
        let mut receipt = load(&dir, id, project_id)?;
        if receipt.state != TransactionState::Committed {
            return Err(FileServiceError::RecoveryRequired);
        }
        let item = receipt
            .paths
            .iter_mut()
            .find(|item| item.path == path)
            .ok_or(FileServiceError::RecoveryRequired)?;
        if !item.queued {
            return Err(FileServiceError::RecoveryRequired);
        }
        if item.acknowledged {
            return Ok(());
        }
        item.acknowledged = true;
        save(&dir, &receipt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::files::search::SearchFixture;

    /// Build a frozen mixed modification, creation and deletion from exact fixture bytes.
    /// Tạo batch đóng băng gồm sửa, tạo và xóa từ bytes fixture chính xác.
    fn changes() -> Vec<WorkspaceChange> {
        vec![
            WorkspaceChange {
                path: "a.rs".into(),
                base_sha256: Some(checksum::calculate(b"old-a\n")),
                content: Some(b"new-a\n".to_vec()),
            },
            WorkspaceChange {
                path: "b.rs".into(),
                base_sha256: None,
                content: Some(b"new-b\n".to_vec()),
            },
            WorkspaceChange {
                path: "c.rs".into(),
                base_sha256: Some(checksum::calculate(b"old-c\n")),
                content: None,
            },
        ]
    }

    /// Seed disposable source through FileService's fixture writer only.
    /// Seed source disposable chỉ bằng fixture writer của FileService.
    fn fixture() -> SearchFixture {
        let f = SearchFixture::new();
        f.write("a.rs", b"old-a\n");
        f.write("c.rs", b"old-c\n");
        f.write("untouched.rs", b"untouched\n");
        f
    }

    /// Check exact bytes and existence of every source path through the production no-follow reader.
    /// Kiểm tra bytes và tồn tại từng path source qua reader no-follow production.
    fn original(root: &Path) {
        assert_eq!(
            source(root, "a.rs").unwrap().as_deref(),
            Some(b"old-a\n".as_slice())
        );
        assert_eq!(source(root, "b.rs").unwrap(), None);
        assert_eq!(
            source(root, "c.rs").unwrap().as_deref(),
            Some(b"old-c\n".as_slice())
        );
        assert_eq!(
            source(root, "untouched.rs").unwrap().as_deref(),
            Some(b"untouched\n".as_slice())
        );
    }

    /// Keep protected identity readable under an exclusive source gate without weakening source guards.
    /// Giữ identity được bảo vệ đọc được khi gate source độc quyền mà không nới guard source.
    #[tokio::test]
    async fn project_metadata_remains_readable_during_publication() {
        let f = fixture();
        f.write(".forgerust/project.json", b"{\"id\":10}");
        let (_dir, _lock) = gate(&f.root, true).unwrap();
        assert!(matches!(
            FileService::workspace_read_guard_at(&f.root, 10),
            Err(FileServiceError::WorkspaceBusy)
        ));
        assert_eq!(
            FileService::project_metadata_at(&f.root).unwrap(),
            b"{\"id\":10}"
        );
    }

    /// Reject symlinked or oversized identity even though metadata does not require the source gate.
    /// Từ chối identity symlink hoặc quá lớn dù metadata không cần gate source.
    #[tokio::test]
    async fn project_metadata_preserves_no_follow_and_read_limits() {
        let f = fixture();
        f.write(".forgerust/project.json", &vec![b'x'; 64 * 1024 + 1]);
        assert!(matches!(
            FileService::project_metadata_at(&f.root),
            Err(FileServiceError::ReadLimitExceeded)
        ));
        let linked = fixture();
        linked.write(".forgerust/other.json", b"{\"id\":10}");
        linked.symlink(
            ".forgerust/project.json",
            &linked.root.join(".forgerust/other.json"),
        );
        assert!(FileService::project_metadata_at(&linked.root).is_err());
    }

    /// Exercise mixed multi-file success and verify persisted receipt matches actual published bytes.
    /// Kiểm thử batch nhiều file thành công và receipt lưu trùng bytes đã publish thật.
    #[tokio::test]
    async fn mixed_commit_has_durable_receipt() {
        let f = fixture();
        let receipt = FileService::commit_workspace_at(
            &f.root,
            10,
            &Uuid::new_v4().to_string(),
            7,
            changes(),
            None,
        )
        .unwrap();
        assert_eq!(receipt.state, TransactionState::Committed);
        assert_eq!(receipt.generation, 7);
        for entry in &receipt.paths {
            assert_eq!(
                sha(&source(&f.root, &entry.path).unwrap()),
                entry.new_sha256
            );
        }
        let (dir, _guard) = gate(&f.root, true).unwrap();
        let pending = FileService::recover_at(&f.root, &dir, 10).unwrap();
        assert_eq!(pending, vec![receipt]);
        assert_eq!(
            source(&f.root, "untouched.rs").unwrap().unwrap(),
            b"untouched\n"
        );
    }

    /// Inject faults before, within and after the batch and verify complete rollback, not success.
    /// Inject lỗi trước, giữa và cuối batch, kiểm tra rollback đầy đủ thay vì success.
    #[tokio::test]
    async fn publish_fault_rolls_back_every_boundary() {
        for after in 0..=3 {
            let f = fixture();
            assert!(
                FileService::commit_workspace_at(
                    &f.root,
                    10,
                    &Uuid::new_v4().to_string(),
                    1,
                    changes(),
                    Some(after)
                )
                .is_err()
            );
            original(&f.root);
            let (dir, _guard) = gate(&f.root, true).unwrap();
            assert!(
                FileService::recover_at(&f.root, &dir, 10)
                    .unwrap()
                    .is_empty()
            );
        }
    }

    /// Child-only crash seam exits while the real production journal still says Publishing.
    /// Seam crash riêng cho child thoát khi journal production thật vẫn ghi Publishing.
    #[test]
    fn workspace_crash_child() {
        let Ok(root) = std::env::var("FORGERUST_EDIT_CRASH_ROOT") else {
            return;
        };
        let point = std::env::var("FORGERUST_EDIT_CRASH_POINT")
            .unwrap()
            .parse()
            .unwrap();
        FileService::commit_workspace_at(
            Path::new(&root),
            10,
            &Uuid::new_v4().to_string(),
            9,
            changes(),
            Some(point),
        )
        .unwrap();
        panic!("child did not reach crash seam");
    }

    /// Abrupt subprocess exit leaves journals for restart; recovery rolls back only uncommitted work.
    /// Subprocess thoát đột ngột để journal cho restart; recovery chỉ rollback work chưa committed.
    #[tokio::test]
    async fn restart_recovers_crash_after_each_publish_and_terminal_marker() {
        for point in [1000, 1001, 1002, 3000] {
            let f = fixture();
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "modules::files::workspace_transaction::tests::workspace_crash_child",
                    "--nocapture",
                ])
                .env("FORGERUST_EDIT_CRASH_ROOT", &f.root)
                .env("FORGERUST_EDIT_CRASH_POINT", point.to_string())
                .output()
                .unwrap();
            assert_eq!(child.status.code(), Some(86));
            if point != 3000 {
                assert!(matches!(
                    FileService::workspace_read_guard_at(&f.root, 10),
                    Err(FileServiceError::RecoveryRequired)
                ));
            }
            let (dir, _guard) = gate(&f.root, true).unwrap();
            let pending = FileService::recover_at(&f.root, &dir, 10).unwrap();
            if point == 3000 {
                assert_eq!(pending.len(), 1);
                assert_eq!(source(&f.root, "a.rs").unwrap().unwrap(), b"new-a\n");
            } else {
                assert!(pending.is_empty());
                original(&f.root);
            }
        }
    }

    /// Preserve an external revision during restart recovery and keep the project fail-closed.
    /// Giữ revision bên ngoài khi recovery restart và duy trì project fail-closed.
    #[tokio::test]
    async fn recovery_never_overwrites_unknown_external_bytes() {
        let f = fixture();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "modules::files::workspace_transaction::tests::workspace_crash_child",
            ])
            .env("FORGERUST_EDIT_CRASH_ROOT", &f.root)
            .env("FORGERUST_EDIT_CRASH_POINT", "1000")
            .output()
            .unwrap();
        assert_eq!(child.status.code(), Some(86));
        // This FileService-owned fixture seam models a non-cooperating external writer.
        // Seam fixture thuộc FileService này mô phỏng writer bên ngoài không hợp tác.
        f.write("a.rs", b"external revision\n");
        let (dir, _guard) = gate(&f.root, true).unwrap();
        assert!(matches!(
            FileService::recover_at(&f.root, &dir, 10),
            Err(FileServiceError::RecoveryRequired)
        ));
        assert_eq!(
            source(&f.root, "a.rs").unwrap().unwrap(),
            b"external revision\n"
        );
        assert_eq!(source(&f.root, "b.rs").unwrap(), None);
    }

    /// An external create with identical content still has a different inode and must not be removed.
    /// File do bên ngoài tạo cùng nội dung vẫn có inode khác và không được xóa đi.
    #[tokio::test]
    async fn created_collision_preserves_external_same_bytes() {
        let f = fixture();
        let change = WorkspaceChange {
            path: "b.rs".into(),
            base_sha256: None,
            content: Some(b"external-same".to_vec()),
        };
        assert!(matches!(
            FileService::commit_workspace_at(
                &f.root,
                10,
                &Uuid::new_v4().to_string(),
                1,
                vec![change],
                Some(4000)
            ),
            Err(FileServiceError::RecoveryRequired)
        ));
        assert_eq!(source(&f.root, "b.rs").unwrap().unwrap(), b"external-same");
    }

    /// Retention prunes terminal acknowledged journals while keeping unpublished obligations and private orphans safe.
    /// Retention dọn journal terminal đã ack, giữ nghĩa vụ chưa publication và xử lý orphan private an toàn.
    #[tokio::test]
    async fn retention_preserves_pending_receipts_and_removes_only_safe_journals() {
        let f = fixture();
        let (parent, _lock) = gate(&f.root, true).unwrap();
        let mut pending_id = String::new();
        for n in 0..66 {
            let id = Uuid::new_v4().to_string();
            let child = parent.child(&id, true).unwrap();
            let pending = n == 0;
            if pending {
                pending_id = id.clone();
            }
            let receipt = CommitReceipt {
                transaction_id: id,
                project_id: 10,
                workspace_id: Uuid::new_v4().to_string(),
                generation: n,
                state: TransactionState::Committed,
                paths: vec![CommittedPath {
                    path: "a.rs".into(),
                    event: "modify".into(),
                    old_sha256: Some(checksum::calculate(b"old-a\n")),
                    new_sha256: Some(checksum::calculate(b"new-a\n")),
                    queued: true,
                    acknowledged: !pending,
                }],
            };
            save(&child, &receipt).unwrap();
        }
        let orphan = Uuid::new_v4().to_string();
        parent.child(&orphan, true).unwrap();
        let pending = FileService::recover_at(&f.root, &parent, 10).unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].transaction_id, pending_id);
        assert!(parent.child(&pending_id, false).is_ok());
        assert!(parent.child(&orphan, false).is_err());
        assert!(journals(&parent).unwrap().len() <= 64);
        let again = FileService::recover_at(&f.root, &parent, 10).unwrap();
        assert_eq!(again, pending);
        original(&f.root);
    }

    /// Cooperative readers block publishers and interrupted generations block new readers.
    /// Reader hợp tác chặn publisher; generation gián đoạn chặn reader mới.
    #[tokio::test]
    async fn cooperative_disk_gate_is_cross_handle() {
        let f = fixture();
        let reader = FileService::workspace_read_guard_at(&f.root, 10).unwrap();
        assert!(matches!(
            FileService::commit_workspace_at(
                &f.root,
                10,
                &Uuid::new_v4().to_string(),
                1,
                changes(),
                None
            ),
            Err(FileServiceError::WorkspaceBusy)
        ));
        original(&f.root);
        drop(reader);
        FileService::commit_workspace_at(
            &f.root,
            10,
            &Uuid::new_v4().to_string(),
            1,
            changes(),
            None,
        )
        .unwrap();
    }

    /// Reject source aliases and sensitive paths before touching disk and keep all original files.
    /// Chặn alias source và path nhạy cảm trước khi đổi disk, giữ mọi file gốc.
    #[tokio::test]
    async fn publish_guards_reject_conflict_secrets_and_symlinks() {
        let f = fixture();
        f.symlink("alias", &f.root);
        for path in [
            "alias/a.rs",
            ".env",
            ".forgerust/project.json",
            "../a.rs",
            "./a.rs",
        ] {
            let change = WorkspaceChange {
                path: path.into(),
                base_sha256: None,
                content: Some(b"bad".to_vec()),
            };
            assert!(
                FileService::commit_workspace_at(
                    &f.root,
                    10,
                    &Uuid::new_v4().to_string(),
                    1,
                    vec![change],
                    None
                )
                .is_err(),
                "{path}"
            );
        }
        let mut batch = changes();
        batch[0].base_sha256 = Some(checksum::calculate(b"wrong"));
        assert!(
            FileService::commit_workspace_at(
                &f.root,
                10,
                &Uuid::new_v4().to_string(),
                1,
                batch,
                None
            )
            .is_err()
        );
        original(&f.root);
    }
}
