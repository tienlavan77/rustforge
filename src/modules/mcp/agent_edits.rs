//! Host-only review and single-use approval for ACP session-owned staged changes.
//! Review và approval một lần chỉ dành cho host cho thay đổi staged thuộc session ACP.

use crate::modules::{
    files::service::FileService,
    tools::edit_overlay::{EditWorkspace, StagedEntry},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::MySqlPool;
use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::Mutex;
use uuid::Uuid;

/// Private context shared by one MCP owner and its trusted host, never by another session.
/// Context riêng dùng chung bởi owner MCP và host tin cậy, không dùng qua session khác.
pub(super) struct EditContext {
    pub(super) gate: Mutex<()>,
    workspace: Arc<EditWorkspace>,
    workspace_id: String,
    project_id: u64,
    session_id: Uuid,
    files: FileService,
    pool: MySqlPool,
    expires: Instant,
    revoked: AtomicBool,
    approval: std::sync::Mutex<Option<Uuid>>,
    discarded: AtomicBool,
    observations:
        std::sync::Mutex<Vec<(String, std::sync::Weak<std::sync::Mutex<EntryObservation>>)>>,
}

/// Trusted host handle; never serialized into ACP/MCP declarations or tool arguments.
/// Handle host tin cậy; không serialize vào declaration ACP/MCP hoặc tool arguments.
#[derive(Clone)]
pub struct HostEditControl {
    pub(super) context: Arc<EditContext>,
}

/// Explicit observation outcomes never equate lost authority with confirmed deletion.
/// Kết quả observation tường minh không đồng nhất mất quyền với xác nhận xóa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryObservation {
    Absent,
    StillPresent,
    PermissionDenied,
    SessionGone,
    StorageError,
}

/// Host receipt holds no context, workspace, lease, source bytes or mutation capability.
/// Receipt host không giữ context, workspace, lease, source hoặc quyền mutation.
pub struct EntryReceipt {
    state: Arc<std::sync::Mutex<EntryObservation>>,
}
impl EntryReceipt {
    /// Inspect owner-published terminal evidence only after awaiting session close.
    /// Xem riêng evidence terminal do owner công bố sau khi await session close.
    pub fn after_close(&self) -> EntryObservation {
        self.state
            .lock()
            .map(|s| *s)
            .unwrap_or(EntryObservation::StorageError)
    }
}

/// Exact host-visible diff and immutable approval identity; staged bytes are never logged.
/// Diff chính xác cho host và identity approval bất biến; không log bytes staged.
pub struct EditReview {
    session: Uuid,
    workspace: String,
    project: u64,
    generation: u64,
    fingerprint: String,
    diff: Value,
}

/// Opaque, non-cloneable host approval; agent input cannot construct this capability.
/// Approval host opaque không clone; input agent không thể dựng capability này.
pub struct HostApproval {
    review: EditReview,
    nonce: Uuid,
    expires: Instant,
}

impl EditReview {
    /// Expose the reviewed diff to a trusted UI without exposing approval authority.
    /// Cấp diff đã review cho UI tin cậy mà không cấp quyền approval.
    pub fn diff(&self) -> &Value {
        &self.diff
    }
}

impl EditContext {
    /// Bind existing Session workspace and use a bounded lifetime with discard-on-close.
    /// Bind workspace Session hiện có và lifetime bounded với discard khi đóng.
    pub(super) fn new(
        workspace: Arc<EditWorkspace>,
        workspace_id: String,
        pool: MySqlPool,
        project_id: u64,
        lifetime: Duration,
    ) -> Arc<Self> {
        Arc::new(Self {
            gate: Mutex::new(()),
            workspace,
            workspace_id,
            project_id,
            session_id: Uuid::new_v4(),
            files: FileService::new(pool.clone()),
            pool,
            expires: Instant::now() + lifetime,
            revoked: AtomicBool::new(false),
            approval: std::sync::Mutex::new(None),
            discarded: AtomicBool::new(false),
            observations: std::sync::Mutex::new(Vec::new()),
        })
    }

