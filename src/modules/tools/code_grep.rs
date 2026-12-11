//! Bounded project-scoped content grep over disk and edit overlays.
//! Grep nội dung bounded theo project trên đĩa và edit overlay.

use std::{
    collections::{BTreeSet, HashMap},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use grep_matcher::Matcher;
use grep_regex::{RegexMatcher, RegexMatcherBuilder};
use grep_searcher::{BinaryDetection, SearcherBuilder, sinks};
use ignore::overrides::{Override, OverrideBuilder};
use serde::{Deserialize, Serialize};
use tokio::time::timeout;

use crate::modules::files::{
    error::FileServiceError,
    model::SearchScope,
    path_policy,
    search::{SearchFilterPolicy, SearchIgnoreCache},
    service::FileService,
};

use super::edit_overlay::{EditOverlaySource, OverlaySnapshot, StagedEntry};

pub const DEFAULT_LIMIT: usize = 50;
pub const MAX_LIMIT: usize = 500;
pub const DEFAULT_MAX_PER_FILE: usize = 10;
pub const MAX_PER_FILE: usize = 100;
pub const DEFAULT_MAX_COLUMNS: usize = 240;
pub const MIN_MAX_COLUMNS: usize = 40;
pub const MAX_MAX_COLUMNS: usize = 2000;
pub const DEFAULT_MAX_FILESIZE_BYTES: u64 = 2 * 1024 * 1024;
pub const DEFAULT_TIMEOUT_MS: u64 = 5_000;

/// Output mode for content grep.
/// Chế độ output của content grep.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum GrepMode {
    #[default]
    Matches,
    FilesWithMatches,
    FilesWithoutMatch,
    Count,
    CountMatches,
    Files,
}

/// Case matching policy for a grep pattern.
/// Chính sách phân biệt hoa thường của pattern grep.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CaseMode {
    #[default]
    Smart,
    Sensitive,
    Insensitive,
}

/// Source used for a returned match or file summary.
/// Nguồn của match hoặc file summary được trả về.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrepSource {
    Disk,
    EditOverlay,
}

/// Deterministic candidate ordering for bounded grep output.
/// Thứ tự candidate deterministic cho output grep bounded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SortMode {
    #[default]
    Path,
    Modified,
    None,
}

/// Bounded scan telemetry returned only when requested.
/// Telemetry scan bounded chỉ trả khi request yêu cầu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GrepStats {
    pub files_scanned: usize,
    pub files_matched: usize,
    pub bytes_searched: u64,
    pub overlay_files_scanned: usize,
    pub elapsed_ms: u64,
}

/// Bounded request bound to one trusted project context.
/// Request bounded gắn với một project context tin cậy.
#[derive(Debug, Clone)]
pub struct GrepRequest {
    pub project_id: u64,
    pub workspace_id: Option<String>,
    pub mode: GrepMode,
    pub pattern: Option<String>,
    /// Additional OR patterns for Phase 2 bounded matching.
    /// Các pattern OR bổ sung cho matching bounded của Phase 2.
    pub patterns: Vec<String>,
    pub fixed_strings: bool,
    pub case_mode: CaseMode,
    pub word: bool,
    pub line_regexp: bool,
    pub invert_match: bool,
    pub only_matching: bool,
    pub multiline: bool,
    pub multiline_dotall: bool,
    pub crlf: bool,
    pub path: Option<String>,
    pub glob: Vec<String>,
    pub paths: Vec<String>,
    pub iglob: Vec<String>,
    pub file_type: Vec<String>,
    pub type_not: Vec<String>,
    pub include_hidden: bool,
    pub respect_gitignore: bool,
    pub max_depth: Option<usize>,
    pub max_filesize: Option<u64>,
    pub context_lines: usize,
    pub before_context: Option<usize>,
    pub after_context: Option<usize>,
    pub limit: usize,
    pub max_per_file: usize,
    pub max_columns: usize,
    pub include_overlay: bool,
    pub sort: SortMode,
    pub sort_desc: bool,
    pub stats: bool,
}

/// One bounded content match with optional surrounding lines.
/// Một content match bounded cùng các dòng ngữ cảnh tùy chọn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GrepMatch {
    pub path: String,
    pub line: u64,
    pub column: usize,
    pub text: String,
    pub matched_substrings: Vec<String>,
    pub line_truncated: bool,
    pub context_before: Vec<String>,
    pub context_after: Vec<String>,
    pub source: GrepSource,
    pub dirty: bool,
    pub symbol_key: Option<String>,
    /// Fresh indexed checksum for an optional disk symbol handoff.
    /// Checksum index hiện hành cho handoff symbol trên đĩa tùy chọn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

/// One file selected by a files-oriented grep mode.
/// Một file được chọn bởi mode grep hướng file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GrepFileSummary {
    pub path: String,
    pub source: GrepSource,
    pub dirty: bool,
    pub match_count: Option<usize>,
    pub occurrence_count: Option<usize>,
}

/// Deterministic grep response with scan and truncation evidence.
/// Response grep deterministic cùng bằng chứng scan và truncation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GrepResponse {
    pub project_id: u64,
    pub workspace_id: Option<String>,
    pub mode: GrepMode,
    pub pattern: Option<String>,
    pub truncated: bool,
    pub files_scanned: usize,
    pub files_matched: usize,
    pub total_matches: usize,
    pub matches: Vec<GrepMatch>,
    pub files: Vec<GrepFileSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stats: Option<GrepStats>,
}

/// Errors returned by the code-grep security and bounded execution boundary.
/// Lỗi từ boundary bảo mật và thực thi bounded của code-grep.
#[derive(Debug)]
pub enum CodeGrepError {
    InvalidRequest(String),
    InvalidPattern(String),
    InvalidGlob(String),
    InvalidFileType(String),
    InvalidPath(String),
    DeniedPath(String),
    UnsupportedOption(String),
    Timeout,
    FileService(FileServiceError),
    Internal(String),
}

impl std::fmt::Display for CodeGrepError {
    /// Format grep errors without exposing file content or credentials.
    /// Định dạng lỗi grep mà không lộ nội dung file hoặc credential.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidRequest(v) => write!(f, "Invalid grep request: {v}"),
            Self::InvalidPattern(v) => write!(f, "Invalid grep pattern: {v}"),
            Self::InvalidFileType(v) => write!(f, "Invalid grep file type: {v}"),
            Self::InvalidGlob(v) => write!(f, "Invalid grep glob: {v}"),
            Self::InvalidPath(v) => write!(f, "Invalid grep path: {v}"),
            Self::DeniedPath(v) => write!(f, "Denied grep path: {v}"),
            Self::UnsupportedOption(v) => write!(f, "Unsupported grep option: {v}"),
            Self::Timeout => write!(f, "Code grep timed out"),
            Self::FileService(v) => write!(f, "Code grep file boundary failed: {v}"),
            Self::Internal(v) => write!(f, "Code grep failed: {v}"),
        }
    }
}
impl std::error::Error for CodeGrepError {}
impl From<FileServiceError> for CodeGrepError {
    /// Map filesystem boundary errors to safe grep categories.
    /// Ánh xạ lỗi filesystem boundary thành nhóm lỗi grep an toàn.
    fn from(error: FileServiceError) -> Self {
        match error {
            FileServiceError::AbsolutePathNotAllowed
            | FileServiceError::PathTraversalNotAllowed
            | FileServiceError::SymlinkOutsideProjectRoot
            | FileServiceError::InvalidRelativePath(_) => Self::InvalidPath(error.to_string()),
            FileServiceError::ProtectedPath(path) => Self::DeniedPath(path),
            other => Self::FileService(other),
        }
    }
}

/// Run a bounded grep against the FileService-resolved project view.
/// Chạy grep bounded trên view project đã được FileService resolve.
pub async fn grep(
    file_service: &FileService,
    overlay: &dyn EditOverlaySource,
    request: GrepRequest,
) -> Result<GrepResponse, CodeGrepError> {
    validate_request(&request)?;
    let cancel = Arc::new(AtomicBool::new(false));
    let task_cancel = Arc::clone(&cancel);
    let execution = async {
        let read_guard = file_service
            .workspace_read_guard(request.project_id)
            .await?;
        let scope = file_service
            .resolve_search_scope(request.project_id, request.path.as_deref())
            .await?;
        let snapshot = if request.include_overlay {
            overlay.snapshot(request.project_id, request.workspace_id.as_deref())
        } else {
            OverlaySnapshot::default()
        };
        if request.include_overlay
            && request.workspace_id.is_some()
            && snapshot.workspace_id != request.workspace_id
        {
            return Err(CodeGrepError::InvalidRequest(
                "workspace binding is invalid".into(),
            ));
        }
        tokio::task::spawn_blocking(move || {
            let _guard = read_guard;
            grep_in_root(scope, snapshot, request, task_cancel)
        })
        .await
        .map_err(|error| CodeGrepError::Internal(error.to_string()))?
    };
    finish_before_deadline(
        cancel.clone(),
        execution,
        Duration::from_millis(DEFAULT_TIMEOUT_MS),
    )
    .await
}

/// Bound async work and cancel detached blocking work on timeout or caller cancellation.
/// Giới hạn công việc async và hủy blocking task tách rời khi hết giờ hoặc caller hủy.
async fn finish_before_deadline<T>(
    cancel: Arc<AtomicBool>,
    execution: impl std::future::Future<Output = Result<T, CodeGrepError>>,
    duration: Duration,
) -> Result<T, CodeGrepError> {
    let _guard = CancelOnDrop(cancel);
    timeout(duration, execution)
        .await
        .map_err(|_| CodeGrepError::Timeout)?
}

/// Cancel blocking work when the request finishes, times out or is dropped.
/// Hủy công việc blocking khi request kết thúc, hết giờ hoặc bị drop.
struct CancelOnDrop(Arc<AtomicBool>);

