//! Project-scoped source reading through FileService with bounded excerpts.
//! Đọc source theo project qua FileService với excerpt có giới hạn.

use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::atomic::{AtomicU64, Ordering},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use super::edit_overlay::{EditOverlaySource, StagedEntry};
use crate::modules::files::{
    checksum, error::FileServiceError, model::FileFingerprint, service::FileService,
};

/// Maximum bytes loaded from one project file during Phase 1.
/// Số byte tối đa đọc từ một file project trong Phase 1.
pub const MAX_FULL_FILE_BYTES: usize = 8 * 1024 * 1024;
/// Maximum source lines returned by one read request.
/// Số dòng source tối đa trả về trong một request đọc.
pub const MAX_READ_LINES: u32 = 300;
/// Maximum UTF-8 bytes returned in one excerpt response.
/// Số byte UTF-8 tối đa trả về trong một response excerpt.
pub const MAX_READ_RESPONSE_BYTES: usize = 64 * 1024;
/// Hard global cache capacity for Phase 2.
/// Dung lượng cache toàn cục cứng của Phase 2.
pub const TOTAL_CACHE_BYTES: usize = 500 * 1024 * 1024;
/// Default monotonic lifetime for cached entries.
/// Thời gian sống monotonic mặc định của entry cache.
pub const DEFAULT_CACHE_TTL: Duration = Duration::from_secs(300);

/// Shared request for reading project source after code search found a location.
/// Request dùng chung để đọc source project sau khi code search tìm được vị trí.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadCodeRequest {
    pub project_id: u64,
    pub path: String,
    pub start_line: Option<u32>,
    pub end_line: Option<u32>,
    pub expected_sha256: Option<String>,
}

/// Bounded source excerpt with current checksum and stale-search evidence.
/// Excerpt source có giới hạn kèm checksum hiện tại và evidence stale từ search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadCodeResponse {
    pub project_id: u64,
    pub path: String,
    pub start_line: u32,
    pub end_line: u32,
    pub total_lines: u32,
    pub sha256: String,
    pub content: String,
    pub truncated: bool,
    pub stale_against_expected: bool,
    pub stale_against_index: bool,
}

/// Project-safe cache key containing normalized relative path and project scope.
/// Key cache an toàn theo project gồm path tương đối chuẩn hóa và project scope.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CodeCacheKey {
    pub project_id: u64,
    pub normalized_relative_path: String,
}

/// Full-file cache entry retained before any excerpt is sliced.
/// Entry cache giữ toàn bộ file trước khi cắt excerpt.
#[derive(Debug, Clone)]
pub struct CodeCacheEntry {
    pub key: CodeCacheKey,
    pub full_content: Arc<[u8]>,
    pub sha256: String,
    pub line_offsets: Arc<[u32]>,
    pub content_bytes: usize,
    pub accounted_bytes: usize,
    last_access_sequence: u64,
    inserted_at: Instant,
    expires_at: Instant,
    source_fingerprint: FileFingerprint,
}

#[derive(Default)]
struct CodeCacheState {
    entries: HashMap<CodeCacheKey, CodeCacheEntry>,
    bytes_used: usize,
    access_sequence: u64,
}

/// Shared bounded in-memory cache owned by one server application state.
/// Cache memory bounded dùng chung, được sở hữu bởi một application state.
pub struct CodeCache {
    capacity_bytes: usize,
    max_single_file_bytes: usize,
    ttl: Duration,
    state: Mutex<CodeCacheState>,
    hits: AtomicU64,
    misses: AtomicU64,
}

impl CodeCache {
    /// Create the production cache with the 500 MiB hard capacity.
    /// Tạo cache production với dung lượng cứng 500 MiB.
    pub fn new() -> Self {
        Self::with_capacity_and_ttl(TOTAL_CACHE_BYTES, MAX_FULL_FILE_BYTES, DEFAULT_CACHE_TTL)
    }

