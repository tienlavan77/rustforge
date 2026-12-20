//! Session-owned edit overlays with bounded staging and durable generation-checked commits.
//! Overlay edit thuộc session với staging bounded và commit bền vững kiểm tra generation.

use std::{
    collections::HashMap,
    sync::{Arc, RwLock},
};

pub use crate::modules::files::workspace_transaction::CommitReceipt;
use crate::modules::files::workspace_transaction::WorkspaceChange;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};
use uuid::Uuid;

use crate::modules::files::{error::FileServiceError, path_policy, service::FileService};

/// One staged file entry inside an edit workspace.
/// Một file staged trong edit workspace.
#[derive(Debug, Clone)]
pub enum StagedEntry {
    /// A file replacing an existing disk snapshot.
    /// File thay thế snapshot đang có trên đĩa.
    Modified {
        content: Arc<[u8]>,
        base_sha256: String,
        staged_sha256: String,
    },
    /// A new file that exists only in the edit workspace.
    /// File mới chỉ tồn tại trong edit workspace.
    Created {
        content: Arc<[u8]>,
        staged_sha256: String,
    },
    /// A disk file hidden by the edit workspace.
    /// File trên đĩa bị edit workspace ẩn đi.
    Deleted { base_sha256: String },
}

/// Immutable overlay snapshot captured for one grep execution.
/// Snapshot overlay bất biến được chụp cho một lần grep.
#[derive(Debug, Clone, Default)]
pub struct OverlaySnapshot {
    pub workspace_id: Option<String>,
    pub entries: HashMap<String, StagedEntry>,
}

/// Read-only boundary between tools and a future edit cache.
/// Boundary chỉ đọc giữa tool và edit cache trong tương lai.
pub trait EditOverlaySource: Send + Sync {
    /// Capture staged files for one project and workspace.
    /// Chụp các file staged của một project và workspace.
    fn snapshot(&self, project_id: u64, workspace_id: Option<&str>) -> OverlaySnapshot;
}

/// Lifecycle state for one in-memory edit workspace.
/// Trạng thái vòng đời của một edit workspace trong bộ nhớ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceState {
    Active,
    Committing,
    Committed,
    Aborted,
    Failed,
    RecoveryRequired,
}

/// Bounded workspace metadata exposed without staged bytes.
/// Metadata workspace bounded được expose mà không làm lộ bytes staged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorkspaceStatus {
    pub project_id: u64,
    pub workspace_id: String,
    pub state: WorkspaceState,
    pub version: u64,
    pub modified: usize,
    pub created: usize,
    pub deleted: usize,
    pub bytes: usize,
    pub paths: Vec<String>,
    pub truncated: bool,
}

/// Terminal metadata and the exact durable transaction, absent for a terminal empty no-op.
/// Metadata terminal và transaction bền vững chính xác, không có khi no-op rỗng kết thúc.
#[derive(Debug, Serialize)]
pub struct WorkspaceCommit {
    pub status: WorkspaceStatus,
    pub receipt: Option<CommitReceipt>,
}

#[derive(Debug, Clone)]
struct Workspace {
    project_id: u64,
    state: WorkspaceState,
    version: u64,
    entries: HashMap<String, StagedEntry>,
    bytes: usize,
    touched: Instant,
}

/// Session-owned workspace store; every asynchronous mutation uses generation compare-and-swap.
/// Kho workspace thuộc session; mọi mutation bất đồng bộ dùng compare-and-swap generation.
#[derive(Debug, Clone)]
pub struct EditWorkspace {
    workspaces: Arc<RwLock<HashMap<String, Workspace>>>,
    max_files: usize,
    max_bytes: usize,
    max_file_bytes: usize,
    ttl: Duration,
}

impl Default for EditWorkspace {
    /// Use bounded production workspace limits.
    /// Dùng giới hạn workspace production bounded.
    fn default() -> Self {
        Self::new()
    }
}

/// Read-only test probe retains storage, never an owner, lease, or mutation capability.
/// Probe test chỉ đọc giữ storage, không owner, lease hoặc quyền mutation.
#[cfg(test)]
pub(crate) type DiscardProbe = Arc<dyn Fn() -> Result<bool, &'static str> + Send + Sync>;