impl Drop for CancelOnDrop {
    /// Signal cooperative cancellation without blocking the async runtime.
    /// Báo hủy hợp tác mà không chặn async runtime.
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Validate request bounds before any filesystem traversal or regex compilation.
/// Kiểm tra bounds request trước khi duyệt filesystem hoặc compile regex.
fn validate_request(request: &GrepRequest) -> Result<(), CodeGrepError> {
    if request.project_id == 0 {
        return Err(CodeGrepError::InvalidRequest(
            "project_id must be positive".into(),
        ));
    }
    if request.limit == 0 || request.limit > MAX_LIMIT {
        return Err(CodeGrepError::InvalidRequest(format!(
            "limit must be 1..={MAX_LIMIT}"
        )));
    }
    if request.max_per_file == 0 || request.max_per_file > MAX_PER_FILE {
        return Err(CodeGrepError::InvalidRequest(format!(
            "max_per_file must be 1..={MAX_PER_FILE}"
        )));
    }
    if !(MIN_MAX_COLUMNS..=MAX_MAX_COLUMNS).contains(&request.max_columns) {
        return Err(CodeGrepError::InvalidRequest(format!(
            "max_columns must be {MIN_MAX_COLUMNS}..={MAX_MAX_COLUMNS}"
        )));
    }
    if request.context_lines > 10 {
        return Err(CodeGrepError::InvalidRequest(
            "context_lines must be 0..=10".into(),
        ));
    }
    if request.before_context.is_some_and(|value| value > 10)
        || request.after_context.is_some_and(|value| value > 10)
    {
        return Err(CodeGrepError::InvalidRequest(
            "before_context and after_context must be 0..=10".into(),
        ));
    }
    if request.multiline_dotall && !request.multiline {
        return Err(CodeGrepError::InvalidRequest(
            "multiline_dotall requires multiline".into(),
        ));
    }
    if request.only_matching && request.invert_match {
        return Err(CodeGrepError::InvalidRequest(
            "only_matching and invert_match are incompatible".into(),
        ));
    }
    if request.pattern.is_some() && !request.patterns.is_empty() {
        return Err(CodeGrepError::InvalidRequest(
            "pattern and patterns are mutually exclusive".into(),
        ));
    }
    if request.path.is_some() && !request.paths.is_empty() {
        return Err(CodeGrepError::InvalidRequest(
            "path and paths are mutually exclusive".into(),
        ));
    }
    if request.patterns.len() > 16
        || request
            .patterns
            .iter()
            .any(|p| p.is_empty() || p.len() > 512)
    {
        return Err(CodeGrepError::InvalidRequest(
            "patterns must contain 1..=16 items of 1..=512 bytes".into(),
        ));
    }
    if request.paths.len() > 16
        || request.iglob.len() > 16
        || request.file_type.len() > 16
        || request.type_not.len() > 16
    {
        return Err(CodeGrepError::InvalidRequest(
            "at most 16 paths and iglobs are allowed".into(),
        ));
    }
    if request
        .max_depth
        .is_some_and(|depth| !(1..=32).contains(&depth))
    {
        return Err(CodeGrepError::InvalidRequest(
            "max_depth must be 1..=32".into(),
        ));
    }
    if request
        .max_filesize
        .is_some_and(|size| size == 0 || size > 10 * 1024 * 1024)
    {
        return Err(CodeGrepError::InvalidRequest(
            "max_filesize must be 1..=10485760".into(),
        ));
    }
    if request
        .pattern
        .as_ref()
        .is_some_and(|pattern| pattern.len() > 512)
    {
        return Err(CodeGrepError::InvalidRequest(
            "pattern exceeds 512 bytes".into(),
        ));
    }
    if request
        .glob
        .iter()
        .chain(&request.iglob)
        .any(|glob| glob.is_empty() || glob.len() > 128 || glob.chars().any(char::is_control))
    {
        return Err(CodeGrepError::InvalidGlob(
            "globs must contain 1..=128 bytes without controls".into(),
        ));
    }
    if request.path.as_ref().is_some_and(|path| path.len() > 512)
        || request.paths.iter().any(|path| path.len() > 512)
    {
        return Err(CodeGrepError::InvalidPath("path exceeds 512 bytes".into()));
    }
    if request.glob.len() > 16 {
        return Err(CodeGrepError::InvalidGlob(
            "at most 16 globs are allowed".into(),
        ));
    }
    let has_pattern =
        request.pattern.as_deref().is_some_and(|p| !p.is_empty()) || !request.patterns.is_empty();
    if request.mode == GrepMode::Files && has_pattern {
        return Err(CodeGrepError::InvalidRequest(
            "files mode does not accept pattern".into(),
        ));
    }
    if request.mode != GrepMode::Files && !has_pattern {
        return Err(CodeGrepError::InvalidRequest("pattern is required".into()));
    }
    Ok(())
}

/// Execute a sorted virtual file view without reading disk outside FileService.
/// Thực thi view file ảo đã sort, không đọc đĩa ngoài FileService.
fn grep_in_root(
    scope: SearchScope,
    snapshot: OverlaySnapshot,
    request: GrepRequest,
    cancel: Arc<AtomicBool>,
) -> Result<GrepResponse, CodeGrepError> {
    validate_request(&request)?;
    check_cancel(&cancel)?;
    let matcher = compile_request_pattern(&request)?;
    let mut glob_builder = OverrideBuilder::new(&scope.project_root);
    for pattern in &request.glob {
        glob_builder
            .add(pattern)
            .map_err(|e| CodeGrepError::InvalidGlob(e.to_string()))?;
    }
    glob_builder
        .case_insensitive(true)
        .map_err(|e| CodeGrepError::InvalidGlob(e.to_string()))?;
    for pattern in &request.iglob {
        glob_builder
            .add(pattern)
            .map_err(|e| CodeGrepError::InvalidGlob(e.to_string()))?;
    }
    let globs = glob_builder
        .build()
        .map_err(|e| CodeGrepError::InvalidGlob(e.to_string()))?;
    let mut type_builder = ignore::types::TypesBuilder::new();
    type_builder.add_defaults();
    for name in &request.file_type {
        type_builder.select(name);
    }
    for name in &request.type_not {
        type_builder.negate(name);
    }
    let types = type_builder
        .build()
        .map_err(|e| CodeGrepError::InvalidFileType(e.to_string()))?;
    let policy = SearchFilterPolicy {
        include_hidden: request.include_hidden,
        respect_gitignore: request.respect_gitignore,
        max_depth: request.max_depth,
    };
    let max_filesize = request.max_filesize.unwrap_or(DEFAULT_MAX_FILESIZE_BYTES);
    let mut scopes = Vec::new();
    if request.paths.is_empty() {
        scopes.push(scope.clone());
    } else {
        for path in &request.paths {
            let resolved = FileService::search_scope_at(&scope.project_root, Some(path))?;
            if !scopes.contains(&resolved) {
                scopes.push(resolved);
            }
        }
    }
    let ignore_cache = Arc::new(std::sync::Mutex::new(SearchIgnoreCache::default()));
    let snapshot = if request.include_overlay {
        snapshot
    } else {
        OverlaySnapshot::default()
    };
    // Validate every staged key before it can shadow an eligible disk file.
    // Kiểm tra mọi key staged trước khi nó có thể thay file đĩa hợp lệ.
    let mut entries = HashMap::new();
    for (path, entry) in snapshot.entries {
        check_cancel(&cancel)?;
        let normalized = path_policy::normalize_relative_path(&path)?;
        if normalized != path || normalized.is_empty() {
            return Err(CodeGrepError::InvalidPath(path));
        }
        if !scopes
            .iter()
            .any(|scope| matches_filters(&path, scope, &globs))
        {
            continue;
        }
        FileService::search_resolve(&scope.project_root, &path)?;
        entries.insert(path, entry);
    }
    let mut paths = BTreeSet::new();
    for search_scope in &scopes {
        let (disk, exists) = collect_disk_files(
            search_scope,
            &globs,
            &cancel,
            Arc::clone(&ignore_cache),
            &policy,
        )?;
        let mut created_in_scope = false;
        for (path, entry) in &entries {
            check_cancel(&cancel)?;
            if matches!(entry, StagedEntry::Created { .. })
                && matches_filters(path, search_scope, &globs)
            {
                created_in_scope = true;
                if FileService::search_overlay_allowed(
                    search_scope,
                    path,
                    &globs,
                    &ignore_cache,
                    &policy,
                )? {
                    paths.insert(path.clone());
                }
            }
        }
        if !exists && !created_in_scope {
            return Err(FileServiceError::FileNotFound.into());
        }
        paths.extend(disk);
    }
    paths.retain(|path| !types.matched(path, false).is_ignore());
    let mut response = GrepResponse {
        project_id: request.project_id,
        workspace_id: request.workspace_id.clone(),
        mode: request.mode,
        pattern: request.pattern.clone(),
        truncated: false,
        files_scanned: 0,
        files_matched: 0,
        total_matches: 0,
        matches: Vec::new(),
        files: Vec::new(),
        stats: None,
    };
    let started = Instant::now();
    let mut bytes_searched = 0_u64;
    let mut overlay_files_scanned = 0_usize;
    let mut paths: Vec<String> = paths.into_iter().collect();
    if request.sort == SortMode::Modified {
        let mut keyed = Vec::with_capacity(paths.len());
        for path in paths {
            // Staged files sort after disk by a stable synthetic key, then by path.
            // File staged đứng sau đĩa bằng key tổng hợp ổn định, sau đó theo path.
            if entries
                .get(&path)
                .is_some_and(|entry| !matches!(entry, StagedEntry::Deleted { .. }))
            {
                keyed.push((true, std::time::UNIX_EPOCH, path));
            } else if !matches!(entries.get(&path), Some(StagedEntry::Deleted { .. })) {
                keyed.push((false, FileService::search_modified(&scope, &path)?, path));
            }
        }
        keyed.sort();
        paths = keyed.into_iter().map(|(_, _, path)| path).collect();
    }
    if request.sort_desc {
        paths.reverse();
    }
    let mut limit_reached = false;
    for path in paths {
        check_cancel(&cancel)?;
        let entry = entries.get(&path);
        if matches!(entry, Some(StagedEntry::Deleted { .. })) {
            continue;
        }
        let staged = match entry {
            Some(StagedEntry::Modified { content, .. } | StagedEntry::Created { content, .. }) => {
                Some(content)
            }
            _ => None,
        };
        let source = if staged.is_some() {
            GrepSource::EditOverlay
        } else {
            GrepSource::Disk
        };
        if staged.is_some_and(|content| content.len() as u64 > max_filesize) {
            continue;
        }
        if limit_reached {
            if request.mode == GrepMode::Files {
                if staged.is_none()
                    && !FileService::search_file_eligible(&scope, &path, max_filesize)?
                {
                    continue;
                }
                response.truncated = true;
                break;
            }
        }
        if request.mode == GrepMode::Files {
            if staged.is_none() && !FileService::search_file_eligible(&scope, &path, max_filesize)?
            {
                continue;
            }
            response.files_scanned += 1;
            response.files.push(GrepFileSummary {
                path,
                source,
                dirty: staged.is_some(),
                match_count: None,
                occurrence_count: None,
            });
        } else {
            let disk;
            let content = if let Some(content) = staged {
                content.as_ref()
            } else {
                let Some(bytes) =
                    FileService::read_search_file(&scope, &path, max_filesize as usize)?
                else {
                    continue;
                };
                disk = bytes;
                &disk
            };
            check_cancel(&cancel)?;
            if content.contains(&0) {
                continue;
            }
            bytes_searched = bytes_searched.saturating_add(content.len() as u64);
            overlay_files_scanned += usize::from(staged.is_some());
            response.files_scanned += 1;
            let remaining = request.limit.saturating_sub(response.matches.len());
            let cap = if request.mode == GrepMode::FilesWithMatches {
                1
            } else if matches!(
                request.mode,
                GrepMode::FilesWithoutMatch | GrepMode::Count | GrepMode::CountMatches
            ) {
                usize::MAX
            } else if limit_reached {
                1
            } else {
                remaining.min(request.max_per_file)
            };
            let scanned = scan_file(
                FileView {
                    path: &path,
                    content,
                    source,
                },
                &request,
                matcher.as_ref(),
                cap,
                &cancel,
            )?;
            let found = scanned.matches;
            let matched = scanned.matched_lines > 0;
            let emits_file = if request.mode == GrepMode::FilesWithoutMatch {
                !matched
            } else {
                matched
            };
            if limit_reached && emits_file {
                response.files_scanned = response.files_scanned.saturating_sub(1);
                response.truncated = true;
                break;
            }
            let emit = if request.mode == GrepMode::FilesWithoutMatch {
                !matched
            } else {
                matched
            };
            if limit_reached {
                if emit {
                    response.truncated = true;
                    break;
                }
                continue;
            }
            if matched {
                response.files_matched += 1;
            }
            if request.mode == GrepMode::Matches {
                response.truncated |= scanned.has_more;
                response.total_matches += found.len();
                response.matches.extend(found);
            } else if emit {
                response.total_matches += if request.mode == GrepMode::CountMatches {
                    scanned.occurrence_count
                } else if request.mode == GrepMode::Count {
                    scanned.matched_lines
                } else {
                    0
                };
                response.files.push(GrepFileSummary {
                    path,
                    source,
                    dirty: staged.is_some(),
                    match_count: (request.mode == GrepMode::Count).then_some(scanned.matched_lines),
                    occurrence_count: (request.mode == GrepMode::CountMatches)
                        .then_some(scanned.occurrence_count),
                });
            }
        }
        let count = if request.mode == GrepMode::Matches {
            response.matches.len()
        } else {
            response.files.len()
        };
        if count >= request.limit {
            limit_reached = true;
        }
    }
    if request.stats {
        response.stats = Some(GrepStats {
            files_scanned: response.files_scanned,
            files_matched: response.files_matched,
            bytes_searched,
            overlay_files_scanned,
            elapsed_ms: started.elapsed().as_millis().min(u64::MAX as u128) as u64,
        });
    }
    Ok(response)
}

/// Stop cooperatively at traversal, file and matching checkpoints.
/// Dừng hợp tác tại các điểm kiểm tra duyệt cây, file và match.
fn check_cancel(cancel: &AtomicBool) -> Result<(), CodeGrepError> {
    if cancel.load(Ordering::Relaxed) {
        Err(CodeGrepError::Timeout)
    } else {
        Ok(())
    }
}

/// Borrowed virtual file bytes with provenance for one bounded scan.
/// Byte file ảo được mượn kèm provenance cho một lần scan bounded.
struct FileView<'a> {
    path: &'a str,
    content: &'a [u8],
    source: GrepSource,
}