    /// Create a bounded cache with custom limits for deterministic tests.
    /// Tạo cache có giới hạn tùy chọn cho test deterministic.
    pub fn with_capacity(capacity_bytes: usize, max_single_file_bytes: usize) -> Self {
        Self::with_capacity_and_ttl(capacity_bytes, max_single_file_bytes, DEFAULT_CACHE_TTL)
    }

    /// Create a bounded cache with an injectable TTL for deterministic tests.
    /// Tạo cache bounded với TTL có thể inject cho test deterministic.
    pub fn with_capacity_and_ttl(
        capacity_bytes: usize,
        max_single_file_bytes: usize,
        ttl: Duration,
    ) -> Self {
        Self {
            capacity_bytes,
            max_single_file_bytes: max_single_file_bytes.min(capacity_bytes),
            ttl,
            state: Mutex::new(CodeCacheState::default()),
            hits: AtomicU64::new(0),
            misses: AtomicU64::new(0),
        }
    }

    /// Return bounded cache hit/miss counters owned by this cache process.
    /// Trả bộ đếm hit/miss bounded do process sở hữu cache quản lý.
    pub fn stats(&self) -> (u64, u64) {
        (
            self.hits.load(Ordering::Relaxed),
            self.misses.load(Ordering::Relaxed),
        )
    }