impl EditWorkspace {
    /// Return the exact generation and fingerprint required for a guarded host commit.
    /// Trả generation và fingerprint chính xác bắt buộc cho host commit có guard.
    pub async fn review_fingerprint(
        &self,
        files: &FileService,
        project_id: u64,
        id: &str,
    ) -> Result<serde_json::Value, EditWorkspaceError> {
        let status = self.status(project_id, id)?;
        let diff = self.diff(files, project_id, id, None).await?;
        if diff["truncated"] == true {
            return Err(EditWorkspaceError::QuotaExceeded);
        }
        let bytes = serde_json::to_vec(&(status.version, &diff))
            .map_err(|_| EditWorkspaceError::Conflict)?;
        Ok(serde_json::json!({
            "workspace_id": id,
            "generation": status.version,
            "fingerprint": format!("sha256:{:x}", Sha256::digest(bytes)),
            "diff": diff
        }))
    }
    /// Inspect the exact entry directly even after revoke; errors never mean discarded.
    /// Xem trực tiếp entry chính xác kể cả sau revoke; lỗi không có nghĩa đã discard.
    #[cfg(test)]
    pub(crate) fn discard_probe(&self, project: u64, id: String, path: String) -> DiscardProbe {
        let storage = self.workspaces.clone();
        Arc::new(move || {
            let guard = storage.read().map_err(|_| "probe_poisoned")?;
            match guard.get(&id) {
                Some(w) if w.project_id == project => Ok(w.entries.contains_key(&path)),
                Some(_) => Err("probe_project_mismatch"),
                None => Ok(false),
            }
        })
    }
    /// Create a session-owned store with bounded bytes, paths and idle lifetime.
    /// Tạo kho thuộc session với giới hạn bytes, paths và thời gian idle.
    pub fn new() -> Self {
        Self {
            workspaces: Arc::new(RwLock::new(HashMap::new())),
            max_files: 256,
            max_bytes: 32 * 1024 * 1024,
            max_file_bytes: 8 * 1024 * 1024,
            ttl: Duration::from_secs(1800),
        }
    }

    /// Create an opaque identity after removing expired active RAM staging only.
    /// Tạo identity opaque sau khi dọn riêng staging RAM Active hết hạn.
    pub fn begin(&self, project_id: u64) -> String {
        let mut guard = self
            .workspaces
            .write()
            .expect("edit workspace lock poisoned");
        guard.retain(|_, w| w.state != WorkspaceState::Active || w.touched.elapsed() < self.ttl);
        let id = Uuid::new_v4().to_string();
        guard.insert(
            id.clone(),
            Workspace {
                project_id,
                state: WorkspaceState::Active,
                version: 0,
                entries: HashMap::new(),
                bytes: 0,
                touched: Instant::now(),
            },
        );
        id
    }

    /// Authorize the owner and active lifetime before returning one immutable generation.
    /// Xác thực owner và lifetime Active trước khi trả một generation bất biến.
    fn candidate(&self, project_id: u64, id: &str) -> Result<Workspace, EditWorkspaceError> {
        let guard = self
            .workspaces
            .read()
            .expect("edit workspace lock poisoned");
        let w = guard.get(id).ok_or(EditWorkspaceError::NotFound)?;
        self.authorize(w, project_id)?;
        Ok(w.clone())
    }

    /// Reject project mismatch, inactive state and expiry before any I/O or candidate publication.
    /// Chặn sai project, state không Active và hết hạn trước I/O hoặc publish candidate.
    fn authorize(&self, w: &Workspace, project_id: u64) -> Result<(), EditWorkspaceError> {
        if w.project_id != project_id {
            return Err(EditWorkspaceError::ProjectMismatch);
        }
        if w.state != WorkspaceState::Active || w.touched.elapsed() >= self.ttl {
            return Err(EditWorkspaceError::Inactive);
        }
        Ok(())
    }

    /// Fail closed on an invalid trusted binding rather than silently reading committed disk.
    /// Fail closed khi binding tin cậy không hợp lệ thay vì âm thầm đọc disk committed.
    pub fn checked_snapshot(
        &self,
        project_id: u64,
        id: Option<&str>,
    ) -> Result<OverlaySnapshot, EditWorkspaceError> {
        let Some(id) = id else {
            return Ok(OverlaySnapshot::default());
        };
        let w = self.candidate(project_id, id)?;
        Ok(OverlaySnapshot {
            workspace_id: Some(id.into()),
            entries: w.entries,
        })
    }

    /// Keep the legacy inspection API while callers requiring authorization use checked_snapshot.
    /// Giữ API inspection cũ; caller cần xác thực dùng checked_snapshot.
    pub fn snapshot_for(&self, project_id: u64, id: Option<&str>) -> OverlaySnapshot {
        self.checked_snapshot(project_id, id).unwrap_or_default()
    }