/// Scan bounded bytes with the ripgrep engine, emitting one result per matching line.
/// Scan byte bounded bằng engine ripgrep, trả một kết quả cho mỗi dòng khớp.
struct ScanResult {
    matches: Vec<GrepMatch>,
    has_more: bool,
    occurrence_count: usize,
    matched_lines: usize,
}

/// Scan one file and probe one extra match so truncation is evidence based.
/// Quét một file và dò thêm một match để truncated phản ánh đúng bằng chứng.
fn scan_file(
    file: FileView<'_>,
    request: &GrepRequest,
    matcher: Option<&RegexMatcher>,
    cap: usize,
    cancel: &AtomicBool,
) -> Result<ScanResult, CodeGrepError> {
    let FileView {
        path,
        content,
        source,
    } = file;
    let matcher =
        matcher.ok_or_else(|| CodeGrepError::InvalidRequest("pattern is required".into()))?;
    if request.multiline {
        return scan_multiline_file(file, request, matcher, cap, cancel);
    }
    let text = (request.mode == GrepMode::Matches
        && (request.before_context.unwrap_or(request.context_lines) > 0
            || request.after_context.unwrap_or(request.context_lines) > 0))
        .then(|| String::from_utf8_lossy(content));
    let lines: Vec<&str> = text
        .as_deref()
        .map(str::lines)
        .map(Iterator::collect)
        .unwrap_or_default();
    let mut matches = Vec::new();
    let mut has_more = false;
    let mut occurrence_count = 0;
    let mut matched_lines = 0;
    let before_context = request.before_context.unwrap_or(request.context_lines);
    let after_context = request.after_context.unwrap_or(request.context_lines);
    SearcherBuilder::new()
        .binary_detection(BinaryDetection::quit(b'\x00'))
        .line_number(true)
        .multi_line(request.multiline)
        .invert_match(request.invert_match)
        .before_context(before_context)
        .after_context(after_context)
        .build()
        .search_slice(
            matcher,
            content,
            sinks::Bytes(|number, bytes| {
                if cancel.load(Ordering::Relaxed) {
                    return Ok(false);
                }
                let bytes = bytes.strip_suffix(b"\n").unwrap_or(bytes);
                let bytes = bytes.strip_suffix(b"\r").unwrap_or(bytes);
                let found = matcher.find(bytes).map_err(std::io::Error::other)?;
                if request.invert_match {
                    if found.is_some() {
                        return Ok(true);
                    }
                    matched_lines += 1;
                    occurrence_count += 1;
                    if request.mode != GrepMode::Matches {
                        return Ok(true);
                    }
                    if matches.len() >= cap {
                        has_more = true;
                        return Ok(false);
                    }
                    let line = String::from_utf8_lossy(bytes);
                    let (text, truncated) = truncate_line(&line, 0, request.max_columns);
                    let index = number as usize - 1;
                    matches.push(GrepMatch {
                        path: path.into(),
                        line: number,
                        column: 1,
                        text,
                        matched_substrings: Vec::new(),
                        line_truncated: truncated,
                        context_before: context(
                            &lines,
                            index,
                            before_context,
                            true,
                            request.max_columns,
                        ),
                        context_after: context(
                            &lines,
                            index,
                            after_context,
                            false,
                            request.max_columns,
                        ),
                        source,
                        dirty: source == GrepSource::EditOverlay,
                        symbol_key: None,
                        sha256: None,
                    });
                    return Ok(true);
                }
                let Some(_found) = found else {
                    return Ok(true);
                };
                let mut occurrences = Vec::new();
                matcher
                    .find_iter(bytes, |hit| {
                        if cancel.load(Ordering::Relaxed) {
                            return false;
                        }
                        occurrence_count += 1;
                        if request.mode == GrepMode::Matches
                            && occurrences.len() <= cap.saturating_sub(matches.len())
                        {
                            if request.only_matching || occurrences.is_empty() {
                                occurrences.push((hit.start(), hit.end()));
                            }
                        }
                        true
                    })
                    .map_err(std::io::Error::other)?;
                matched_lines += 1;
                if request.mode != GrepMode::Matches {
                    return Ok(true);
                }
                let line = String::from_utf8_lossy(bytes);
                let index = number as usize - 1;
                let output_occurrences = if request.only_matching {
                    occurrences
                } else {
                    occurrences.into_iter().take(1).collect()
                };
                for (occurrence_index, (start, end)) in output_occurrences.into_iter().enumerate() {
                    if matches.len() >= cap {
                        has_more = true;
                        return Ok(false);
                    }
                    let display_offset = String::from_utf8_lossy(&bytes[..start]).len();
                    let (text, truncated) = if request.only_matching {
                        (
                            truncate_line(
                                &String::from_utf8_lossy(&bytes[start..end]),
                                0,
                                request.max_columns,
                            )
                            .0,
                            String::from_utf8_lossy(&bytes[start..end]).chars().count()
                                > request.max_columns,
                        )
                    } else {
                        truncate_line(&line, display_offset, request.max_columns)
                    };
                    matches.push(GrepMatch {
                        path: path.into(),
                        line: number,
                        column: start + 1,
                        text,
                        matched_substrings: if request.only_matching {
                            vec![
                                truncate_line(
                                    &String::from_utf8_lossy(&bytes[start..end]),
                                    0,
                                    request.max_columns,
                                )
                                .0,
                            ]
                        } else {
                            Vec::new()
                        },
                        line_truncated: truncated,
                        context_before: context(
                            &lines,
                            index,
                            if occurrence_index == 0 {
                                before_context
                            } else {
                                0
                            },
                            true,
                            request.max_columns,
                        ),
                        context_after: context(
                            &lines,
                            index,
                            if occurrence_index == 0 {
                                after_context
                            } else {
                                0
                            },
                            false,
                            request.max_columns,
                        ),
                        source,
                        dirty: source == GrepSource::EditOverlay,
                        symbol_key: None,
                        sha256: None,
                    });
                }
                // Continue once after reaching cap so the next matching line can prove truncation.
                // Tiếp tục thêm một callback sau khi chạm cap để chứng minh còn match.
                Ok(true)
            }),
        )
        .map_err(|error| CodeGrepError::Internal(error.to_string()))?;
    check_cancel(cancel)?;
    Ok(ScanResult {
        matches,
        has_more,
        occurrence_count,
        matched_lines,
    })
}