    /// Record one cache lookup without exposing file content or paths.
    /// Ghi nhận một lần tra cache mà không lộ nội dung hay path.
    pub fn record_lookup(&self, hit: bool) {
        if hit {
            self.hits.fetch_add(1, Ordering::Relaxed);
        } else {
            self.misses.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Return a snapshot and advance its LRU access sequence.
    /// Trả snapshot và cập nhật thứ tự truy cập LRU.
    pub fn get(&self, key: &CodeCacheKey) -> Option<CodeCacheEntry> {
        let mut state = self.state.lock().expect("code cache mutex poisoned");
        state.access_sequence = state.access_sequence.wrapping_add(1);
        let sequence = state.access_sequence;
        let entry = state.entries.get_mut(key)?;
        entry.last_access_sequence = sequence;
        Some(entry.clone())
    }

    /// Evict one project-scoped key idempotently for watcher delete events.
    /// Evict một key theo project một cách idempotent cho event delete watcher.
    pub fn remove(&self, key: &CodeCacheKey) {
        let mut state = self.state.lock().expect("code cache mutex poisoned");
        if let Some(entry) = state.entries.remove(key) {
            state.bytes_used = state.bytes_used.saturating_sub(entry.accounted_bytes);
        }
    }

    /// Insert a complete file atomically after evicting least-recently-used entries.
    /// Chèn toàn bộ file atomic sau khi loại entry ít dùng nhất theo LRU.
    pub fn insert_with_fingerprint(
        &self,
        key: CodeCacheKey,
        content: Vec<u8>,
        source_fingerprint: FileFingerprint,
    ) -> Result<CodeCacheEntry, CodeReadError> {
        if content.len() > self.max_single_file_bytes {
            return Err(CodeReadError::CacheCapacityExceeded);
        }
        let text = String::from_utf8(content.clone()).map_err(|_| CodeReadError::InvalidUtf8)?;
        let line_offsets = line_offsets(&text);
        let accounted_bytes = content
            .len()
            .saturating_add(line_offsets.len() * std::mem::size_of::<u32>())
            .saturating_add(key.normalized_relative_path.len())
            .saturating_add(std::mem::size_of::<CodeCacheEntry>());
        if accounted_bytes > self.capacity_bytes {
            return Err(CodeReadError::CacheCapacityExceeded);
        }
        let mut state = self.state.lock().expect("code cache mutex poisoned");
        if let Some(previous) = state.entries.remove(&key) {
            state.bytes_used = state.bytes_used.saturating_sub(previous.accounted_bytes);
        }
        while state.bytes_used.saturating_add(accounted_bytes) > self.capacity_bytes {
            let Some(oldest) = state
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_access_sequence)
                .map(|(key, _)| key.clone())
            else {
                return Err(CodeReadError::CacheCapacityExceeded);
            };
            if let Some(evicted) = state.entries.remove(&oldest) {
                state.bytes_used = state.bytes_used.saturating_sub(evicted.accounted_bytes);
            }
        }
        state.access_sequence = state.access_sequence.wrapping_add(1);
        let entry = CodeCacheEntry {
            key: key.clone(),
            full_content: Arc::from(content.into_boxed_slice()),
            sha256: checksum::calculate(&text.as_bytes()),
            line_offsets: Arc::from(line_offsets.into_boxed_slice()),
            content_bytes: text.len(),
            accounted_bytes,
            last_access_sequence: state.access_sequence,
            inserted_at: Instant::now(),
            expires_at: Instant::now() + self.ttl,
            source_fingerprint,
        };
        state.bytes_used = state.bytes_used.saturating_add(accounted_bytes);
        state.entries.insert(key, entry.clone());
        Ok(entry)
    }

    /// Insert content with neutral metadata for deterministic cache unit tests.
    /// Chèn content với metadata trung tính cho unit test cache deterministic.
    pub fn insert(
        &self,
        key: CodeCacheKey,
        content: Vec<u8>,
    ) -> Result<CodeCacheEntry, CodeReadError> {
        self.insert_with_fingerprint(
            key,
            content,
            FileFingerprint {
                size: 0,
                modified_at: None,
            },
        )
    }

    /// Evict expired entries in a bounded synchronous sweep.
    /// Evict entry hết hạn trong một lần sweep đồng bộ có giới hạn.
    pub fn sweep_expired(&self, limit: usize) -> usize {
        let now = Instant::now();
        let mut state = self.state.lock().expect("code cache mutex poisoned");
        let keys = state
            .entries
            .iter()
            .filter(|(_, entry)| entry.expires_at <= now)
            .take(limit)
            .map(|(key, _)| key.clone())
            .collect::<Vec<_>>();
        let mut removed = 0;
        for key in keys {
            if let Some(entry) = state.entries.remove(&key) {
                state.bytes_used = state.bytes_used.saturating_sub(entry.accounted_bytes);
                removed += 1;
            }
        }
        removed
    }

    /// Report bytes currently owned by cache entries.
    /// Trả số byte hiện cache đang sở hữu.
    pub fn bytes_used(&self) -> usize {
        self.state
            .lock()
            .expect("code cache mutex poisoned")
            .bytes_used
    }

    /// Report the number of cached full-file entries.
    /// Trả số entry full-file đang nằm trong cache.
    pub fn len(&self) -> usize {
        self.state
            .lock()
            .expect("code cache mutex poisoned")
            .entries
            .len()
    }
}

/// Errors returned by the shared code-read domain.
/// Lỗi được trả về bởi domain code-read dùng chung.
#[derive(Debug)]
pub enum CodeReadError {
    FileService(FileServiceError),
    InvalidLineRange,
    InvalidChecksum,
    InvalidUtf8,
    ExcludedPath,
    CacheCapacityExceeded,
    IndexFileNotFound,
    SymbolNotFound,
    AmbiguousSymbol {
        candidates: Vec<String>,
    },
    StaleIndex {
        indexed_sha256: String,
        current_sha256: String,
    },
    StagedFileUnindexed,
}

impl std::fmt::Display for CodeReadError {
    /// Format code-read errors without exposing roots, source, or credentials.
    /// Định dạng lỗi code-read mà không làm lộ root, source hoặc credential.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::FileService(error) => write!(formatter, "FileService error: {error}"),
            Self::InvalidLineRange => write!(formatter, "Invalid code line range"),
            Self::InvalidChecksum => write!(formatter, "Invalid SHA-256 checksum"),
            Self::InvalidUtf8 => write!(formatter, "Unsupported non-UTF-8 source file"),
            Self::ExcludedPath => write!(formatter, "Project file is excluded from reading"),
            Self::CacheCapacityExceeded => write!(formatter, "Code cache capacity exceeded"),
            Self::IndexFileNotFound => write!(formatter, "Code index file not found"),
            Self::SymbolNotFound => write!(formatter, "Indexed symbol not found in file"),
            Self::AmbiguousSymbol { .. } => write!(formatter, "Symbol name is ambiguous in file"),
            Self::StaleIndex { .. } => write!(formatter, "Code index is stale"),
            Self::StagedFileUnindexed => {
                write!(formatter, "Staged file has no committed symbol index")
            }
        }
    }
}

