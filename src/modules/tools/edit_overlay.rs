//! Read-only edit overlay contracts for tools that inspect staged project files.
//! Hợp đồng overlay edit chỉ đọc cho các tool kiểm tra file project đã stage.

use std::{collections::HashMap, sync::Arc};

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
    Deleted,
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