    /// Publish under native cancellation serialization and the workspace generation boundary.
    /// Publish dưới serialization cancel native và boundary generation workspace.
    fn publish(
        &self,
        project_id: u64,
        id: &str,
        candidate: Workspace,
    ) -> Result<WorkspaceStatus, EditWorkspaceError> {
        crate::modules::mcp::native_operation::publication(|| {
            self.publish_checked(project_id, id, candidate)
        })
        .map_err(|_| EditWorkspaceError::Inactive)?
    }

    /// Keep publication atomic under the existing workspace lock; callers already hold native gate.
    /// Giữ publication nguyên tử dưới lock workspace hiện có; caller đã giữ native gate.
    fn publish_checked(
        &self,
        project_id: u64,
        id: &str,
        mut candidate: Workspace,
    ) -> Result<WorkspaceStatus, EditWorkspaceError> {
        candidate.bytes = candidate.entries.values().map(entry_bytes).sum();
        if candidate.entries.len() > self.max_files
            || candidate.bytes > self.max_bytes
            || candidate
                .entries
                .values()
                .any(|e| entry_bytes(e) > self.max_file_bytes)
        {
            return Err(EditWorkspaceError::QuotaExceeded);
        }
        let mut guard = self
            .workspaces
            .write()
            .expect("edit workspace lock poisoned");
        let live = guard.get_mut(id).ok_or(EditWorkspaceError::NotFound)?;
        self.authorize(live, project_id)?;
        if live.version != candidate.version {
            return Err(EditWorkspaceError::Conflict);
        }
        candidate.version = candidate
            .version
            .checked_add(1)
            .ok_or(EditWorkspaceError::Conflict)?;
        candidate.touched = Instant::now();
        *live = candidate;
        Ok(status_of(id, live))
    }

    /// Read a bounded base only when this candidate does not already contain the path.
    /// Chỉ đọc base bounded khi candidate chưa chứa path này.
    async fn current(
        &self,
        files: &FileService,
        project_id: u64,
        w: &Workspace,
        path: &str,
    ) -> Result<(Option<Vec<u8>>, Option<String>), EditWorkspaceError> {
        match w.entries.get(path) {
            Some(StagedEntry::Modified {
                content,
                base_sha256,
                ..
            }) => Ok((Some(content.to_vec()), Some(base_sha256.clone()))),
            Some(StagedEntry::Created { content, .. }) => Ok((Some(content.to_vec()), None)),
            Some(StagedEntry::Deleted { base_sha256 }) => Ok((None, Some(base_sha256.clone()))),
            None => match files.read_workspace_base(project_id, path).await {
                Ok(Some(bytes)) => {
                    let checksum = digest(&bytes);
                    Ok((Some(bytes), Some(checksum)))
                }
                Ok(None) => Ok((None, None)),
                Err(e) => Err(EditWorkspaceError::FileService(e)),
            },
        }
    }

    /// Build an entry preserving the original base, including delete/recreate and create/delete.
    /// Dựng entry giữ base gốc, kể cả delete/recreate và create/delete.
    fn replace(w: &mut Workspace, path: String, base: Option<String>, content: Option<Vec<u8>>) {
        let entry = match (base, content) {
            (Some(base_sha256), Some(bytes)) => Some(StagedEntry::Modified {
                staged_sha256: digest(&bytes),
                content: Arc::from(bytes),
                base_sha256,
            }),
            (None, Some(bytes)) => Some(StagedEntry::Created {
                staged_sha256: digest(&bytes),
                content: Arc::from(bytes),
            }),
            (Some(base_sha256), None) => Some(StagedEntry::Deleted { base_sha256 }),
            (None, None) => None,
        };
        if let Some(e) = entry {
            w.entries.insert(path, e);
        } else {
            w.entries.remove(&path);
        }
    }

    /// Stage complete bytes with expected checksum against the current overlay revision.
    /// Stage bytes đầy đủ, so expected checksum với revision overlay hiện tại.
    pub async fn write_file(
        &self,
        files: &FileService,
        project_id: u64,
        id: &str,
        path: &str,
        content: Vec<u8>,
        expected_sha256: Option<&str>,
    ) -> Result<WorkspaceStatus, EditWorkspaceError> {
        let mut candidate = self.candidate(project_id, id)?;
        let path = validate_stage_path(path)?;
        if content.len() > self.max_file_bytes {
            return Err(EditWorkspaceError::QuotaExceeded);
        }
        let (current, base) = self.current(files, project_id, &candidate, &path).await?;
        if expected_sha256.is_some_and(|s| current.as_deref().map(digest).as_deref() != Some(s)) {
            return Err(EditWorkspaceError::Conflict);
        }
        Self::replace(&mut candidate, path, base, Some(content));
        #[cfg(test)]
        crate::modules::mcp::native_operation::publication_barrier().await;
        self.publish(project_id, id, candidate)
    }