/// Read source with staged overlay precedence while preserving cache isolation.
/// Đọc source với overlay staged ưu tiên nhưng vẫn giữ cách ly CodeCache.
/// Staged bytes are read from an immutable snapshot and never inserted into cache.
/// Byte staged được đọc từ snapshot bất biến và tuyệt đối không chèn vào cache.
pub async fn read_with_overlay(
    files: &FileService,
    cache: &CodeCache,
    overlay: &dyn EditOverlaySource,
    project_id: u64,
    workspace_id: Option<&str>,
    request: ReadCodeRequest,
) -> Result<ReadCodeResponse, CodeReadError> {
    if request.project_id != project_id {
        return Err(CodeReadError::ExcludedPath);
    }
    let path = normalize_path(&request.path)?;
    if files.path_matches_exclude(project_id, &path).await? {
        return Err(CodeReadError::ExcludedPath);
    }
    let snapshot = overlay.snapshot(project_id, workspace_id);
    if workspace_id.is_some() && snapshot.workspace_id.as_deref() != workspace_id {
        return Err(CodeReadError::ExcludedPath);
    }
    if let Some(entry) = snapshot.entries.get(&path) {
        match entry {
            StagedEntry::Deleted { .. } => {
                return Err(CodeReadError::FileService(FileServiceError::FileNotFound));
            }
            StagedEntry::Modified {
                content,
                staged_sha256,
                ..
            }
            | StagedEntry::Created {
                content,
                staged_sha256,
            } => {
                if request
                    .expected_sha256
                    .as_deref()
                    .is_some_and(|expected| expected != staged_sha256)
                {
                    return Err(CodeReadError::StaleIndex {
                        indexed_sha256: request.expected_sha256.clone().unwrap_or_default(),
                        current_sha256: staged_sha256.clone(),
                    });
                }
                let text =
                    String::from_utf8(content.to_vec()).map_err(|_| CodeReadError::InvalidUtf8)?;
                return response_from_text(
                    project_id,
                    path,
                    staged_sha256.clone(),
                    text,
                    request.start_line,
                    request.end_line,
                    false,
                );
            }
        }
    }
    read_with_cache(files, cache, request).await
}

/// Build a bounded read response from exact UTF-8 bytes without touching CodeCache.
/// Dựng response đọc bounded từ byte UTF-8 chính xác mà không chạm CodeCache.
fn response_from_text(
    project_id: u64,
    path: String,
    sha256: String,
    content: String,
    start_line: Option<u32>,
    end_line: Option<u32>,
    stale_against_index: bool,
) -> Result<ReadCodeResponse, CodeReadError> {
    let lines = split_lines(&content);
    let total_lines = lines.len() as u32;
    let (start_line, end_line, mut truncated) = resolve_range(start_line, end_line, total_lines)?;
    let selected = if total_lines == 0 {
        String::new()
    } else {
        lines[(start_line - 1) as usize..end_line as usize].concat()
    };
    let excerpt = truncate_utf8(&selected, MAX_READ_RESPONSE_BYTES, &mut truncated);
    Ok(ReadCodeResponse {
        project_id,
        path,
        start_line,
        end_line,
        total_lines,
        sha256,
        content: excerpt,
        truncated,
        stale_against_expected: false,
        stale_against_index,
    })
}

impl std::error::Error for CodeReadError {}