/// Scan a bounded file with cross-line spans and map every span to logical lines.
/// Quét file bounded với span xuyên dòng và ánh xạ mỗi span về các dòng logic.
fn scan_multiline_file(
    file: FileView<'_>,
    request: &GrepRequest,
    matcher: &RegexMatcher,
    cap: usize,
    cancel: &AtomicBool,
) -> Result<ScanResult, CodeGrepError> {
    let FileView {
        path,
        content,
        source,
    } = file;
    if content.is_empty() {
        return Ok(ScanResult {
            matches: Vec::new(),
            has_more: false,
            occurrence_count: 0,
            matched_lines: 0,
        });
    }
    let mut line_ranges = Vec::new();
    let mut start = 0usize;
    for (index, byte) in content.iter().enumerate() {
        if index % 4096 == 0 {
            check_cancel(cancel)?;
        }
        if *byte == b'\n' {
            let mut end = index;
            if end > start && content[end - 1] == b'\r' {
                end -= 1;
            }
            line_ranges.push((start, end));
            start = index + 1;
        }
    }
    if start < content.len() || (content.is_empty() || content.last() != Some(&b'\n')) {
        let mut end = content.len();
        if end > start && content[end - 1] == b'\r' {
            end -= 1;
        }
        line_ranges.push((start, end));
    }
    let line_for_offset = |offset: usize| -> usize {
        line_ranges
            .partition_point(|(line_start, _)| *line_start <= offset)
            .saturating_sub(1)
            .min(line_ranges.len().saturating_sub(1))
    };
    let before_context = request.before_context.unwrap_or(request.context_lines);
    let after_context = request.after_context.unwrap_or(request.context_lines);
    let mut matches = Vec::new();
    let mut has_more = false;
    let mut occurrence_count = 0usize;
    let mut matched_lines = 0usize;
    let mut seen_lines = vec![false; line_ranges.len()];
    let mut covered_lines = vec![false; line_ranges.len()];
    matcher
        .find_iter(content, |hit| {
            if cancel.load(Ordering::Relaxed) {
                return false;
            }
            if hit.start() == content.len() && content.last() == Some(&b'\n') {
                return true;
            }
            let start_line = line_for_offset(hit.start());
            let end_offset = hit.end().saturating_sub(1).max(hit.start());
            let end_line = line_for_offset(end_offset);
            occurrence_count += 1;
            for line in start_line..=end_line {
                if let Some(covered) = covered_lines.get_mut(line) {
                    *covered = true;
                }
            }
            let first_on_line = !seen_lines[start_line];
            if first_on_line {
                seen_lines[start_line] = true;
                matched_lines += 1;
            }
            if request.mode != GrepMode::Matches || request.invert_match {
                return true;
            }
            if !request.only_matching && !first_on_line {
                return true;
            }
            if matches.len() >= cap {
                has_more = true;
                return false;
            }
            let (line_start, _) = line_ranges[start_line];
            let (text, truncated) = if request.only_matching {
                let matched = String::from_utf8_lossy(&content[hit.start()..hit.end()]);
                let (text, truncated) = truncate_line(&matched, 0, request.max_columns);
                (text, truncated)
            } else {
                truncate_line(
                    &String::from_utf8_lossy(&content[line_start..line_ranges[end_line].1]),
                    String::from_utf8_lossy(&content[line_start..hit.start()]).len(),
                    request.max_columns,
                )
            };
            let matched_substrings = if request.only_matching {
                vec![text.clone()]
            } else {
                Vec::new()
            };
            matches.push(GrepMatch {
                path: path.into(),
                line: (start_line + 1) as u64,
                column: hit.start().saturating_sub(line_start) + 1,
                text,
                matched_substrings,
                line_truncated: truncated,
                context_before: multiline_context(
                    content,
                    &line_ranges,
                    start_line,
                    if first_on_line { before_context } else { 0 },
                    true,
                    request.max_columns,
                ),
                context_after: multiline_context(
                    content,
                    &line_ranges,
                    end_line,
                    if first_on_line { after_context } else { 0 },
                    false,
                    request.max_columns,
                ),
                source,
                dirty: source == GrepSource::EditOverlay,
                symbol_key: None,
                sha256: None,
            });
            true
        })
        .map_err(|error| CodeGrepError::Internal(error.to_string()))?;
    if request.invert_match {
        matched_lines = 0;
        occurrence_count = 0;
        for (index, covered) in covered_lines.iter().enumerate() {
            check_cancel(cancel)?;
            if *covered {
                continue;
            }
            matched_lines += 1;
            occurrence_count += 1;
            if request.mode != GrepMode::Matches {
                continue;
            }
            if matches.len() >= cap {
                has_more = true;
                break;
            }
            let (start, end) = line_ranges[index];
            let (text, truncated) = truncate_line(
                &String::from_utf8_lossy(&content[start..end]),
                0,
                request.max_columns,
            );
            matches.push(GrepMatch {
                path: path.into(),
                line: (index + 1) as u64,
                column: 1,
                text,
                matched_substrings: Vec::new(),
                line_truncated: truncated,
                context_before: multiline_context(
                    content,
                    &line_ranges,
                    index,
                    before_context,
                    true,
                    request.max_columns,
                ),
                context_after: multiline_context(
                    content,
                    &line_ranges,
                    index,
                    after_context,
                    false,
                    request.max_columns,
                ),
                source,
                dirty: source == GrepSource::EditOverlay,
                symbol_key: None,
                sha256: None,
            });
        }
    }
    check_cancel(cancel)?;
    Ok(ScanResult {
        matches,
        has_more,
        occurrence_count,
        matched_lines,
    })
}

/// Materialize only the bounded context adjacent to a multiline span.
/// Chỉ tạo nội dung ngữ cảnh bounded liền kề span multiline.
fn multiline_context(
    content: &[u8],
    ranges: &[(usize, usize)],
    index: usize,
    count: usize,
    before: bool,
    max_columns: usize,
) -> Vec<String> {
    let selected = if before {
        index.saturating_sub(count)..index
    } else {
        (index + 1)..(index + 1 + count).min(ranges.len())
    };
    selected
        .map(|line| {
            let (start, end) = ranges[line];
            truncate_line(
                &String::from_utf8_lossy(&content[start..end]),
                0,
                max_columns,
            )
            .0
        })
        .collect()
}

/// Compile ripgrep fixed, case and word options with hard regex memory limits.
/// Compile tùy chọn fixed, case và word ripgrep với giới hạn bộ nhớ regex cứng.
fn compile_pattern(
    pattern: &str,
    fixed: bool,
    case: CaseMode,
    word: bool,
    multiline: bool,
    dotall: bool,
    crlf: bool,
) -> Result<RegexMatcher, CodeGrepError> {
    let mut builder = RegexMatcherBuilder::new();
    builder
        .multi_line(multiline)
        .dot_matches_new_line(dotall)
        .crlf(crlf);
    builder.line_terminator(if multiline { None } else { Some(b'\n') });
    builder
        .fixed_strings(fixed)
        .word(word)
        .case_insensitive(case == CaseMode::Insensitive)
        .case_smart(case == CaseMode::Smart)
        .size_limit(10 * 1024 * 1024)
        .dfa_size_limit(10 * 1024 * 1024)
        .build(pattern)
        .map_err(|error| CodeGrepError::InvalidPattern(error.to_string()))
}

/// Compile the primary or multi-pattern request into one bounded matcher.
/// Biên dịch pattern chính hoặc nhiều pattern thành matcher bounded.
fn compile_request_pattern(request: &GrepRequest) -> Result<Option<RegexMatcher>, CodeGrepError> {
    let mut patterns = request.patterns.clone();
    if let Some(pattern) = request.pattern.as_deref() {
        patterns.push(pattern.to_owned());
    }
    if patterns.is_empty() {
        return Ok(None);
    }
    let use_fixed_matcher = request.fixed_strings && patterns.len() == 1 && !request.line_regexp;
    let pattern = if patterns.len() == 1 || request.fixed_strings {
        if request.fixed_strings && patterns.len() > 1 {
            patterns
                .iter()
                .map(|item| escape_regex(item))
                .collect::<Vec<_>>()
                .join("|")
        } else {
            if request.fixed_strings && request.line_regexp {
                escape_regex(&patterns[0])
            } else {
                patterns[0].clone()
            }
        }
    } else {
        format!("(?:{})", patterns.join(")|(?:"))
    };
    let pattern = if request.line_regexp {
        format!("^(?:{})$", pattern)
    } else {
        pattern
    };
    compile_pattern(
        &pattern,
        use_fixed_matcher,
        request.case_mode,
        request.word,
        request.multiline,
        request.multiline_dotall,
        request.crlf,
    )
    .map(Some)
}

/// Escape regex metacharacters without adding a second regex dependency.
/// Escape ký tự đặc biệt regex mà không thêm dependency regex thứ hai.
fn escape_regex(value: &str) -> String {
    value
        .chars()
        .flat_map(|ch| {
            if ".\\+*?[^]$(){}=!<>|:-".contains(ch) {
                vec!['\\', ch]
            } else {
                vec![ch]
            }
        })
        .collect()
}