    /// Stage a tombstone or cancel a new file without losing its original base evidence.
    /// Stage tombstone hoặc hủy file mới mà không mất evidence base gốc.
    pub async fn delete_file(
        &self,
        files: &FileService,
        project_id: u64,
        id: &str,
        path: &str,
    ) -> Result<WorkspaceStatus, EditWorkspaceError> {
        let mut candidate = self.candidate(project_id, id)?;
        let path = validate_stage_path(path)?;
        let (current, base) = self.current(files, project_id, &candidate, &path).await?;
        if current.is_none() {
            return Err(EditWorkspaceError::FileService(
                FileServiceError::FileNotFound,
            ));
        }
        Self::replace(&mut candidate, path, base, None);
        self.publish(project_id, id, candidate)
    }

    /// Replace exact UTF-8 text in one candidate and reject ambiguous matches or expansion overflow.
    /// Thay text UTF-8 chính xác trong candidate, chặn match mơ hồ hoặc mở rộng quá quota.
    pub async fn edit_file(
        &self,
        files: &FileService,
        project_id: u64,
        id: &str,
        path: &str,
        old_string: &str,
        new_string: &str,
        replace_all: bool,
        expected_sha256: Option<&str>,
    ) -> Result<WorkspaceStatus, EditWorkspaceError> {
        let mut candidate = self.candidate(project_id, id)?;
        let path = validate_stage_path(path)?;
        if old_string.is_empty()
            || old_string.len() > self.max_file_bytes
            || new_string.len() > self.max_file_bytes
        {
            return Err(EditWorkspaceError::QuotaExceeded);
        }
        let (current, base) = self.current(files, project_id, &candidate, &path).await?;
        let bytes = current.ok_or(EditWorkspaceError::FileService(
            FileServiceError::FileNotFound,
        ))?;
        if expected_sha256.is_some_and(|s| s != digest(&bytes)) {
            return Err(EditWorkspaceError::Conflict);
        }
        let text = std::str::from_utf8(&bytes).map_err(|_| EditWorkspaceError::Conflict)?;
        let count = text.matches(old_string).count();
        if count == 0 || (!replace_all && count != 1) {
            return Err(EditWorkspaceError::Conflict);
        }
        let count = if replace_all { count } else { 1 };
        if text
            .len()
            .saturating_sub(count * old_string.len())
            .saturating_add(count.saturating_mul(new_string.len()))
            > self.max_file_bytes
        {
            return Err(EditWorkspaceError::QuotaExceeded);
        }
        let replaced = text.replacen(old_string, new_string, count);
        Self::replace(&mut candidate, path, base, Some(replaced.into_bytes()));
        self.publish(project_id, id, candidate)
    }

    /// Freeze one generation before I/O; successful disk commits return their durable receipt.
    /// Đóng băng một generation trước I/O; disk commit thành công trả receipt bền vững.
    pub async fn commit(
        &self,
        files: &FileService,
        project_id: u64,
        id: &str,
    ) -> Result<WorkspaceCommit, EditWorkspaceError> {
        self.commit_generation(files, project_id, id, None).await
    }

    /// Commit only the exact reviewed generation checked under the transition lock.
    /// Chỉ commit generation đã duyệt được kiểm tra dưới lock chuyển trạng thái.
    pub async fn commit_expected(
        &self,
        files: &FileService,
        project_id: u64,
        id: &str,
        generation: u64,
    ) -> Result<WorkspaceCommit, EditWorkspaceError> {
        self.commit_generation(files, project_id, id, Some(generation))
            .await
    }