impl From<FileServiceError> for CodeReadError {
    /// Preserve the FileService safety boundary in the shared domain error.
    /// Giữ boundary an toàn FileService trong lỗi domain dùng chung.
    fn from(error: FileServiceError) -> Self {
        Self::FileService(error)
    }
}

/// Read a bounded, one-based inclusive source excerpt through FileService only.
/// Đọc excerpt source bounded, dòng inclusive bắt đầu từ 1, chỉ qua FileService.
pub async fn read(
    files: &FileService,
    request: ReadCodeRequest,
) -> Result<ReadCodeResponse, CodeReadError> {
    read_with_cache(files, &CodeCache::new(), request).await
}

/// Read source through a caller-owned shared cache and preserve Phase 1 semantics.
/// Đọc source qua cache dùng chung do caller sở hữu và giữ semantics Phase 1.
pub async fn read_with_cache(
    files: &FileService,
    cache: &CodeCache,
    request: ReadCodeRequest,
) -> Result<ReadCodeResponse, CodeReadError> {
    let _read_guard = files.workspace_read_guard(request.project_id).await?;
    let path = normalize_path(&request.path)?;
    if files
        .path_matches_exclude(request.project_id, &path)
        .await?
    {
        return Err(CodeReadError::ExcludedPath);
    }
    if let Some(expected) = request.expected_sha256.as_deref() {
        validate_checksum(expected)?;
    }
    let key = CodeCacheKey {
        project_id: request.project_id,
        normalized_relative_path: path.clone(),
    };
    let entry = if let Some(entry) = cache.get(&key) {
        cache.record_lookup(true);
        let fingerprint = files.file_fingerprint(request.project_id, &path).await?;
        if entry.expires_at > Instant::now()
            && (entry.source_fingerprint.size == 0 || entry.source_fingerprint == fingerprint)
        {
            entry
        } else {
            let bytes = files
                .read_file_bounded(request.project_id, &path, MAX_FULL_FILE_BYTES)
                .await?;
            cache.insert_with_fingerprint(key, bytes, fingerprint)?
        }
    } else {
        cache.record_lookup(false);
        let fingerprint = files.file_fingerprint(request.project_id, &path).await?;
        let bytes = files
            .read_file_bounded(request.project_id, &path, MAX_FULL_FILE_BYTES)
            .await?;
        cache.insert_with_fingerprint(key, bytes, fingerprint)?
    };
    let content =
        String::from_utf8(entry.full_content.to_vec()).map_err(|_| CodeReadError::InvalidUtf8)?;
    let actual_checksum = entry.sha256.clone();
    let stale_against_expected = request
        .expected_sha256
        .as_deref()
        .is_some_and(|expected| expected != actual_checksum);
    let lines = split_lines(&content);
    let total_lines = lines.len() as u32;
    let (start_line, end_line, mut truncated) =
        resolve_range(request.start_line, request.end_line, total_lines)?;
    let selected = if total_lines == 0 {
        String::new()
    } else {
        lines[(start_line - 1) as usize..end_line as usize].concat()
    };
    let excerpt = truncate_utf8(&selected, MAX_READ_RESPONSE_BYTES, &mut truncated);
    Ok(ReadCodeResponse {
        project_id: request.project_id,
        path,
        start_line,
        end_line,
        total_lines,
        sha256: actual_checksum,
        content: excerpt,
        truncated,
        stale_against_expected,
        stale_against_index: false,
    })
}

/// Read source only when the current FileService checksum matches Code Index.
/// Chỉ đọc source khi checksum FileService hiện tại khớp Code Index.
/// This strict path never returns stale indexed content as a successful result.
/// Đường strict không bao giờ trả content có index stale như kết quả thành công.
pub async fn read_indexed_with_cache(
    files: &FileService,
    cache: &CodeCache,
    request: ReadCodeRequest,
) -> Result<ReadCodeResponse, CodeReadError> {
    let path = normalize_path(&request.path)?;
    let indexed = files
        .indexed_checksum(request.project_id, &path)
        .await?
        .ok_or(CodeReadError::IndexFileNotFound)?;
    let response = read_with_cache(files, cache, ReadCodeRequest { path, ..request }).await?;
    if indexed != response.sha256 {
        return Err(CodeReadError::StaleIndex {
            indexed_sha256: indexed,
            current_sha256: response.sha256,
        });
    }
    Ok(ReadCodeResponse {
        stale_against_index: false,
        ..response
    })
}