    /// Return immutable host project binding without exposing workspace or mutation capability.
    /// Trả binding project host bất biến không lộ workspace hoặc quyền mutation.
    #[cfg(test)]
    pub(super) fn project(&self) -> u64 {
        self.project_id
    }

    /// Reject expired/revoked contexts before host or agent mutations.
    /// Từ chối context hết hạn/thu hồi trước mutation host hoặc agent.
    pub(super) fn check(&self) -> io::Result<()> {
        if self.revoked.load(Ordering::Acquire) || Instant::now() >= self.expires {
            return Err(io::Error::other("workspace_unavailable"));
        }
        Ok(())
    }

    /// Revoke approvals and discard only uncommitted staging; never perform implicit commit.
    /// Thu hồi approval và bỏ staging chưa commit; không commit ngầm.
    pub(super) fn revoke(&self) {
        self.revoked.store(true, Ordering::Release);
        if let Ok(mut approval) = self.approval.lock() {
            *approval = None;
        }
        if self
            .workspace
            .discard(self.project_id, &self.workspace_id)
            .is_ok()
        {
            self.discarded.store(true, Ordering::Release);
        }
    }

    /// Wait for an already admitted operation before revoking its session resources.
    /// Chờ operation đã được nhận trước khi thu hồi tài nguyên session.
    pub(super) async fn shutdown(&self) -> io::Result<()> {
        self.revoked.store(true, Ordering::Release);
        let _guard = self.gate.lock().await;
        self.revoke();
        let removed = self.discarded.load(Ordering::Acquire);
        let mut observations = self
            .observations
            .lock()
            .map_err(|_| io::Error::other("observation_unconfirmed"))?;
        for (path, weak) in observations.drain(..) {
            if let Some(receipt) = weak.upgrade() {
                let status = match self.workspace.entry_observation(
                    self.project_id,
                    &self.workspace_id,
                    &path,
                ) {
                    Ok(None) if removed => EntryObservation::Absent,
                    Ok(None) => EntryObservation::SessionGone,
                    Ok(Some(true)) => EntryObservation::StillPresent,
                    Ok(Some(false)) => EntryObservation::SessionGone,
                    Err(()) => EntryObservation::StorageError,
                };
                *receipt
                    .lock()
                    .map_err(|_| io::Error::other("observation_unconfirmed"))? = status;
            }
        }
        // A missing workspace may be committed by an explicit host; never call that a discard.
        // Workspace thiếu có thể do host commit tường minh; không gọi đó là discard.
        if self
            .workspace
            .entry_observation(self.project_id, &self.workspace_id, "")
            .map_err(|_| io::Error::other("workspace_cleanup_unconfirmed"))?
            .is_some()
        {
            return Err(io::Error::other("workspace_cleanup_unconfirmed"));
        }
        Ok(())
    }

    /// Capture all staged base/content checksums and the exact workspace generation.
    /// Chụp toàn bộ checksum base/content staged và generation workspace chính xác.
    async fn review(&self) -> io::Result<EditReview> {
        self.check()?;
        let status = self
            .workspace
            .status(self.project_id, &self.workspace_id)
            .map_err(redacted)?;
        let snapshot = self
            .workspace
            .checked_snapshot(self.project_id, Some(&self.workspace_id))
            .map_err(redacted)?;
        let mut entries = snapshot
            .entries
            .into_iter()
            .map(|(path, entry)| {
                let identity = match entry {
                    StagedEntry::Created { staged_sha256, .. } => json!(["created", staged_sha256]),
                    StagedEntry::Modified {
                        base_sha256,
                        staged_sha256,
                        ..
                    } => json!(["modified", base_sha256, staged_sha256]),
                    StagedEntry::Deleted { base_sha256 } => json!(["deleted", base_sha256]),
                };
                (path, identity)
            })
            .collect::<Vec<_>>();
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        let bytes = serde_json::to_vec(&(status.version, entries))
            .map_err(|_| io::Error::other("review_unavailable"))?;
        let fingerprint = format!("{:x}", Sha256::digest(bytes));
        let diff = self
            .workspace
            .diff(&self.files, self.project_id, &self.workspace_id, None)
            .await
            .map_err(redacted)?;
        if diff["truncated"] == true {
            return Err(io::Error::other("limit_exceeded: review diff truncated"));
        }
        Ok(EditReview {
            session: self.session_id,
            workspace: self.workspace_id.clone(),
            project: self.project_id,
            generation: status.version,
            fingerprint,
            diff,
        })
    }