    /// Freeze the approved generation atomically before durable filesystem I/O.
    /// Đóng băng generation đã duyệt nguyên tử trước I/O filesystem bền vững.
    async fn commit_generation(
        &self,
        files: &FileService,
        project_id: u64,
        id: &str,
        expected: Option<u64>,
    ) -> Result<WorkspaceCommit, EditWorkspaceError> {
        let (candidate, status) = {
            let mut guard = self
                .workspaces
                .write()
                .expect("edit workspace lock poisoned");
            let w = guard.get_mut(id).ok_or(EditWorkspaceError::NotFound)?;
            self.authorize(w, project_id)?;
            if expected.is_some_and(|version| version != w.version) {
                return Err(EditWorkspaceError::Conflict);
            }
            w.state = WorkspaceState::Committing;
            (w.clone(), status_of(id, w))
        };
        if candidate.entries.is_empty() {
            self.workspaces
                .write()
                .expect("edit workspace lock poisoned")
                .remove(id);
            return Ok(WorkspaceCommit {
                status: WorkspaceStatus {
                    state: WorkspaceState::Committed,
                    ..status
                },
                receipt: None,
            });
        }
        let changes = candidate
            .entries
            .into_iter()
            .map(|(path, e)| match e {
                StagedEntry::Modified {
                    content,
                    base_sha256,
                    ..
                } => WorkspaceChange {
                    path,
                    base_sha256: Some(base_sha256),
                    content: Some(content.to_vec()),
                },
                StagedEntry::Created { content, .. } => WorkspaceChange {
                    path,
                    base_sha256: None,
                    content: Some(content.to_vec()),
                },
                StagedEntry::Deleted { base_sha256 } => WorkspaceChange {
                    path,
                    base_sha256: Some(base_sha256),
                    content: None,
                },
            })
            .collect();
        let result = files
            .commit_workspace(project_id, id, candidate.version, changes)
            .await;
        let mut guard = self
            .workspaces
            .write()
            .expect("edit workspace lock poisoned");
        match result {
            Ok(receipt) => {
                guard.remove(id);
                Ok(WorkspaceCommit {
                    status: WorkspaceStatus {
                        state: WorkspaceState::Committed,
                        ..status
                    },
                    receipt: Some(receipt),
                })
            }
            Err(e) => {
                if let Some(w) = guard.get_mut(id) {
                    w.state = match &e {
                        FileServiceError::ChecksumMismatch { .. }
                        | FileServiceError::WorkspaceBusy => WorkspaceState::Active,
                        _ => WorkspaceState::RecoveryRequired,
                    };
                }
                Err(EditWorkspaceError::FileService(e))
            }
        }
    }

    /// Validate a bounded unified patch on a private candidate, publishing only one generation.
    /// Kiểm tra unified patch bounded trên candidate private, chỉ publish một generation.
    pub async fn apply_patch(
        &self,
        files: &FileService,
        project_id: u64,
        id: &str,
        patch: &str,
    ) -> Result<WorkspaceStatus, EditWorkspaceError> {
        let mut candidate = self.candidate(project_id, id)?;
        let patches = super::edit_patch::parse(patch)?;
        for patch in patches {
            let (current, base) = self
                .current(files, project_id, &candidate, &patch.path)
                .await?;
            let replacement = patch.apply(current.as_deref())?;
            if replacement
                .as_ref()
                .is_some_and(|b| b.len() > self.max_file_bytes)
            {
                return Err(EditWorkspaceError::QuotaExceeded);
            }
            Self::replace(&mut candidate, patch.path, base, replacement);
        }
        self.publish(project_id, id, candidate)
    }

    /// Produce a deterministic unified diff only against checked original base bytes.
    /// Tạo unified diff deterministic chỉ trên bytes base gốc đã kiểm chứng.
    pub async fn diff(
        &self,
        files: &FileService,
        project_id: u64,
        id: &str,
        path: Option<&str>,
    ) -> Result<serde_json::Value, EditWorkspaceError> {
        let candidate = self.candidate(project_id, id)?;
        let filter = path.map(validate_stage_path).transpose()?;
        let mut paths: Vec<_> = candidate
            .entries
            .keys()
            .filter(|p| filter.as_ref().is_none_or(|f| *p == f))
            .cloned()
            .collect();
        paths.sort();
        let mut diff = String::new();
        let mut truncated = false;
        let _read_guard = files
            .workspace_read_guard(project_id)
            .await
            .map_err(EditWorkspaceError::FileService)?;
        for path in &paths {
            let entry = &candidate.entries[path];
            let disk = files
                .read_workspace_base(project_id, path)
                .await
                .map_err(EditWorkspaceError::FileService)?;
            let (expected, new) = match entry {
                StagedEntry::Modified {
                    base_sha256,
                    content,
                    ..
                } => (Some(base_sha256.as_str()), Some(content.as_ref())),
                StagedEntry::Created { content, .. } => (None, Some(content.as_ref())),
                StagedEntry::Deleted { base_sha256 } => (Some(base_sha256.as_str()), None),
            };
            if disk.as_deref().map(digest).as_deref() != expected {
                return Err(EditWorkspaceError::Conflict);
            }
            let text = super::edit_patch::diff(path, disk.as_deref(), new)?;
            let remaining = (256usize * 1024).saturating_sub(diff.len());
            if text.len() > remaining {
                let mut end = remaining;
                while !text.is_char_boundary(end) {
                    end -= 1;
                }
                diff.push_str(&text[..end]);
                truncated = true;
                break;
            }
            diff.push_str(&text);
        }
        Ok(
            serde_json::json!({"workspace_id": id, "generation": candidate.version, "paths": paths, "diff": diff, "truncated": truncated}),
        )
    }