/// Collect sorted candidates via FileService; preserve traversal errors and cancellation.
/// Gom ứng viên đã sort qua FileService; giữ lỗi duyệt cây và việc hủy.
fn collect_disk_files(
    scope: &SearchScope,
    globs: &Override,
    cancel: &AtomicBool,
    ignore_cache: Arc<std::sync::Mutex<SearchIgnoreCache>>,
    policy: &SearchFilterPolicy,
) -> Result<(BTreeSet<String>, bool), CodeGrepError> {
    let mut paths = BTreeSet::new();
    let Some(walker) = FileService::search_walk(scope, globs, ignore_cache, policy)? else {
        return Ok((paths, false));
    };
    for entry in walker {
        check_cancel(cancel)?;
        let entry = entry?;
        if entry.file_type().is_some_and(|kind| kind.is_file()) {
            let path = entry
                .path()
                .strip_prefix(&scope.project_root)
                .ok()
                .and_then(|path| path.to_str())
                .ok_or_else(|| {
                    CodeGrepError::InvalidPath("non-UTF-8 or outside-root path".into())
                })?;
            if matches_filters(path, scope, globs) {
                paths.insert(path.to_owned());
            }
        }
    }
    Ok((paths, true))
}

/// Apply confinement, denylist and globs before admitting a disk or staged candidate.
/// Áp dụng confinement, denylist và glob trước khi nhận ứng viên đĩa hoặc staged.
fn matches_filters(path: &str, scope: &SearchScope, globs: &Override) -> bool {
    if path_policy::is_denied_path(path) {
        return false;
    }
    if let Some(prefix) = &scope.normalized_prefix
        && path != prefix
        && !path.starts_with(&format!("{prefix}/"))
    {
        return false;
    }
    !globs
        .matched(scope.project_root.join(path), false)
        .is_ignore()
}

/// Return bounded context lines around a match.
/// Trả các dòng context bounded quanh match.
fn context(lines: &[&str], index: usize, count: usize, before: bool, max: usize) -> Vec<String> {
    let range = if before {
        index.saturating_sub(count)..index
    } else {
        index + 1..(index + 1 + count).min(lines.len())
    };
    range.map(|i| truncate_line(lines[i], 0, max).0).collect()
}

