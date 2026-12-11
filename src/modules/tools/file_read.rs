//! Bounded project file excerpts from immutable overlay or FileService snapshots, without index/cache access.
//! Excerpt file project bounded từ snapshot overlay hoặc FileService, không truy cập index/cache.

use super::edit_overlay::{EditWorkspace, StagedEntry, validate_stage_path};
use crate::modules::files::{checksum, error::FileServiceError, path_policy, service::FileService};
use serde::{Deserialize, Serialize};

pub const MAX_LINES: u32 = 500;
pub const MAX_BYTES: usize = 65_536;
pub const MAX_FILE_BYTES: usize = 2 * 1024 * 1024;

/// Caller-controlled excerpt fields only; trusted scope is supplied separately.
/// Chỉ có field excerpt do caller điều khiển; scope tin cậy truyền riêng.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileReadRequest {
    pub path: String,
    pub start_line: Option<u32>,
    pub end_line: Option<u32>,
    pub max_bytes: Option<usize>,
    #[serde(default = "line_numbers_default")]
    pub include_line_numbers: bool,
}

/// Default to line-numbered presentation without changing the raw content field.
/// Mặc định có dòng đánh số riêng, không đổi field content nguyên bản.
fn line_numbers_default() -> bool {
    true
}

/// Snapshot evidence never claims index, symbol or graph publication state.
/// Bằng chứng snapshot không claim trạng thái index, symbol hay graph publication.
#[derive(Debug, Serialize)]
pub struct FileReadResponse {
    pub path: String,
    pub start_line: u32,
    pub end_line: u32,
    pub content: String,
    pub sha256: String,
    pub source: &'static str,
    pub truncated: bool,
    pub total_lines: u32,
    pub bytes_returned: usize,
    pub next_line: Option<u32>,
    pub next_byte_offset: Option<usize>,
    pub numbered_content: Option<String>,
}