    /// Require owner, generation and full content/base fingerprint equality.
    /// Yêu cầu khớp owner, generation và fingerprint đầy đủ của content/base.
    fn matches(&self, a: &EditReview, b: &EditReview) -> bool {
        a.session == self.session_id
            && a.session == b.session
            && a.project == b.project
            && a.workspace == b.workspace
            && a.generation == b.generation
            && a.fingerprint == b.fingerprint
    }
}

impl HostEditControl {
    /// Register a bounded read-only receipt for an existing staged entry of this exact host binding.
    /// Đăng ký receipt chỉ đọc bounded cho entry staged tồn tại của binding host chính xác này.
    /// Before close, the returned boolean proves presence; the receipt remains SessionGone until shutdown.
    /// Trước close, boolean chứng minh tồn tại; receipt vẫn SessionGone tới khi shutdown hoàn tất.
    pub async fn observe_entry(
        &self,
        project: u64,
        path: &str,
    ) -> Result<(bool, EntryReceipt), EntryObservation> {
        let c = &self.context;
        let _guard = c.gate.lock().await;
        if c.project_id != project || c.check().is_err() {
            return Err(EntryObservation::PermissionDenied);
        }
        let path = crate::modules::files::path_policy::normalize_relative_path(path)
            .map_err(|_| EntryObservation::PermissionDenied)?;
        if path.is_empty()
            || path.len() > 4096
            || crate::modules::files::path_policy::is_denied_path(&path)
        {
            return Err(EntryObservation::PermissionDenied);
        }
        let present = c
            .workspace
            .entry_observation(project, &c.workspace_id, &path)
            .map_err(|_| EntryObservation::StorageError)?
            .ok_or(EntryObservation::SessionGone)?;
        let state = Arc::new(std::sync::Mutex::new(EntryObservation::SessionGone));
        let mut observations = c
            .observations
            .lock()
            .map_err(|_| EntryObservation::StorageError)?;
        observations.retain(|(_, weak)| weak.strong_count() > 0);
        if observations.len() >= 256 {
            return Err(EntryObservation::StorageError);
        }
        observations.push((path, Arc::downgrade(&state)));
        Ok((present, EntryReceipt { state }))
    }
    /// Capture storage-only inspection without retaining this owner or granting commit rights.
    /// Chụp inspection chỉ storage, không giữ owner này hoặc cấp quyền commit.
    #[cfg(test)]
    pub(crate) fn discard_probe(
        &self,
        path: &str,
    ) -> crate::modules::tools::edit_overlay::DiscardProbe {
        self.context.workspace.discard_probe(
            self.context.project_id,
            self.context.workspace_id.clone(),
            path.into(),
        )
    }
    /// Read the exact current diff for explicit host review; this does not approve commit.
    /// Đọc diff hiện tại chính xác cho host review rõ ràng; chưa duyệt commit.
    pub async fn review(&self) -> io::Result<EditReview> {
        let _guard = self.context.gate.lock().await;
        self.context.review().await
    }