/// Truncate UTF-8 around a match while keeping ellipses inside the column budget.
/// Cắt UTF-8 quanh match và giữ dấu ba chấm trong giới hạn cột.
fn truncate_line(line: &str, match_byte: usize, max_columns: usize) -> (String, bool) {
    let chars: Vec<char> = line.chars().collect();
    if chars.len() <= max_columns {
        return (line.to_owned(), false);
    }
    let mut boundary = match_byte.min(line.len());
    while !line.is_char_boundary(boundary) {
        boundary -= 1;
    }
    let position = line[..boundary].chars().count();
    let budget = max_columns.saturating_sub(2);
    let start = position
        .saturating_sub(budget / 2)
        .min(chars.len() - budget);
    let end = start + budget;
    let mut value = chars[start..end].iter().collect::<String>();
    if start > 0 {
        value.insert(0, '…');
    }
    if end < chars.len() {
        value.push('…');
    }
    (value, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::files::{search::SearchFixture, service::FileService};

    /// Build a deterministic bounded request for virtual-view tests.
    /// Tạo request bounded deterministic cho test virtual-view.
    fn request(mode: GrepMode) -> GrepRequest {
        GrepRequest {
            project_id: 1,
            workspace_id: Some("test-workspace".into()),
            mode,
            pattern: (mode != GrepMode::Files).then(|| "needle".into()),
            patterns: Vec::new(),
            fixed_strings: true,
            case_mode: CaseMode::Sensitive,
            word: false,
            line_regexp: false,
            invert_match: false,
            only_matching: false,
            multiline: false,
            multiline_dotall: false,
            crlf: false,
            sort: SortMode::Path,
            sort_desc: false,
            stats: false,
            path: None,
            glob: Vec::new(),
            paths: Vec::new(),
            iglob: Vec::new(),
            file_type: Vec::new(),
            type_not: Vec::new(),
            include_hidden: false,
            respect_gitignore: true,
            max_depth: None,
            max_filesize: None,
            context_lines: 1,
            before_context: None,
            after_context: None,
            limit: 50,
            max_per_file: 10,
            max_columns: 40,
            include_overlay: true,
        }
    }

    /// Create the project root scope used by pure FileService boundary tests.
    /// Tạo scope root project dùng cho test boundary FileService thuần.
    fn scope(fixture: &SearchFixture) -> SearchScope {
        FileService::search_scope_at(&fixture.root, None).expect("fixture root is valid")
    }

    /// Verify disk matches and bounded context use the deterministic ripgrep engine.
    /// Kiểm tra match trên đĩa và context bounded dùng engine ripgrep deterministic.
    #[tokio::test]
    async fn disk_matches_and_context_are_bounded() {
        let fixture = SearchFixture::new();
        fixture.write("src/lib.rs", b"before\nneedle here\nafter\n");
        let cancel = Arc::new(AtomicBool::new(false));
        let response = grep_in_root(
            scope(&fixture),
            OverlaySnapshot::default(),
            request(GrepMode::Matches),
            cancel,
        )
        .unwrap();
        assert_eq!(response.matches.len(), 1);
        assert_eq!(response.matches[0].path, "src/lib.rs");
        assert_eq!(response.matches[0].line, 2);
        assert_eq!(response.matches[0].context_before, vec!["before"]);
        assert_eq!(response.matches[0].context_after, vec!["after"]);
        assert_eq!(response.matches[0].source, GrepSource::Disk);
    }

    /// Verify modified, created and deleted overlay entries override the disk view.
    /// Kiểm tra overlay modified, created và deleted ghi đè view trên đĩa.
    #[tokio::test]
    async fn overlay_precedence_covers_all_staged_states() {
        let fixture = SearchFixture::new();
        fixture.write("src/changed.rs", b"old\n");
        fixture.write("src/deleted.rs", b"needle\n");
        let mut entries = HashMap::new();
        entries.insert(
            "src/changed.rs".into(),
            StagedEntry::Modified {
                content: Arc::from(&b"new needle\n"[..]),
                base_sha256: "base".into(),
                staged_sha256: "staged".into(),
            },
        );
        entries.insert(
            "src/created.rs".into(),
            StagedEntry::Created {
                content: Arc::from(&b"created needle\n"[..]),
                staged_sha256: "staged".into(),
            },
        );
        entries.insert(
            "src/deleted.rs".into(),
            StagedEntry::Deleted {
                base_sha256: "sha256:test".into(),
            },
        );
        let snapshot = OverlaySnapshot {
            workspace_id: Some("ws".into()),
            entries,
        };
        let response = grep_in_root(
            scope(&fixture),
            snapshot,
            request(GrepMode::Matches),
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap();
        let paths: BTreeSet<_> = response
            .matches
            .iter()
            .map(|item| item.path.as_str())
            .collect();
        assert_eq!(paths, BTreeSet::from(["src/changed.rs", "src/created.rs"]));
        assert!(
            response
                .matches
                .iter()
                .all(|item| item.source == GrepSource::EditOverlay && item.dirty)
        );
    }

    /// Verify files modes, denylist and invalid patterns remain bounded and deterministic.
    /// Kiểm tra mode files, denylist và pattern lỗi vẫn bounded và deterministic.
    #[tokio::test]
    async fn files_mode_and_security_filters_are_enforced() {
        let fixture = SearchFixture::new();
        fixture.write("src/lib.rs", b"needle\n");
        fixture.write(".env", b"needle\n");
        fixture.write("secrets.pem", b"needle\n");
        let response = grep_in_root(
            scope(&fixture),
            OverlaySnapshot::default(),
            request(GrepMode::Files),
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap();
        assert_eq!(
            response
                .files
                .iter()
                .map(|file| file.path.as_str())
                .collect::<Vec<_>>(),
            vec!["src/lib.rs"]
        );
        assert!(matches!(
            compile_pattern("[", false, CaseMode::Sensitive, false, false, false, false),
            Err(CodeGrepError::InvalidPattern(_))
        ));
        let denied = FileService::search_scope_at(&fixture.root, Some(".env"));
        assert!(matches!(denied, Err(FileServiceError::ProtectedPath(_))));
    }

    /// Verify include_overlay=false returns only disk content and ignores staged files.
    /// Kiểm tra include_overlay=false chỉ trả nội dung đĩa và bỏ qua file staged.
    #[tokio::test]
    async fn overlay_can_be_disabled() {
        let fixture = SearchFixture::new();
        fixture.write("src/disk.rs", b"needle\n");
        let snapshot = OverlaySnapshot {
            workspace_id: Some("ws".into()),
            entries: HashMap::from([(
                "src/new.rs".into(),
                StagedEntry::Created {
                    content: Arc::from(&b"needle\n"[..]),
                    staged_sha256: "x".into(),
                },
            )]),
        };
        let mut request = request(GrepMode::Matches);
        request.include_overlay = false;
        let response = grep_in_root(
            scope(&fixture),
            snapshot,
            request,
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap();
        assert_eq!(
            response
                .matches
                .iter()
                .map(|item| item.path.as_str())
                .collect::<Vec<_>>(),
            vec!["src/disk.rs"]
        );
    }
    /// Run the same scoped engine with a captured mock edit snapshot.
    /// Chạy cùng engine giới hạn scope với snapshot edit mock đã chụp.
    fn run(
        fixture: &SearchFixture,
        request: GrepRequest,
        snapshot: OverlaySnapshot,
    ) -> Result<GrepResponse, CodeGrepError> {
        let scope = FileService::search_scope_at(&fixture.root, request.path.as_deref())?;
        let overlay = MockEditOverlay(snapshot);
        let snapshot = if request.include_overlay {
            overlay.snapshot(request.project_id, request.workspace_id.as_deref())
        } else {
            OverlaySnapshot::default()
        };
        grep_in_root(scope, snapshot, request, Arc::new(AtomicBool::new(false)))
    }

    /// Test-only overlay that asserts the engine receives the trusted project/workspace.
    /// Overlay test xác nhận engine nhận project/workspace tin cậy.
    struct MockEditOverlay(OverlaySnapshot);

    impl EditOverlaySource for MockEditOverlay {
        /// Capture a read-only snapshot only for the request's test context.
        /// Chụp snapshot chỉ đọc cho đúng context test của request.
        fn snapshot(&self, project_id: u64, workspace_id: Option<&str>) -> OverlaySnapshot {
            assert_eq!(project_id, 1);
            assert_eq!(workspace_id, Some("test-workspace"));
            self.0.clone()
        }
    }

    /// Build a new staged file without allocating a second copy of its content.
    /// Tạo file staged mới mà không cấp phát thêm bản sao nội dung.
    fn created(content: &[u8]) -> StagedEntry {
        StagedEntry::Created {
            content: Arc::from(content),
            staged_sha256: "test-sha".into(),
        }
    }

    /// Verify regex, fixed strings, all case modes and whole-word semantics.
    /// Kiểm tra regex, chuỗi literal, mọi case mode và ngữ nghĩa nguyên từ.
    #[tokio::test]
    async fn pattern_case_fixed_and_word_modes() {
        let fixture = SearchFixture::new();
        fixture.write(
            "text.rs",
            b"foo.bar(baz[0])\nfooXbar\nNeedle\nneedle\nNEEDLE\nid project_id valid\n",
        );
        let mut req = request(GrepMode::Matches);
        req.pattern = Some("foo.bar(baz[0])".into());
        assert_eq!(
            run(&fixture, req.clone(), OverlaySnapshot::default())
                .unwrap()
                .matches[0]
                .line,
            1
        );
        req.fixed_strings = false;
        req.pattern = Some("foo.bar".into());
        assert_eq!(
            run(&fixture, req.clone(), OverlaySnapshot::default())
                .unwrap()
                .matches
                .len(),
            2
        );
        req.pattern = Some("needle".into());
        for (case, count) in [
            (CaseMode::Smart, 3),
            (CaseMode::Sensitive, 1),
            (CaseMode::Insensitive, 3),
        ] {
            req.case_mode = case;
            assert_eq!(
                run(&fixture, req.clone(), OverlaySnapshot::default())
                    .unwrap()
                    .matches
                    .len(),
                count
            );
        }
        req.case_mode = CaseMode::Smart;
        req.pattern = Some("Needle".into());
        assert_eq!(
            run(&fixture, req.clone(), OverlaySnapshot::default())
                .unwrap()
                .matches
                .len(),
            1
        );
        req.word = true;
        req.pattern = Some("id".into());
        let result = run(&fixture, req, OverlaySnapshot::default()).unwrap();
        assert_eq!(result.matches.len(), 1);
        assert_eq!(result.matches[0].column, 1);
    }

    /// Verify created-only explicit paths and deleted files across all three modes.
    /// Kiểm tra path tường minh chỉ có staged Created và Deleted trong cả ba mode.
    #[tokio::test]
    async fn overlay_created_and_deleted_in_all_modes() {
        let fixture = SearchFixture::new();
        fixture.write("deleted.rs", b"needle\n");
        let snapshot = OverlaySnapshot {
            workspace_id: Some("test-workspace".into()),
            entries: HashMap::from([
                ("nested/new.rs".into(), created(b"needle\n")),
                (
                    "deleted.rs".into(),
                    StagedEntry::Deleted {
                        base_sha256: "sha256:test".into(),
                    },
                ),
            ]),
        };
        for mode in [
            GrepMode::Matches,
            GrepMode::FilesWithMatches,
            GrepMode::Files,
        ] {
            let req = request(mode);
            let result = run(&fixture, req.clone(), snapshot.clone()).unwrap();
            assert!(
                result
                    .matches
                    .iter()
                    .all(|item| item.path == "nested/new.rs" && item.dirty)
            );
            assert!(result.files.iter().all(|item| item.path == "nested/new.rs"
                && item.dirty
                && item.match_count.is_none()));
            assert_eq!(result.matches.len() + result.files.len(), 1);
            let mut req = req;
            req.path = Some("nested/new.rs".into());
            assert_eq!(
                run(&fixture, req, snapshot.clone()).unwrap().files_scanned,
                1
            );
        }
        let mut req = request(GrepMode::Matches);
        req.path = Some("nested/new.rs".into());
        req.include_overlay = false;
        assert!(matches!(
            run(&fixture, req, snapshot),
            Err(CodeGrepError::FileService(FileServiceError::FileNotFound))
        ));
    }

    /// Verify only current staged content is searchable and the original disk remains untouched.
    /// Kiểm tra chỉ nội dung staged hiện tại được tìm và đĩa gốc không bị sửa.
    #[tokio::test]
    async fn modified_content_replaces_disk_without_mutation() {
        let fixture = SearchFixture::new();
        fixture.write("modified.rs", b"disk needle\n");
        let snapshot = OverlaySnapshot {
            workspace_id: None,
            entries: HashMap::from([(
                "modified.rs".into(),
                StagedEntry::Modified {
                    content: Arc::from(&b"staged content\n"[..]),
                    base_sha256: "base".into(),
                    staged_sha256: "new".into(),
                },
            )]),
        };
        for mode in [GrepMode::Matches, GrepMode::FilesWithMatches] {
            assert_eq!(
                run(&fixture, request(mode), snapshot.clone())
                    .unwrap()
                    .files_matched,
                0
            );
            let mut req = request(mode);
            req.include_overlay = false;
            let result = run(&fixture, req, snapshot.clone()).unwrap();
            assert_eq!(result.files_matched, 1);
            assert!(
                result
                    .matches
                    .iter()
                    .all(|item| item.source == GrepSource::Disk && !item.dirty)
            );
        }
        assert_eq!(
            FileService::read_search_file(&scope(&fixture), "modified.rs", 100)
                .unwrap()
                .unwrap(),
            b"disk needle\n"
        );
    }

    /// Verify hidden files, nested ignores, glob exclusions and directory scoping.
    /// Kiểm tra file ẩn, ignore lồng nhau, glob exclude và scope thư mục.
    #[tokio::test]
    async fn ignores_globs_and_scopes_apply_to_virtual_files() {
        let fixture = SearchFixture::new();
        for path in [
            "src/a.rs",
            "src/b.js",
            "ignored/c.rs",
            ".hidden.rs",
            "src/skip.rs",
        ] {
            fixture.write(path, b"needle\n");
        }
        fixture.write(".gitignore", b"ignored/\n");
        fixture.write("src/.gitignore", b"skip.rs\n");
        let snapshot = OverlaySnapshot {
            workspace_id: None,
            entries: HashMap::from([
                ("ignored/staged.rs".into(), created(b"needle")),
                ("src/new.rs".into(), created(b"needle")),
                (".hidden-staged.rs".into(), created(b"needle")),
            ]),
        };
        let req = request(GrepMode::Files);
        let result = run(&fixture, req.clone(), snapshot.clone()).unwrap();
        assert_eq!(
            result
                .files
                .iter()
                .map(|item| item.path.as_str())
                .collect::<Vec<_>>(),
            ["src/a.rs", "src/b.js", "src/new.rs"]
        );
        let mut req = req;
        req.path = Some("src".into());
        req.glob = vec!["*.rs".into(), "!**/new.rs".into(), "!**/skip.rs".into()];
        let result = run(&fixture, req, snapshot).unwrap();
        assert_eq!(
            result
                .files
                .iter()
                .map(|item| item.path.as_str())
                .collect::<Vec<_>>(),
            ["src/a.rs"]
        );
        let mut req = request(GrepMode::Files);
        req.glob = vec!["!*.js".into()];
        assert_eq!(
            run(&fixture, req, OverlaySnapshot::default())
                .unwrap()
                .files
                .len(),
            1
        );
    }

    /// Verify secrets cannot be exposed by glob whitelists or staged overlay entries.
    /// Kiểm tra secret không thể bị mở bằng glob whitelist hoặc entry staged overlay.
    #[tokio::test]
    async fn denylist_wins_over_globs_and_overlay() {
        let fixture = SearchFixture::new();
        for path in [
            "safe.rs",
            ".env",
            ".env.local",
            ".git/config",
            "private.pem",
            "id_ed25519",
        ] {
            fixture.write(path, b"needle");
        }
        let snapshot = OverlaySnapshot {
            workspace_id: None,
            entries: HashMap::from([
                (".env".into(), created(b"needle")),
                ("other.key".into(), created(b"needle")),
            ]),
        };
        let mut req = request(GrepMode::Matches);
        req.glob = vec!["**".into()];
        let result = run(&fixture, req.clone(), snapshot.clone()).unwrap();
        assert_eq!(
            result
                .matches
                .iter()
                .map(|item| item.path.as_str())
                .collect::<Vec<_>>(),
            ["safe.rs"]
        );
        req.glob = vec![".env".into()];
        assert!(run(&fixture, req, snapshot).unwrap().matches.is_empty());
        for path in [".env", ".git/config", "private.pem"] {
            let mut req = request(GrepMode::Files);
            req.path = Some(path.into());
            assert!(matches!(
                run(&fixture, req, OverlaySnapshot::default()),
                Err(CodeGrepError::DeniedPath(_))
            ));
        }
    }

    /// Verify traversal, symlink escapes, sensitive aliases and staged escapes fail closed.
    /// Kiểm tra traversal, symlink thoát root, alias secret và staged escape bị chặn.
    #[cfg(unix)]
    #[tokio::test]
    async fn path_and_symlink_isolation() {
        let fixture = SearchFixture::new();
        let other = SearchFixture::new();
        other.write("foreign.rs", b"needle");
        fixture.write(".env", b"needle");
        fixture.symlink("outside", &other.root);
        fixture.symlink("alias.rs", &fixture.root.join(".env"));
        for path in ["../outside", "/etc/passwd", "outside/foreign.rs"] {
            let mut req = request(GrepMode::Matches);
            req.path = Some(path.into());
            assert!(matches!(
                run(&fixture, req, OverlaySnapshot::default()),
                Err(CodeGrepError::InvalidPath(_))
            ));
        }
        let mut req = request(GrepMode::Matches);
        req.path = Some("alias.rs".into());
        assert!(matches!(
            run(&fixture, req, OverlaySnapshot::default()),
            Err(CodeGrepError::DeniedPath(_))
        ));
        let snapshot = OverlaySnapshot {
            workspace_id: None,
            entries: HashMap::from([("outside/staged.rs".into(), created(b"needle"))]),
        };
        assert!(matches!(
            run(&fixture, request(GrepMode::Matches), snapshot),
            Err(CodeGrepError::InvalidPath(_))
        ));
        assert!(
            run(
                &fixture,
                request(GrepMode::Matches),
                OverlaySnapshot::default()
            )
            .unwrap()
            .matches
            .is_empty()
        );
        fixture.symlink(".gitignore", &other.root.join("foreign.rs"));
        fixture.write("safe.rs", b"needle");
        assert!(matches!(
            run(
                &fixture,
                request(GrepMode::Matches),
                OverlaySnapshot::default()
            ),
            Err(CodeGrepError::InvalidPath(_))
        ));
    }

    /// Verify binary and oversized virtual content are excluded without unbounded reads.
    /// Kiểm tra nội dung ảo binary và quá cỡ bị bỏ qua mà không đọc không giới hạn.
    #[tokio::test]
    async fn binary_and_large_files_are_skipped() {
        let fixture = SearchFixture::new();
        fixture.write("binary.rs", b"needle\0data");
        fixture.write(
            "large.rs",
            &vec![b'x'; DEFAULT_MAX_FILESIZE_BYTES as usize + 1],
        );
        let snapshot = OverlaySnapshot {
            workspace_id: None,
            entries: HashMap::from([
                ("staged-binary.rs".into(), created(b"needle\0data")),
                (
                    "staged-large.rs".into(),
                    created(&vec![b'x'; DEFAULT_MAX_FILESIZE_BYTES as usize + 1]),
                ),
            ]),
        };
        let result = run(&fixture, request(GrepMode::Matches), snapshot.clone()).unwrap();
        assert!(result.matches.is_empty());
        assert_eq!(result.files_scanned, 0);
        // Like rg --files, listing does not open content to detect binary data.
        // Như rg --files, liệt kê không mở nội dung để phát hiện binary.
        assert_eq!(
            run(&fixture, request(GrepMode::Files), snapshot)
                .unwrap()
                .files
                .len(),
            2
        );
    }

    /// Verify deterministic global/per-file bounds, matching-line semantics and early stop.
    /// Kiểm tra giới hạn toàn cục/từng file deterministic, ngữ nghĩa dòng khớp và dừng sớm.
    #[tokio::test]
    async fn limits_sorting_and_truncated_evidence() {
        let fixture = SearchFixture::new();
        fixture.write("z.rs", b"needle");
        fixture.write("a.rs", b"needle needle\nneedle\nneedle");
        for mode in [
            GrepMode::Matches,
            GrepMode::FilesWithMatches,
            GrepMode::Files,
        ] {
            let mut req = request(mode);
            req.limit = 1;
            let result = run(&fixture, req, OverlaySnapshot::default()).unwrap();
            assert!(result.truncated);
            assert_eq!(result.files_scanned, 1);
            assert_eq!(result.matches.len() + result.files.len(), 1);
            assert_eq!(
                result
                    .matches
                    .first()
                    .map(|item| item.path.as_str())
                    .or(result.files.first().map(|item| item.path.as_str())),
                Some("a.rs")
            );
        }
        let mut req = request(GrepMode::Matches);
        req.max_per_file = 2;
        let result = run(&fixture, req, OverlaySnapshot::default()).unwrap();
        assert_eq!(result.matches.len(), 3);
        assert_eq!(result.total_matches, 3);
        assert!(result.truncated);
        assert_eq!(result.matches[1].line, 2);

        let exact = SearchFixture::new();
        exact.write("only.rs", b"needle\nneedle");
        let mut req = request(GrepMode::Matches);
        req.max_per_file = 2;
        let result = run(&exact, req, OverlaySnapshot::default()).unwrap();
        assert_eq!(result.matches.len(), 2);
        assert!(!result.truncated);
    }

    /// Verify UTF-8 truncation keeps the hit visible and bounds context as well.
    /// Kiểm tra cắt UTF-8 giữ match nhìn thấy và giới hạn cả context.
    #[tokio::test]
    async fn minified_utf8_and_context_are_safe() {
        let fixture = SearchFixture::new();
        let long = format!("{}needle{}", "α".repeat(80), "β".repeat(80));
        fixture.write(
            "text.rs",
            format!("{}\n{long}\n{}", "界".repeat(100), "é".repeat(100)).as_bytes(),
        );
        let result = run(
            &fixture,
            request(GrepMode::Matches),
            OverlaySnapshot::default(),
        )
        .unwrap();
        let item = &result.matches[0];
        assert_eq!(item.column, 161);
        assert!(item.line_truncated && item.text.contains("needle"));
        assert!(item.text.chars().count() <= 40);
        assert!(
            item.context_before
                .iter()
                .chain(&item.context_after)
                .all(|line| line.chars().count() <= 40)
        );
        assert_eq!(truncate_line("é界", 1, 40), ("é界".into(), false));
        fixture.write("invalid.rs", b"\xffneedle");
        assert_eq!(
            run(
                &fixture,
                request(GrepMode::Matches),
                OverlaySnapshot::default()
            )
            .unwrap()
            .matches
            .len(),
            2
        );
    }

    /// Verify invalid request, regex, glob and overlay paths report their own error categories.
    /// Kiểm tra request, regex, glob và path overlay sai trả đúng nhóm lỗi.
    #[tokio::test]
    async fn invalid_input_is_rejected() {
        let fixture = SearchFixture::new();
        let mut req = request(GrepMode::Files);
        req.pattern = Some("needle".into());
        assert!(matches!(
            run(&fixture, req, OverlaySnapshot::default()),
            Err(CodeGrepError::InvalidRequest(_))
        ));
        let mut req = request(GrepMode::Matches);
        req.pattern = Some("[".into());
        req.fixed_strings = false;
        assert!(matches!(
            run(&fixture, req, OverlaySnapshot::default()),
            Err(CodeGrepError::InvalidPattern(_))
        ));
        let mut req = request(GrepMode::Matches);
        req.glob = vec!["[".into()];
        assert!(matches!(
            run(&fixture, req, OverlaySnapshot::default()),
            Err(CodeGrepError::InvalidGlob(_))
        ));
        let mut req = request(GrepMode::Matches);
        req.limit = 0;
        assert!(validate_request(&req).is_err());

        let mut req = request(GrepMode::Matches);
        req.patterns = vec!["needle".into()];
        assert!(validate_request(&req).is_err());
        req = request(GrepMode::Matches);
        req.context_lines = 11;
        assert!(validate_request(&req).is_err());
        for path in ["../outside.rs", "./safe.rs", "src/../safe.rs"] {
            let snapshot = OverlaySnapshot {
                workspace_id: None,
                entries: HashMap::from([(path.into(), created(b"needle"))]),
            };
            assert!(matches!(
                run(&fixture, request(GrepMode::Matches), snapshot),
                Err(CodeGrepError::InvalidPath(_))
            ));
        }
    }

    /// Verify Phase 2 summary modes count matching lines and occurrences.
    /// Kiểm tra các mode summary Phase 2 đếm dòng khớp và occurrence.
    #[tokio::test]
    async fn summary_modes_and_multiple_patterns() {
        let fixture = SearchFixture::new();
        fixture.write("match.rs", b"needle needle\nother\nneedle\n");
        fixture.write("empty.rs", b"other\n");
        let mut count = request(GrepMode::Count);
        let result = run(&fixture, count.clone(), OverlaySnapshot::default()).unwrap();
        assert_eq!(
            result
                .files
                .iter()
                .find(|f| f.path == "match.rs")
                .and_then(|f| f.match_count),
            Some(2)
        );
        count.mode = GrepMode::CountMatches;
        let result = run(&fixture, count, OverlaySnapshot::default()).unwrap();
        assert_eq!(
            result
                .files
                .iter()
                .find(|f| f.path == "match.rs")
                .and_then(|f| f.occurrence_count),
            Some(3)
        );
        let result = run(
            &fixture,
            request(GrepMode::FilesWithoutMatch),
            OverlaySnapshot::default(),
        )
        .unwrap();
        assert!(result.files.iter().any(|f| f.path == "empty.rs"));
        let mut multi = request(GrepMode::Matches);
        multi.pattern = None;
        multi.patterns = vec!["needle".into(), "other".into()];
        assert_eq!(
            run(&fixture, multi, OverlaySnapshot::default())
                .unwrap()
                .matches
                .len(),
            4
        );
    }

    /// Verify line-regexp, inverted lines, only-matching output and independent context bounds.
    /// Kiểm tra line-regexp, dòng đảo, output only-matching và context độc lập.
    #[tokio::test]
    async fn pattern_flags_and_independent_context() {
        let fixture = SearchFixture::new();
        fixture.write("flags.rs", b"before\nneedle\nafter\nneedle extra\n");
        let mut full = request(GrepMode::Matches);
        full.pattern = Some("needle".into());
        full.line_regexp = true;
        full.before_context = Some(1);
        full.after_context = Some(0);
        let result = run(&fixture, full, OverlaySnapshot::default()).unwrap();
        assert_eq!(result.matches.len(), 1);
        assert_eq!(result.matches[0].context_before, vec!["before"]);
        assert!(result.matches[0].context_after.is_empty());

        let mut inverted = request(GrepMode::Matches);
        inverted.pattern = Some("needle".into());
        inverted.invert_match = true;
        let result = run(&fixture, inverted, OverlaySnapshot::default()).unwrap();
        assert!(
            result
                .matches
                .iter()
                .all(|item| !item.text.contains("needle"))
        );

        let mut only = request(GrepMode::Matches);
        only.pattern = Some("needle".into());
        only.only_matching = true;
        let result = run(&fixture, only, OverlaySnapshot::default()).unwrap();
        assert_eq!(result.matches.len(), 2);
        assert!(result.matches.iter().all(|item| item.text == "needle"));
        assert!(
            result
                .matches
                .iter()
                .all(|item| item.matched_substrings == vec!["needle"])
        );
    }

    /// Verify traversal options fail closed until their FileService walker support is available.
    /// Kiểm tra option traversal fail closed cho tới khi walker FileService hỗ trợ đầy đủ.
    #[tokio::test]
    async fn traversal_options_are_validated_or_explicitly_unsupported() {
        let fixture = SearchFixture::new();
        let mut paths_request = request(GrepMode::Matches);
        paths_request.paths = vec!["src".into()];
        let paths_result = run(&fixture, paths_request, OverlaySnapshot::default());
        assert!(paths_result.is_err());
        let mut depth_request = request(GrepMode::Matches);
        depth_request.max_depth = Some(1);
        let _ = run(&fixture, depth_request, OverlaySnapshot::default()).unwrap();
    }

    /// Verify path ordering and bounded scan statistics are stable and project-relative.
    /// Kiểm tra thứ tự path và stats scan bounded ổn định, chỉ dùng path tương đối project.
    #[tokio::test]
    async fn sort_desc_and_stats_are_bounded() {
        let fixture = SearchFixture::new();
        fixture.write("a.rs", b"needle\n");
        fixture.write("z.rs", b"needle\n");
        let mut request = request(GrepMode::Matches);
        request.sort_desc = true;
        request.stats = true;
        let response = run(&fixture, request, OverlaySnapshot::default()).unwrap();
        assert_eq!(
            response.matches.first().map(|item| item.path.as_str()),
            Some("z.rs")
        );
        let stats = response.stats.expect("requested stats");
        assert_eq!(stats.files_scanned, 2);
        assert!(stats.bytes_searched > 0);
        assert_eq!(stats.overlay_files_scanned, 0);
    }

    /// Verify bounded multiline matching reports the starting line without unbounded buffering.
    /// Kiểm tra multiline bounded trả dòng bắt đầu mà không buffer không giới hạn.
    #[tokio::test]
    async fn multiline_bounded_match() {
        let fixture = SearchFixture::new();
        fixture.write("multi.rs", b"before\nneedle\nvalue\nafter\n");
        let mut request = request(GrepMode::Matches);
        request.pattern = Some("needle\\nvalue".into());
        request.fixed_strings = false;
        request.multiline = true;
        request.multiline_dotall = false;
        let response = run(&fixture, request, OverlaySnapshot::default()).unwrap();
        assert!(response.matches.iter().any(|item| item.line == 2));
    }

    /// Verify multiline line/column, CRLF, dotall and bounded mode semantics.
    /// Kiểm tra line/column multiline, CRLF, dotall và semantics mode bounded.
    #[tokio::test]
    async fn multiline_reports_spans_counts_and_context() {
        let fixture = SearchFixture::new();
        fixture.write("multi.rs", b"head\r\nneedle\r\nvalue\r\ntail\r\n");
        let mut matches_request = request(GrepMode::Matches);
        matches_request.pattern = Some("needle(?:\\x0d)?\\nvalue".into());
        matches_request.fixed_strings = false;
        matches_request.multiline = true;
        matches_request.crlf = true;
        matches_request.context_lines = 1;
        let response = grep_in_root(
            scope(&fixture),
            OverlaySnapshot::default(),
            matches_request,
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap();
        assert_eq!(response.matches.len(), 1);
        assert_eq!(response.matches[0].line, 2);
        assert_eq!(response.matches[0].column, 1);
        assert_eq!(response.matches[0].context_before, vec!["head"]);
        assert_eq!(response.matches[0].context_after, vec!["tail"]);

        let mut count = request(GrepMode::Count);
        count.pattern = Some("needle(?:\\x0d)?\\nvalue".into());
        count.fixed_strings = false;
        count.multiline = true;
        count.crlf = true;
        let counted = grep_in_root(
            scope(&fixture),
            OverlaySnapshot::default(),
            count,
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap();
        assert_eq!(counted.files[0].match_count, Some(1));
        assert_eq!(counted.total_matches, 1);
    }

    /// Exercise bounded multiline spans, UTF-8 columns, dotall, inversion and cancellation.
    /// Kiểm tra span multiline bounded, cột UTF-8, dotall, đảo match và hủy tác vụ.
    #[test]
    fn multiline_scanner_semantic_matrix() {
        let content = "đ needle needle\nvalue\ntail".as_bytes();
        let mut req = request(GrepMode::Matches);
        req.multiline = true;
        req.fixed_strings = false;
        req.only_matching = true;
        req.pattern = Some("needle|value".into());
        let matcher = compile_request_pattern(&req).unwrap().unwrap();
        let scan = |req: &GrepRequest, matcher: &RegexMatcher, cap| {
            scan_file(
                FileView {
                    path: "multi.rs",
                    content,
                    source: GrepSource::EditOverlay,
                },
                req,
                Some(matcher),
                cap,
                &AtomicBool::new(false),
            )
            .unwrap()
        };
        let result = scan(&req, &matcher, 3);
        assert_eq!(
            result
                .matches
                .iter()
                .map(|m| (m.line, m.column))
                .collect::<Vec<_>>(),
            vec![(1, 4), (1, 11), (2, 1)]
        );
        assert_eq!((result.matched_lines, result.occurrence_count), (2, 3));
        assert!(!result.has_more);
        assert!(
            result
                .matches
                .iter()
                .all(|m| m.dirty && m.source == GrepSource::EditOverlay)
        );
        assert!(result.matches[1].context_before.is_empty());
        assert!(scan(&req, &matcher, 2).has_more);
        req.mode = GrepMode::Count;
        assert_eq!(scan(&req, &matcher, 1).matched_lines, 2);
        req.mode = GrepMode::CountMatches;
        assert_eq!(scan(&req, &matcher, 1).occurrence_count, 3);
        req.mode = GrepMode::Matches;
        req.only_matching = false;
        assert_eq!(scan(&req, &matcher, 10).matches.len(), 2);
        req.pattern = Some("needle.*value".into());
        let no_dotall = compile_request_pattern(&req).unwrap().unwrap();
        assert!(scan(&req, &no_dotall, 10).matches.is_empty());
        req.multiline_dotall = true;
        let dotall = compile_request_pattern(&req).unwrap().unwrap();
        let result = scan(&req, &dotall, 10);
        assert_eq!(result.matches[0].line, 1);
        assert!(result.matches[0].text.contains("\nvalue"));
        assert_eq!(result.matches[0].context_after, vec!["tail"]);
        req.invert_match = true;
        let result = scan(&req, &dotall, 10);
        assert_eq!(
            result.matches.iter().map(|m| m.line).collect::<Vec<_>>(),
            vec![3]
        );
        assert!(matches!(
            scan_file(
                FileView {
                    path: "multi.rs",
                    content,
                    source: GrepSource::Disk
                },
                &req,
                Some(&dotall),
                10,
                &AtomicBool::new(true)
            ),
            Err(CodeGrepError::Timeout)
        ));
        req.invert_match = false;
        req.only_matching = true;
        let long = vec![b'x'; 500];
        req.pattern = Some("x+".into());
        let matcher = compile_request_pattern(&req).unwrap().unwrap();
        let result = scan_file(
            FileView {
                path: "long.rs",
                content: &long,
                source: GrepSource::Disk,
            },
            &req,
            Some(&matcher),
            1,
            &AtomicBool::new(false),
        )
        .unwrap();
        assert!(result.matches[0].line_truncated);
        assert!(result.matches[0].text.chars().count() <= req.max_columns);
        assert!(!result.has_more);
    }

    /// Verify cancellation is observed before traversal and request-drop signals the worker.
    /// Kiểm tra hủy được nhận trước traversal và drop request báo hiệu worker.
    #[tokio::test]
    async fn cancellation_stops_blocking_scan() {
        let fixture = SearchFixture::new();
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let _guard = CancelOnDrop(Arc::clone(&cancel));
        }
        assert!(matches!(
            grep_in_root(
                scope(&fixture),
                OverlaySnapshot::default(),
                request(GrepMode::Matches),
                cancel
            ),
            Err(CodeGrepError::Timeout)
        ));
    }
    /// Verify the real deadline returns Timeout and a detached blocking task observes cancellation.
    /// Kiểm tra deadline thật trả Timeout và blocking task tách rời nhận tín hiệu hủy.
    #[tokio::test]
    async fn timeout_cancels_detached_blocking_work() {
        let cancel = Arc::new(AtomicBool::new(false));
        let stopped = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let worker_stopped = Arc::clone(&stopped);
        let worker = tokio::task::spawn_blocking(move || {
            while !worker_cancel.load(Ordering::Relaxed) {
                std::thread::yield_now();
            }
            worker_stopped.store(true, Ordering::Relaxed);
            Ok::<_, CodeGrepError>(())
        });
        let result = finish_before_deadline(
            Arc::clone(&cancel),
            async {
                worker
                    .await
                    .map_err(|error| CodeGrepError::Internal(error.to_string()))?
            },
            Duration::from_millis(20),
        )
        .await;
        assert!(matches!(result, Err(CodeGrepError::Timeout)));
        assert!(cancel.load(Ordering::Relaxed));
        tokio::time::timeout(Duration::from_secs(2), async {
            while !stopped.load(Ordering::Relaxed) {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("detached worker must stop cooperatively");
    }
}