/// Stable safe domain failures; filesystem internals never become transport messages.
/// Lỗi domain ổn định an toàn; nội bộ filesystem không thành message transport.
#[derive(Debug)]
pub struct FileReadError(pub &'static str);

impl std::fmt::Display for FileReadError {
    /// Render only a fixed safe code, never an absolute path or source bytes.
    /// Chỉ hiển thị mã an toàn cố định, không có path tuyệt đối hoặc source bytes.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for FileReadError {}
impl From<FileServiceError> for FileReadError {
    /// Preserve boundary failure categories without exposing filesystem details.
    /// Giữ phân loại lỗi boundary, không lộ chi tiết filesystem.
    fn from(error: FileServiceError) -> Self {
        Self(match error {
            FileServiceError::ProjectNotFound => "project_not_found",
            FileServiceError::ProjectRootMissing => "project_root_missing",
            FileServiceError::FileNotFound => "file_not_found",
            FileServiceError::ProtectedPath(_) | FileServiceError::PermissionDenied => {
                "protected_path"
            }
            FileServiceError::RecoveryRequired => "recovery_required",
            FileServiceError::WorkspaceBusy => "workspace_busy",
            FileServiceError::ReadLimitExceeded => "file_too_large",
            FileServiceError::InvalidRelativePath(_)
            | FileServiceError::AbsolutePathNotAllowed
            | FileServiceError::PathTraversalNotAllowed
            | FileServiceError::SymlinkOutsideProjectRoot => "invalid_path",
            _ => "read_unavailable",
        })
    }
}

/// Validate range/path before capturing a project-bound overlay and guarded disk revision.
/// Kiểm tra range/path trước khi chụp overlay đúng project và revision disk có guard.
pub async fn read(
    files: &FileService,
    workspace: &EditWorkspace,
    project_id: u64,
    workspace_id: Option<&str>,
    request: FileReadRequest,
) -> Result<FileReadResponse, FileReadError> {
    let start = request.start_line.unwrap_or(1);
    let end = request.end_line.unwrap_or_else(|| start.saturating_add(79));
    let limit = request.max_bytes.unwrap_or(MAX_BYTES);
    if start == 0 || end < start || end - start >= MAX_LINES || limit == 0 || limit > MAX_BYTES {
        return Err(FileReadError("invalid_range"));
    }
    if request.path.len() > 1024 || request.path.chars().any(char::is_control) {
        return Err(FileReadError("invalid_path"));
    }
    if path_policy::is_denied_path(&request.path) {
        return Err(FileReadError("protected_path"));
    }
    let path = validate_stage_path(&request.path).map_err(|_| FileReadError("invalid_path"))?;
    if path != request.path {
        return Err(FileReadError("invalid_path"));
    }
    if path_policy::is_denied_path(&path) {
        return Err(FileReadError("protected_path"));
    }
    let _guard = files.workspace_read_guard(project_id).await?;
    let scope = files.resolve_search_scope(project_id, Some(&path)).await?;
    if scope.normalized_prefix.as_deref() != Some(path.as_str()) {
        return Err(FileReadError("invalid_path"));
    }
    let snapshot = workspace
        .checked_snapshot(project_id, workspace_id)
        .map_err(|_| FileReadError("workspace_context_mismatch"))?;
    let (bytes, source) = match snapshot.entries.get(&path) {
        Some(StagedEntry::Deleted { .. }) => return Err(FileReadError("file_not_found")),
        Some(StagedEntry::Modified { content, .. } | StagedEntry::Created { content, .. }) => {
            if content.len() > MAX_FILE_BYTES {
                return Err(FileReadError("file_too_large"));
            }
            (content.to_vec(), "staged")
        }
        None => (
            files
                .read_source_snapshot(project_id, &path, MAX_FILE_BYTES)
                .await?,
            "disk",
        ),
    };
    excerpt(
        &path,
        &bytes,
        source,
        start,
        end,
        limit,
        request.include_line_numbers,
    )
}

/// Extract UTF-8-safe bytes from one immutable bounded snapshot and expose explicit continuation.
/// Trích byte UTF-8 an toàn từ snapshot bất biến bounded và trả continuation tường minh.
fn excerpt(
    path: &str,
    bytes: &[u8],
    source: &'static str,
    start: u32,
    end: u32,
    limit: usize,
    numbered: bool,
) -> Result<FileReadResponse, FileReadError> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(FileReadError("file_too_large"));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| FileReadError("unsupported_source"))?;
    if text.contains('\0') {
        return Err(FileReadError("unsupported_source"));
    }
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let total = lines.len() as u32;
    if total > 0 && start > total {
        return Err(FileReadError("invalid_range"));
    }
    let mut content = String::new();
    let mut returned_end = 0;
    let mut next_line = None;
    let mut next_byte_offset = None;
    for (offset, line) in lines
        .iter()
        .enumerate()
        .skip(start.saturating_sub(1) as usize)
        .take((end - start + 1) as usize)
    {
        let remaining = limit - content.len();
        let mut take = remaining.min(line.len());
        while !line.is_char_boundary(take) {
            take -= 1;
        }
        content.push_str(&line[..take]);
        if take > 0 {
            returned_end = offset as u32 + 1;
        }
        if take < line.len() {
            next_line = Some(offset as u32 + 1);
            next_byte_offset = Some(take);
            break;
        }
    }
    if next_line.is_none() && returned_end > 0 && returned_end < total {
        next_line = Some(returned_end + 1);
    }
    let numbered_content = numbered.then(|| {
        content
            .split_inclusive('\n')
            .enumerate()
            .map(|(i, l)| format!("{}: {}", start as usize + i, l))
            .collect()
    });
    Ok(FileReadResponse {
        path: path.into(),
        start_line: if total == 0 { 0 } else { start },
        end_line: returned_end,
        bytes_returned: content.len(),
        content,
        sha256: checksum::calculate(bytes),
        source,
        truncated: next_line.is_some(),
        total_lines: total,
        next_line,
        next_byte_offset,
        numbered_content,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Cover LF/CRLF, empty, Unicode, exact limits and partial-line continuation.
    /// Kiểm tra LF/CRLF, rỗng, Unicode, giới hạn chính xác và continuation giữa dòng.
    #[test]
    fn file_read_excerpt_matrix() {
        let r = excerpt(
            "a.md",
            "a\r\n界😀\nlast".as_bytes(),
            "disk",
            2,
            2,
            65_536,
            true,
        )
        .unwrap();
        assert_eq!(r.content, "界😀\n");
        assert_eq!(r.total_lines, 3);
        assert_eq!(r.next_line, Some(3));
        assert_eq!(r.numbered_content.as_deref(), Some("2: 界😀\n"));
        let r = excerpt("a", "界😀".as_bytes(), "staged", 1, 80, 4, false).unwrap();
        assert_eq!(r.content, "界");
        assert_eq!(r.next_byte_offset, Some(3));
        assert_eq!(r.sha256, checksum::calculate("界😀".as_bytes()));
        assert_eq!(
            excerpt("a", b"", "disk", 1, 80, 10, false)
                .unwrap()
                .total_lines,
            0
        );
        assert_eq!(
            excerpt("a", b"x\n", "disk", 1, 80, 10, false)
                .unwrap()
                .total_lines,
            1
        );
        assert!(excerpt("a", &[255], "disk", 1, 80, 10, false).is_err());
    }
}