    /// Approve an already displayed snapshot in trusted host code, never from MCP input.
    /// Duyệt snapshot đã hiển thị trong code host tin cậy, không từ input MCP.
    /// The embedding host must authorize the operator before calling this method.
    /// Host tích hợp phải xác thực quyền operator trước khi gọi method này.
    pub async fn approve(
        &self,
        reviewed: EditReview,
        lifetime: Duration,
    ) -> io::Result<HostApproval> {
        let c = &self.context;
        let _guard = c.gate.lock().await;
        if lifetime.is_zero() || lifetime > Duration::from_secs(120) {
            return Err(io::Error::other("approval_expiry_invalid"));
        }
        let current = c.review().await?;
        if !c.matches(&reviewed, &current) {
            return Err(io::Error::other("approval_snapshot_mismatch"));
        }
        let nonce = Uuid::new_v4();
        *c.approval
            .lock()
            .map_err(|_| io::Error::other("approval_unavailable"))? = Some(nonce);
        Ok(HostApproval {
            review: reviewed,
            nonce,
            expires: Instant::now() + lifetime,
        })
    }

    /// Consume one matching unexpired approval and commit through FileService's durable journal.
    /// Tiêu thụ approval khớp còn hạn một lần và commit qua journal bền vững FileService.
    pub async fn commit(&self, approval: HostApproval) -> io::Result<Value> {
        let c = &self.context;
        let _guard = c.gate.lock().await;
        c.check()?;
        if approval.review.session != c.session_id {
            return Err(io::Error::other("approval_session_mismatch"));
        }
        let issued = c
            .approval
            .lock()
            .map_err(|_| io::Error::other("approval_unavailable"))?
            .take();
        if issued != Some(approval.nonce) || Instant::now() >= approval.expires {
            return Err(io::Error::other("approval_expired_or_consumed"));
        }
        let current = c.review().await?;
        if !c.matches(&approval.review, &current) {
            return Err(io::Error::other("approval_snapshot_mismatch"));
        }
        let committed = c
            .workspace
            .commit_expected(&c.files, c.project_id, &c.workspace_id, current.generation)
            .await
            .map_err(redacted)?;
        let pending = if let Some(receipt) = &committed.receipt {
            crate::modules::tools::edit_commit::dispatch(&c.pool, &c.files, None, receipt)
                .await
                .is_err()
        } else {
            false
        };
        c.revoke();
        tracing::info!(
            profile = "staged_edit",
            status = "committed",
            "acp_host_edit"
        );
        Ok(
            json!({"status":committed.status,"receipt":committed.receipt,"post_processing_pending":pending}),
        )
    }

    /// Discard pending overlay and all approval authority without changing source files.
    /// Bỏ overlay pending và toàn bộ quyền approval mà không đổi file source.
    pub async fn discard(&self) -> io::Result<()> {
        let c = &self.context;
        let _guard = c.gate.lock().await;
        c.check()?;
        c.workspace
            .discard(c.project_id, &c.workspace_id)
            .map_err(redacted)?;
        c.discarded.store(true, Ordering::Release);
        c.revoke();
        tracing::info!(
            profile = "staged_edit",
            status = "discarded",
            "acp_host_edit"
        );
        Ok(())
    }
}

/// Map workspace failures to stable categories without raw paths, source or credentials.
/// Ánh xạ lỗi workspace thành nhóm ổn định không lộ path, source hoặc credential.
fn redacted(error: crate::modules::tools::edit_overlay::EditWorkspaceError) -> io::Error {
    use crate::modules::tools::edit_overlay::EditWorkspaceError as E;
    let kind = match error {
        E::Conflict => "conflict",
        E::QuotaExceeded => "limit_exceeded",
        E::ProjectMismatch => "session_scope_denied",
        E::InvalidPath(_) => "validation_error",
        E::NotFound | E::Inactive => "workspace_unavailable",
        E::FileService(crate::modules::files::error::FileServiceError::ChecksumMismatch {
            ..
        }) => "conflict",
        _ => "workspace_commit_unavailable",
    };
    io::Error::other(kind)
}