/// Read one indexed symbol in a bound file by symbol name or symbol_key.
/// Đọc một symbol đã index trong file thuộc project theo tên symbol hoặc symbol_key.
/// ForgeRust resolves internal start/end lines from `code_index_symbols` and verifies
/// the indexed file checksum before returning source.
/// ForgeRust tự tra dòng start/end nội bộ từ `code_index_symbols` và xác minh
/// checksum file đã index trước khi trả source.
pub async fn read_indexed_symbol_with_cache(
    files: &FileService,
    cache: &CodeCache,
    project_id: u64,
    path: &str,
    symbol: &str,
    expected_sha256: Option<String>,
) -> Result<ReadCodeResponse, CodeReadError> {
    let _read_guard = files.workspace_read_guard(project_id).await?;
    let normalized_path = normalize_path(path)?;
    let symbol = symbol.trim();
    if symbol.is_empty() || symbol.len() > 256 {
        return Err(CodeReadError::SymbolNotFound);
    }
    let indexed = files
        .indexed_checksum(project_id, &normalized_path)
        .await?
        .ok_or(CodeReadError::IndexFileNotFound)?;
    let matches = files
        .indexed_symbol_spans(project_id, &normalized_path, symbol)
        .await?;
    let selected = if let Some(exact) = matches.iter().find(|(key, _, _, _)| key == symbol) {
        exact
    } else {
        match matches.as_slice() {
            [] => return Err(CodeReadError::SymbolNotFound),
            [single] => single,
            many => {
                return Err(CodeReadError::AmbiguousSymbol {
                    candidates: many.iter().map(|(key, _, _, _)| key.clone()).collect(),
                });
            }
        }
    };
    let response = read_with_cache(
        files,
        cache,
        ReadCodeRequest {
            project_id,
            path: normalized_path,
            start_line: Some(selected.2),
            end_line: Some(selected.3),
            expected_sha256,
        },
    )
    .await?;
    if indexed != response.sha256 {
        return Err(CodeReadError::StaleIndex {
            indexed_sha256: indexed,
            current_sha256: response.sha256,
        });
    }
    Ok(ReadCodeResponse {
        stale_against_index: false,
        ..response
    })
}

/// Build bounded line-start metadata for a complete cached UTF-8 file.
/// Tạo metadata vị trí bắt đầu dòng bounded cho file UTF-8 đã cache đầy đủ.
fn line_offsets(content: &str) -> Vec<u32> {
    let mut offsets = vec![0];
    for (index, byte) in content.bytes().enumerate() {
        if byte == b'\n' && index + 1 < content.len() {
            offsets.push((index + 1) as u32);
        }
    }
    offsets
}

/// Normalize a project-relative path without resolving it outside FileService.
/// Chuẩn hóa path tương đối của project mà không resolve vượt boundary FileService.
fn normalize_path(path: &str) -> Result<String, CodeReadError> {
    let normalized = crate::modules::files::path_policy::normalize_relative_path(path)?;
    if normalized.is_empty()
        || normalized.len() > 512
        || crate::modules::files::path_policy::is_denied_path(&normalized)
    {
        return Err(CodeReadError::ExcludedPath);
    }
    Ok(normalized)
}

/// Validate the canonical checksum format before comparing file revisions.
/// Kiểm tra format checksum chuẩn trước khi so sánh revision file.
fn validate_checksum(value: &str) -> Result<(), CodeReadError> {
    let hex = value
        .strip_prefix("sha256:")
        .ok_or(CodeReadError::InvalidChecksum)?;
    if hex.len() != 64 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(CodeReadError::InvalidChecksum);
    }
    Ok(())
}

