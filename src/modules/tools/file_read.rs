//! Bounded project file excerpts from immutable overlay or FileService snapshots, without index/cache access.
//! Excerpt file project bounded từ snapshot overlay hoặc FileService, không truy cập index/cache.

use std::io::{self, Read};

use super::edit_overlay::{EditWorkspace, StagedEntry, validate_stage_path};
use crate::modules::files::{error::FileServiceError, path_policy, service::FileService};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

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
    let numbered = request.include_line_numbers;
    let response = match snapshot.entries.get(&path) {
        Some(StagedEntry::Deleted { .. }) => Err(FileReadError("file_not_found")),
        Some(StagedEntry::Modified { content, .. } | StagedEntry::Created { content, .. }) => {
            excerpt(
                &path,
                &mut content.as_ref(),
                "staged",
                start,
                end,
                limit,
                numbered,
            )
        }
        None => {
            let response_path = path.clone();
            files
                .inspect_source_snapshot(project_id, &path, MAX_FILE_BYTES, move |reader| {
                    excerpt(&response_path, reader, "disk", start, end, limit, numbered)
                })
                .await?
        }
    }?;
    crate::modules::mcp::native_operation::read_snapshot(
        response.source == "staged",
        response.start_line,
        response.end_line,
        response.sha256.clone(),
    );
    Ok(response)
}