    /// Report scoped lifecycle metadata without exposing staged bytes.
    /// Báo metadata lifecycle đúng scope mà không lộ bytes staged.
    pub fn status(&self, project_id: u64, id: &str) -> Result<WorkspaceStatus, EditWorkspaceError> {
        let guard = self
            .workspaces
            .read()
            .expect("edit workspace lock poisoned");
        let w = guard.get(id).ok_or(EditWorkspaceError::NotFound)?;
        if w.project_id != project_id {
            return Err(EditWorkspaceError::ProjectMismatch);
        }
        if w.state == WorkspaceState::Active && w.touched.elapsed() >= self.ttl {
            return Err(EditWorkspaceError::Inactive);
        }
        Ok(status_of(id, w))
    }

    /// Observe one exact entry without disk access or relaxing workspace project scope.
    /// Quan sát một entry chính xác không đọc disk hoặc nới scope project workspace.
    pub(crate) fn entry_observation(
        &self,
        project: u64,
        id: &str,
        path: &str,
    ) -> Result<Option<bool>, ()> {
        let guard = self.workspaces.read().map_err(|_| ())?;
        match guard.get(id) {
            Some(w) if w.project_id == project => Ok(Some(w.entries.contains_key(path))),
            Some(_) => Err(()),
            None => Ok(None),
        }
    }

    /// Remove only active RAM staging; committing or recovery-required state cannot be discarded.
    /// Chỉ xóa staging RAM Active; không discard state committing hoặc recovery-required.
    pub fn discard(&self, project_id: u64, id: &str) -> Result<(), EditWorkspaceError> {
        let mut guard = self
            .workspaces
            .write()
            .map_err(|_| EditWorkspaceError::Conflict)?;
        let w = guard.get(id).ok_or(EditWorkspaceError::NotFound)?;
        if w.project_id != project_id {
            return Err(EditWorkspaceError::ProjectMismatch);
        }
        if w.state != WorkspaceState::Active {
            return Err(EditWorkspaceError::Inactive);
        }
        guard.remove(id);
        Ok(())
    }
}

impl EditOverlaySource for EditWorkspace {
    /// Return one immutable generation; trusted callers must first validate the binding.
    /// Trả một generation bất biến; caller tin cậy phải kiểm chứng binding trước.
    fn snapshot(&self, project_id: u64, workspace_id: Option<&str>) -> OverlaySnapshot {
        self.snapshot_for(project_id, workspace_id)
    }
}

/// Stable edit failures never expose source content or absolute roots.
/// Lỗi edit ổn định không lộ nội dung source hoặc root tuyệt đối.
#[derive(Debug)]
pub enum EditWorkspaceError {
    NotFound,
    ProjectMismatch,
    Inactive,
    Conflict,
    QuotaExceeded,
    InvalidPath(FileServiceError),
    FileService(FileServiceError),
    RecoveryRequired,
}

impl std::fmt::Display for EditWorkspaceError {
    /// Render stable metadata-only errors.
    /// Hiển thị lỗi ổn định chỉ có metadata.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NotFound => "workspace not found",
            Self::ProjectMismatch => "workspace project mismatch",
            Self::Inactive => "workspace is inactive",
            Self::Conflict => "workspace conflict",
            Self::QuotaExceeded => "workspace quota exceeded",
            Self::InvalidPath(_) => "invalid workspace path",
            Self::FileService(_) => "workspace file service failed",
            Self::RecoveryRequired => "workspace recovery required",
        })
    }
}
impl std::error::Error for EditWorkspaceError {}