/// Split source while preserving each line's original newline bytes.
/// Tách source nhưng giữ nguyên byte newline gốc của từng dòng.
fn split_lines(content: &str) -> Vec<&str> {
    if content.is_empty() {
        Vec::new()
    } else {
        content.split_inclusive('\n').collect()
    }
}

/// Resolve and bound a one-based inclusive line range.
/// Xác định và giới hạn range dòng inclusive bắt đầu từ 1.
fn resolve_range(
    requested_start: Option<u32>,
    requested_end: Option<u32>,
    total_lines: u32,
) -> Result<(u32, u32, bool), CodeReadError> {
    let start = requested_start.unwrap_or(1);
    let requested_end = requested_end.unwrap_or_else(|| start.saturating_add(MAX_READ_LINES - 1));
    if start == 0 || requested_end == 0 || requested_end < start {
        return Err(CodeReadError::InvalidLineRange);
    }
    if total_lines == 0 {
        if start != 1 {
            return Err(CodeReadError::InvalidLineRange);
        }
        return Ok((1, 1, false));
    }
    if start > total_lines {
        return Err(CodeReadError::InvalidLineRange);
    }
    let mut truncated = requested_end > total_lines || requested_end - start + 1 > MAX_READ_LINES;
    let end = requested_end
        .min(total_lines)
        .min(start.saturating_add(MAX_READ_LINES - 1));
    if end < requested_end {
        truncated = true;
    }
    Ok((start, end, truncated))
}