/// Collect the requested range and stream the checksum and line count in fixed-size chunks.
/// Chỉ giữ khoảng dòng yêu cầu, tính checksum và đếm dòng theo chunk kích thước cố định.
fn excerpt(
    path: &str,
    reader: &mut dyn Read,
    source: &'static str,
    start: u32,
    end: u32,
    limit: usize,
    numbered: bool,
) -> Result<FileReadResponse, FileReadError> {
    let mut hash = Sha256::new();
    let mut scanned = 0;
    let mut buffer = [0; 8192];
    let mut carry = 0;
    let mut total = 0;
    let mut in_line = false;
    let mut content = String::new();
    let mut returned_end = 0;
    let mut returned_offset = 0;
    let mut next_line = None;
    let mut next_byte_offset = None;
    loop {
        let count = match reader.read(&mut buffer[carry..]) {
            Ok(count) => count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(FileServiceError::from(error).into()),
        };
        if count == 0 {
            if carry != 0 {
                return Err(FileReadError("unsupported_source"));
            }
            break;
        }
        scanned += count;
        if scanned > MAX_FILE_BYTES {
            return Err(FileReadError("file_too_large"));
        }
        let filled = carry + count;
        hash.update(&buffer[carry..filled]);
        let valid = match std::str::from_utf8(&buffer[..filled]) {
            Ok(_) => filled,
            Err(error) if error.error_len().is_none() => error.valid_up_to(),
            Err(_) => return Err(FileReadError("unsupported_source")),
        };
        let text = std::str::from_utf8(&buffer[..valid]).expect("validated UTF-8 prefix");
        if text.contains('\0') {
            return Err(FileReadError("unsupported_source"));
        }
        let chunk_start = scanned - filled;
        let mut part_offset = chunk_start;
        for part in text.split_inclusive('\n') {
            let line = total + 1;
            if (start..=end).contains(&line) && next_line.is_none() {
                let mut take = (limit - content.len()).min(part.len());
                while !part.is_char_boundary(take) {
                    take -= 1;
                }
                content.push_str(&part[..take]);
                if take > 0 {
                    returned_end = line;
                    returned_offset = part_offset + take;
                }
                if take < part.len() {
                    next_line = Some(line);
                    next_byte_offset = Some(part_offset + take);
                }
            }
            in_line = !part.ends_with('\n');
            part_offset += part.len();
            if !in_line {
                total += 1;
            }
        }
        buffer.copy_within(valid..filled, 0);
        carry = filled - valid;
    }
    total += u32::from(in_line);
    if total > 0 && start > total {
        return Err(FileReadError("invalid_range"));
    }
    if next_line.is_none() && returned_end > 0 && returned_end < total {
        next_line = Some(returned_end + 1);
        next_byte_offset = Some(returned_offset);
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
        start_line: if content.is_empty() { 0 } else { start },
        end_line: returned_end,
        bytes_returned: content.len(),
        content,
        sha256: format!("sha256:{:x}", hash.finalize()),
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
    use crate::modules::files::checksum;
    /// Freeze one-based inclusive ranges, final-newline counting and whole-file pagination semantics.
    /// Khóa range one-based inclusive, đếm newline cuối và semantics phân trang toàn file.
    #[test]
    fn native_r8_canonical_file_range() {
        for bytes in [
            b"first\nORIGINAL\n".as_slice(),
            b"first\nORIGINAL".as_slice(),
            b"first\r\nORIGINAL\r\n".as_slice(),
        ] {
            let r = excerpt("sample.md", &mut &bytes[..], "disk", 2, 2, 65536, false).unwrap();
            assert_eq!((r.start_line, r.end_line, r.total_lines), (2, 2, 2));
            assert!(!r.truncated);
            assert!(r.next_line.is_none());
            assert_eq!(r.sha256, checksum::calculate(bytes));
        }
        let r = excerpt(
            "sample.md",
            &mut b"first\nORIGINAL\nthird\n".as_slice(),
            "disk",
            2,
            2,
            65536,
            false,
        )
        .unwrap();
        assert_eq!((r.start_line, r.end_line), (2, 2));
        assert!(
            r.truncated,
            "truncated describes remaining file pages, even with a complete requested range"
        );
        assert_eq!(r.next_line, Some(3));
        let empty = excerpt("sample.md", &mut b"".as_slice(), "disk", 1, 1, 65536, false).unwrap();
        assert_eq!(
            (empty.start_line, empty.end_line, empty.total_lines),
            (0, 0, 0)
        );
    }

    /// Cover LF/CRLF, empty, Unicode, exact limits and partial-line continuation.
    /// Kiểm tra LF/CRLF, rỗng, Unicode, giới hạn chính xác và continuation giữa dòng.
    #[test]
    fn file_read_excerpt_matrix() {
        let r = excerpt(
            "a.md",
            &mut "a\r\n界😀\nlast".as_bytes(),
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
        let r = excerpt("a", &mut "界😀".as_bytes(), "staged", 1, 80, 4, false).unwrap();
        assert_eq!(r.content, "界");
        assert_eq!(r.next_byte_offset, Some(3));
        assert_eq!(r.sha256, checksum::calculate("界😀".as_bytes()));
        assert_eq!(
            excerpt("a", &mut b"".as_slice(), "disk", 1, 80, 10, false)
                .unwrap()
                .total_lines,
            0
        );
        assert_eq!(
            excerpt("a", &mut b"x\n".as_slice(), "disk", 1, 80, 10, false)
                .unwrap()
                .total_lines,
            1
        );
        assert!(excerpt("a", &mut [255].as_slice(), "disk", 1, 80, 10, false).is_err());
    }

    /// Exercise bounded streaming across Unicode/LF/CRLF boundaries and absolute continuations.
    /// Kiểm tra streaming bounded qua Unicode/LF/CRLF và offset tiếp tục tuyệt đối.
    #[test]
    fn file_read_streaming_matrix() {
        for padding in 8188..=8193 {
            for unicode in ["é", "界", "😀"] {
                let input = format!("{}{}\r\nsecond\nlast", "a".repeat(padding), unicode);
                for (start, end, expected) in [
                    (1, 1, &input[..padding + unicode.len() + 2]),
                    (2, 2, "second\n"),
                    (3, 3, "last"),
                ] {
                    let result = excerpt(
                        "x",
                        &mut input.as_bytes(),
                        "disk",
                        start,
                        end,
                        MAX_BYTES,
                        true,
                    )
                    .unwrap();
                    assert_eq!(result.content, expected);
                    assert_eq!(result.bytes_returned, expected.len());
                    assert_eq!(result.sha256, checksum::calculate(input.as_bytes()));
                    assert_eq!(result.total_lines, 3);
                    assert_eq!(result.next_line, (end < 3).then_some(end + 1));
                    let offset = if end == 1 {
                        padding + unicode.len() + 2
                    } else {
                        padding + unicode.len() + 9
                    };
                    assert_eq!(result.next_byte_offset, (end < 3).then_some(offset));
                }
            }
        }
        let long = format!("prefix\n{}😀\r\ntail", "a".repeat(32761));
        let cut = excerpt("x", &mut long.as_bytes(), "disk", 2, 2, 32762, false).unwrap();
        assert_eq!(cut.content, "a".repeat(32761));
        assert_eq!(cut.next_line, Some(2));
        assert_eq!(cut.next_byte_offset, Some(7 + 32761));
        assert_eq!(cut.total_lines, 3);
        assert_eq!(cut.sha256, checksum::calculate(long.as_bytes()));
        let tiny = excerpt("x", &mut "head\n😀tail".as_bytes(), "disk", 2, 2, 1, false).unwrap();
        assert!(tiny.content.is_empty());
        assert_eq!((tiny.start_line, tiny.end_line), (0, 0));
        assert_eq!(tiny.next_line, Some(2));
        assert_eq!(tiny.next_byte_offset, Some(5));
        let empty = excerpt("x", &mut b"".as_slice(), "disk", 1, 80, 1, true).unwrap();
        assert_eq!(
            (empty.start_line, empty.end_line, empty.total_lines),
            (0, 0, 0)
        );
        assert!(!empty.truncated);
        assert_eq!(empty.next_byte_offset, None);
        assert_eq!(
            excerpt("x", &mut b"a\n".as_slice(), "disk", 2, 3, 5, false)
                .unwrap_err()
                .0,
            "invalid_range"
        );
        for suffix in [vec![0xff], vec![0xf0, 0x9f], vec![0]] {
            let mut bytes = b"valid\n".repeat(5000);
            bytes.extend(suffix);
            assert_eq!(
                excerpt("x", &mut bytes.as_slice(), "disk", 1, 1, 1, false)
                    .unwrap_err()
                    .0,
                "unsupported_source"
            );
        }
        let too_large = vec![b'a'; MAX_FILE_BYTES + 1];
        assert_eq!(
            excerpt("x", &mut too_large.as_slice(), "disk", 1, 1, 1, false)
                .unwrap_err()
                .0,
            "file_too_large"
        );
    }

    /// Keep UTF-8 and continuation offsets correct across disk-sized chunk boundaries.
    /// Giữ đúng UTF-8 và offset tiếp tục khi vượt qua ranh giới chunk đọc đĩa.
    #[test]
    fn file_read_chunk_boundaries() {
        let input = format!("{}界\r\nrequested\ntail", "a".repeat(8191));
        let read = |start, end, limit| {
            excerpt("a", &mut input.as_bytes(), "disk", start, end, limit, false).unwrap()
        };
        let page = read(2, 2, MAX_BYTES);
        assert_eq!(page.content, "requested\n");
        assert_eq!(page.total_lines, 3);
        assert_eq!(page.next_line, Some(3));
        assert_eq!(page.sha256, checksum::calculate(input.as_bytes()));
        let partial = read(1, 1, 8192);
        assert_eq!(partial.bytes_returned, 8191);
        assert_eq!(partial.next_byte_offset, Some(8191));
        assert_eq!(partial.next_line, Some(1));
        let mut invalid = b"first\nsecond\n".to_vec();
        invalid.extend([0xf0, 0x9f]);
        assert_eq!(
            excerpt("a", &mut invalid.as_slice(), "disk", 1, 1, MAX_BYTES, false)
                .unwrap_err()
                .0,
            "unsupported_source"
        );
    }
}