/// Normalize paths and reject protected source targets before staging or overlay lookup.
/// Chuẩn hóa path và chặn target source được bảo vệ trước stage hoặc lookup overlay.
pub fn validate_stage_path(path: &str) -> Result<String, EditWorkspaceError> {
    let normalized =
        path_policy::normalize_relative_path(path).map_err(EditWorkspaceError::InvalidPath)?;
    if normalized.is_empty() || normalized.len() > 4096 || path_policy::is_denied_path(&normalized)
    {
        return Err(EditWorkspaceError::InvalidPath(
            FileServiceError::ProtectedPath("edit path".into()),
        ));
    }
    Ok(normalized)
}

/// Hash exact bytes for base and staged evidence.
/// Hash bytes chính xác làm evidence base và staged.
fn digest(content: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(content);
    format!("sha256:{:x}", hasher.finalize())
}

/// Count only retained staged content toward the byte quota.
/// Chỉ tính content staged được giữ lại vào quota bytes.
fn entry_bytes(entry: &StagedEntry) -> usize {
    match entry {
        StagedEntry::Modified { content, .. } | StagedEntry::Created { content, .. } => {
            content.len()
        }
        StagedEntry::Deleted { .. } => 0,
    }
}

/// Sort bounded status paths from a single consistent workspace generation.
/// Sắp paths status bounded từ một generation workspace nhất quán.
fn status_of(id: &str, w: &Workspace) -> WorkspaceStatus {
    let mut paths: Vec<_> = w.entries.keys().cloned().collect();
    paths.sort();
    let truncated = paths.len() > 100;
    paths.truncate(100);
    WorkspaceStatus {
        project_id: w.project_id,
        workspace_id: id.into(),
        state: w.state,
        version: w.version,
        modified: w
            .entries
            .values()
            .filter(|e| matches!(e, StagedEntry::Modified { .. }))
            .count(),
        created: w
            .entries
            .values()
            .filter(|e| matches!(e, StagedEntry::Created { .. }))
            .count(),
        deleted: w
            .entries
            .values()
            .filter(|e| matches!(e, StagedEntry::Deleted { .. }))
            .count(),
        bytes: w.bytes,
        paths,
        truncated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verify a workspace is opaque, project-bound and initially empty.
    /// Kiểm tra workspace opaque, gắn project và ban đầu không có staged entry.
    #[test]
    fn workspace_begin_is_project_scoped() {
        let store = EditWorkspace::new();
        let id = store.begin(10);
        let status = store.status(10, &id).expect("workspace should exist");
        assert_eq!(status.project_id, 10);
        assert_eq!(status.state, WorkspaceState::Active);
        assert!(store.status(11, &id).is_err());
        assert!(store.snapshot_for(11, Some(&id)).entries.is_empty());
    }

    /// Verify discard removes the workspace and makes subsequent snapshots empty.
    /// Kiểm tra discard xóa workspace và snapshot sau đó trở thành rỗng.
    #[test]
    fn workspace_discard_is_idempotent_boundary() {
        let store = EditWorkspace::new();
        let id = store.begin(10);
        store.discard(10, &id).expect("discard should succeed");
        assert!(matches!(
            store.status(10, &id),
            Err(EditWorkspaceError::NotFound)
        ));
        assert!(store.snapshot_for(10, Some(&id)).entries.is_empty());
    }

    /// A candidate captured before another stage cannot overwrite that newer generation.
    /// Candidate chụp trước stage khác không được ghi đè generation mới hơn.
    #[test]
    fn generation_compare_and_swap_rejects_lost_updates() {
        let store = EditWorkspace::new();
        let id = store.begin(10);
        let mut a = store.candidate(10, &id).unwrap();
        let mut b = a.clone();
        EditWorkspace::replace(&mut a, "a.rs".into(), None, Some(b"a".to_vec()));
        EditWorkspace::replace(&mut b, "b.rs".into(), None, Some(b"b".to_vec()));
        store.publish(10, &id, a).unwrap();
        assert!(matches!(
            store.publish(10, &id, b),
            Err(EditWorkspaceError::Conflict)
        ));
        let snapshot = store.checked_snapshot(10, Some(&id)).unwrap();
        assert!(snapshot.entries.contains_key("a.rs"));
        assert!(!snapshot.entries.contains_key("b.rs"));
    }

    /// Reject stale host approval generations before filesystem I/O or state transition.
    /// Từ chối generation approval host cũ trước I/O filesystem hoặc chuyển trạng thái.
    #[tokio::test]
    async fn agent_commit_expected_rejects_stale_generation() {
        let store = EditWorkspace::new();
        let id = store.begin(10);
        let mut candidate = store.candidate(10, &id).unwrap();
        EditWorkspace::replace(&mut candidate, "a.rs".into(), None, Some(b"a".to_vec()));
        store.publish(10, &id, candidate).unwrap();
        let pool = sqlx::mysql::MySqlPoolOptions::new()
            .connect_lazy("mysql://unused@127.0.0.1:1/unused")
            .unwrap();
        let files = FileService::new(pool);
        assert!(matches!(
            store.commit_expected(&files, 10, &id, 0).await,
            Err(EditWorkspaceError::Conflict)
        ));
        assert_eq!(store.status(10, &id).unwrap().state, WorkspaceState::Active);
    }

    /// Enforce file-count, total-byte and per-file quotas without publishing a partial candidate.
    /// Cưỡng chế quota số file, tổng bytes và từng file mà không publish candidate một phần.
    #[test]
    fn agent_overlay_quota_matrix() {
        for (max_files, max_bytes, max_file_bytes) in [(1, 10, 10), (10, 1, 10), (10, 10, 1)] {
            let mut store = EditWorkspace::new();
            store.max_files = max_files;
            store.max_bytes = max_bytes;
            store.max_file_bytes = max_file_bytes;
            let id = store.begin(10);
            let before = store.status(10, &id).unwrap();
            let mut candidate = store.candidate(10, &id).unwrap();
            EditWorkspace::replace(&mut candidate, "a.rs".into(), None, Some(b"aa".to_vec()));
            EditWorkspace::replace(&mut candidate, "b.rs".into(), None, Some(b"bb".to_vec()));
            assert!(matches!(
                store.publish(10, &id, candidate),
                Err(EditWorkspaceError::QuotaExceeded)
            ));
            assert_eq!(store.status(10, &id).unwrap(), before);
        }
    }

    /// Committing wins against discard, staging and TTL cleanup; immutable snapshots stay unchanged.
    /// Committing thắng discard, staging và dọn TTL; snapshot bất biến giữ nguyên.
    #[test]
    fn committing_state_excludes_competing_mutations() {
        let store = EditWorkspace::new();
        let id = store.begin(10);
        let candidate = store.candidate(10, &id).unwrap();
        store
            .workspaces
            .write()
            .unwrap()
            .get_mut(&id)
            .unwrap()
            .state = WorkspaceState::Committing;
        assert!(store.discard(10, &id).is_err());
        assert!(store.publish(10, &id, candidate).is_err());
        assert!(store.checked_snapshot(10, Some(&id)).is_err());
        store.begin(10);
        assert_eq!(
            store.status(10, &id).unwrap().state,
            WorkspaceState::Committing
        );
    }

    /// Expiry prevents stage/commit authorization and reclaims only idle active RAM workspaces.
    /// Hết hạn chặn xác thực stage/commit và chỉ dọn workspace RAM Active idle.
    #[test]
    fn expiry_and_checked_binding_fail_closed() {
        let store = EditWorkspace::new();
        let id = store.begin(10);
        assert!(store.checked_snapshot(11, Some(&id)).is_err());
        assert!(store.checked_snapshot(10, Some("unknown")).is_err());
        store
            .workspaces
            .write()
            .unwrap()
            .get_mut(&id)
            .unwrap()
            .touched = Instant::now() - store.ttl;
        assert!(store.candidate(10, &id).is_err());
        store.begin(10);
        assert!(store.status(10, &id).is_err());
    }

    /// Verify path validation rejects traversal and protected metadata before staging.
    /// Kiểm tra path validation chặn traversal và metadata được bảo vệ trước khi stage.
    #[test]
    fn workspace_path_policy_is_fail_closed() {
        assert!(validate_stage_path("../outside").is_err());
        assert!(validate_stage_path(".env").is_err());
        assert_eq!(validate_stage_path("./src/main.rs").unwrap(), "src/main.rs");
    }
}

/// Empty overlay used until edit sessions are available.
/// Overlay rỗng dùng trước khi edit session được triển khai.
#[derive(Debug, Default)]
pub struct NoopEditOverlay;

impl EditOverlaySource for NoopEditOverlay {
    /// Return no staged entries while preserving the requested workspace identity.
    /// Trả về không có entry staged và giữ identity workspace được yêu cầu.
    fn snapshot(&self, _project_id: u64, workspace_id: Option<&str>) -> OverlaySnapshot {
        OverlaySnapshot {
            workspace_id: workspace_id.map(str::to_owned),
            entries: HashMap::new(),
        }
    }
}