/// Truncate only at a UTF-8 boundary and mark the response as bounded.
/// Cắt tại boundary UTF-8 và đánh dấu response bị giới hạn.
fn truncate_utf8(content: &str, max_bytes: usize, truncated: &mut bool) -> String {
    if content.len() <= max_bytes {
        return content.to_owned();
    }
    *truncated = true;
    let mut end = max_bytes;
    while !content.is_char_boundary(end) {
        end -= 1;
    }
    content[..end].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verify line ranges reject invalid input and clamp bounded output.
    /// Kiểm tra range dòng từ chối input sai và clamp output bounded.
    #[test]
    fn line_range_validation() {
        assert!(resolve_range(Some(0), Some(1), 2).is_err());
        assert!(resolve_range(Some(2), Some(1), 2).is_err());
        assert_eq!(resolve_range(Some(2), Some(9), 3).unwrap(), (2, 3, true));
    }

    /// Verify UTF-8 truncation never splits a multibyte code point.
    /// Kiểm tra cắt UTF-8 không bao giờ chia đôi code point nhiều byte.
    #[test]
    fn utf8_truncation_is_safe() {
        let mut truncated = false;
        let value = truncate_utf8("éé", 3, &mut truncated);
        assert_eq!(value, "é");
        assert!(truncated);
    }

    /// Verify source line splitting preserves a final unterminated line.
    /// Kiểm tra tách dòng giữ lại dòng cuối không có newline.
    #[test]
    fn line_split_preserves_unterminated_final_line() {
        assert_eq!(split_lines("one\ntwo"), vec!["one\n", "two"]);
        assert_eq!(split_lines(""), Vec::<&str>::new());
    }

    /// Verify expected checksum validation accepts only canonical SHA-256 values.
    /// Kiểm tra validation checksum chỉ nhận giá trị SHA-256 chuẩn.
    #[test]
    fn checksum_validation_is_bounded() {
        assert!(validate_checksum(&format!("sha256:{}", "a".repeat(64))).is_ok());
        assert!(validate_checksum("sha256:short").is_err());
        assert!(validate_checksum("md5:00000000000000000000000000000000").is_err());
    }

    /// Verify project/path keys isolate entries and retain complete content.
    /// Kiểm tra key project/path cách ly entry và giữ toàn bộ content.
    #[test]
    fn cache_is_project_scoped_and_full_file_based() {
        let cache = CodeCache::with_capacity(1024, 512);
        let first = CodeCacheKey {
            project_id: 1,
            normalized_relative_path: "src/lib.rs".into(),
        };
        let second = CodeCacheKey {
            project_id: 2,
            normalized_relative_path: "src/lib.rs".into(),
        };
        cache.insert(first.clone(), b"one\ntwo\n".to_vec()).unwrap();
        cache.insert(second.clone(), b"other\n".to_vec()).unwrap();
        assert_eq!(&*cache.get(&first).unwrap().full_content, b"one\ntwo\n");
        assert_eq!(&*cache.get(&second).unwrap().full_content, b"other\n");
    }

    /// Verify bounded insertion evicts least-recently-used entries.
    /// Kiểm tra insert bounded loại entry ít dùng nhất theo LRU.
    #[test]
    fn cache_evicts_lru_and_rejects_oversized_entry() {
        let cache = CodeCache::with_capacity(320, 100);
        let a = CodeCacheKey {
            project_id: 1,
            normalized_relative_path: "a".into(),
        };
        let b = CodeCacheKey {
            project_id: 1,
            normalized_relative_path: "b".into(),
        };
        cache.insert(a.clone(), vec![b'a'; 60]).unwrap();
        cache.insert(b.clone(), vec![b'b'; 60]).unwrap();
        assert!(cache.get(&a).is_none());
        assert!(cache.bytes_used() <= 320);
        assert!(matches!(
            cache.insert(
                CodeCacheKey {
                    project_id: 1,
                    normalized_relative_path: "large".into()
                },
                vec![b'x'; 101]
            ),
            Err(CodeReadError::CacheCapacityExceeded)
        ));
    }

    /// Verify replacement subtracts old accounting before adding the new entry.
    /// Kiểm tra replace trừ accounting cũ trước khi cộng entry mới.
    #[test]
    fn cache_replace_keeps_accounting_consistent() {
        let cache = CodeCache::with_capacity(1024, 512);
        let key = CodeCacheKey {
            project_id: 1,
            normalized_relative_path: "src/lib.rs".into(),
        };
        let first = cache.insert(key.clone(), b"first\n".to_vec()).unwrap();
        let second = cache
            .insert(key.clone(), b"second content\n".to_vec())
            .unwrap();
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.bytes_used(), second.accounted_bytes);
        assert_ne!(first.accounted_bytes, 0);
        assert_eq!(&*cache.get(&key).unwrap().full_content, b"second content\n");
    }

    /// Verify empty files remain valid complete cache entries.
    /// Kiểm tra file rỗng vẫn là entry cache đầy đủ hợp lệ.
    #[test]
    fn cache_retains_empty_file() {
        let cache = CodeCache::with_capacity(1024, 512);
        let key = CodeCacheKey {
            project_id: 1,
            normalized_relative_path: "empty.rs".into(),
        };
        let entry = cache.insert(key.clone(), Vec::new()).unwrap();
        assert!(entry.full_content.is_empty());
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.get(&key).unwrap().sha256, checksum::calculate(b""));
    }

    /// Verify an Arc snapshot stays readable after its cache entry is evicted.
    /// Kiểm tra snapshot Arc vẫn đọc được sau khi entry bị eviction.
    #[test]
    fn cache_snapshot_survives_eviction() {
        let cache = CodeCache::with_capacity(320, 100);
        let first = CodeCacheKey {
            project_id: 1,
            normalized_relative_path: "a".into(),
        };
        let second = CodeCacheKey {
            project_id: 1,
            normalized_relative_path: "b".into(),
        };
        let snapshot = cache
            .insert(first, b"snapshot\n".to_vec())
            .unwrap()
            .full_content;
        cache.insert(second, vec![b'x'; 80]).unwrap();
        assert_eq!(&*snapshot, b"snapshot\n");
    }
}
