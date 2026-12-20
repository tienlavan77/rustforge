//! Shared filesystem service for every ForgeRust project.
//! Filesystem service dùng chung cho mọi project ForgeRust.

use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use sqlx::MySqlPool;
use uuid::Uuid;

use super::{
    checksum,
    error::FileServiceError,
    excerpt,
    model::{
        ExcerptPattern, FileContent, FileFingerprint, FileMetadata, FileWriteResult, SearchScope,
    },
    path_policy,
};

/// Normalize bare assignment padding without changing quoted or multiline values.
/// Chuẩn hóa khoảng trắng cuối assignment không quote, giữ nguyên giá trị quote/multiline.
fn parse_control_plane_env(bytes: &[u8]) -> io::Result<std::collections::HashMap<String, String>> {
    let content = std::str::from_utf8(bytes).map_err(|_| {
        io::Error::new(io::ErrorKind::InvalidData, "ForgeRust config must be UTF-8")
    })?;
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    // Preserve all valid dotenv syntax, including meaningful whitespace in multiline strings.
    // Giữ nguyên dotenv hợp lệ, kể cả khoảng trắng có ý nghĩa trong chuỗi nhiều dòng.
    let original: Result<std::collections::HashMap<_, _>, _> =
        dotenvy::from_read_iter(content.as_bytes()).collect();
    if original.is_ok() {
        let mut values = std::collections::HashMap::new();
        for entry in dotenvy::from_read_iter(content.as_bytes()) {
            let (key, value) = entry.map_err(|_| io::Error::other("dotenv parse changed"))?;
            values.entry(key).or_insert(value);
        }
        return Ok(values);
    }
    let mut normalized = String::with_capacity(content.len());
    for line in content.split_inclusive('\n') {
        // Only standalone, unquoted assignments are eligible; never rewrite secret contents.
        // Chỉ áp dụng assignment độc lập không quote; không sửa nội dung secret.
        let bare = line.split_once('=').is_some_and(|(key, value)| {
            let key = key.trim().strip_prefix("export ").unwrap_or(key.trim());
            !key.is_empty()
                && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                && !value.contains(['\'', '"', '\\'])
        });
        if bare {
            normalized.push_str(line.trim_end_matches([' ', '\t', '\r', '\n']));
            if line.ends_with('\n') {
                normalized.push('\n');
            }
        } else {
            normalized.push_str(line);
        }
    }
    let mut values = std::collections::HashMap::new();
    for entry in dotenvy::from_read_iter(normalized.as_bytes()) {
        let (key, value) = entry.map_err(|error| {
            let detail = match error {
                dotenvy::Error::LineParse(line, column) => {
                    let position = normalized.lines().position(|candidate| candidate == line.trim_end_matches('\n'))
                        .map(|index| index + 1);
                    match position {
                        Some(line) => format!(" at line {line}, column {column}"),
                        None => format!(" at column {column}"),
                    }
                }
                _ => String::new(),
            };
            io::Error::new(io::ErrorKind::InvalidData,
                format!("Invalid ForgeRust dotenv syntax{detail} (value redacted); use KEY=value or KEY=\"quoted value\""))
        })?;
        values.entry(key).or_insert(value);
    }
    Ok(values)
}

#[cfg(test)]
mod control_plane_dotenv_tests {
    use super::*;

    /// Keep padded bare values, quoted whitespace, CRLF, BOM and first-key precedence stable.
    /// Giữ giá trị không quote có padding, khoảng trắng quote, CRLF, BOM và ưu tiên key đầu.
    #[test]
    fn control_plane_dotenv_normalization() {
        let values = parse_control_plane_env(
            b"\xef\xbb\xbfTOKEN=abc.def.signature \t\r\nQUOTED=\"  keep  \"\r\nTOKEN=second\r\n",
        )
        .unwrap();
        assert_eq!(values["TOKEN"], "abc.def.signature");
        assert_eq!(values["QUOTED"], "  keep  ");
        let values = parse_control_plane_env(b"TEXT=\"first\nKEY=value  \nlast\"\n").unwrap();
        assert_eq!(values["TEXT"], "first\nKEY=value  \nlast");
    }

    /// Report location without returning any part of an invalid secret value.
    /// Báo vị trí nhưng không trả bất kỳ phần nào của giá trị secret lỗi.
    #[test]
    fn control_plane_dotenv_redacts_errors() {
        let error = parse_control_plane_env(b"GOOD=ok\nTOKEN=secret value\n")
            .unwrap_err()
            .to_string();
        assert!(error.contains("column"));
        assert!(!error.contains("secret"));
        assert!(!error.contains("TOKEN="));
        assert!(parse_control_plane_env(&[0xff]).is_err());
    }
}

/// Shared service that confines all file operations to a project's root path.
/// Service dùng chung giới hạn mọi thao tác file trong root của project.
#[derive(Clone)]
pub struct FileService {
    pool: MySqlPool,
}

impl FileService {
    /// Read only an operator-selected bootstrap dotenv file without a project or database pool.
    /// Chỉ đọc file dotenv bootstrap do operator chọn, không cần project hoặc pool database.
    /// This trusted bootstrap boundary is crate-private and is never exposed to project clients.
    /// Boundary bootstrap tin cậy này chỉ dùng trong crate, không được expose cho client project.
    pub(crate) fn read_control_plane_env(
        path: &Path,
    ) -> io::Result<std::collections::HashMap<String, String>> {
        let mut bytes = Vec::new();
        File::open(path)?.take(65_537).read_to_end(&mut bytes)?;
        if bytes.len() > 65_536 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "ForgeRust config exceeds 64 KiB",
            ));
        }
        parse_control_plane_env(&bytes)
    }

    /// Create a FileService backed by the project database pool.
    /// Tạo FileService dùng database pool để tra cứu project.
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    /// Resolve a project-scoped search root and optional relative target through FileService.
    /// Resolve root tìm kiếm theo project và target tương đối qua FileService.
    pub async fn resolve_search_scope(
        &self,
        project_id: u64,
        relative_path: Option<&str>,
    ) -> Result<SearchScope, FileServiceError> {
        let root = self.root(project_id).await?;
        let relative_path = relative_path.map(str::to_owned);
        tokio::task::spawn_blocking(move || Self::search_scope_at(&root, relative_path.as_deref()))
            .await
            .map_err(|error| FileServiceError::Filesystem(io::Error::other(error)))?
    }

    /// Look up the indexed checksum for one exact project-relative file path.
    /// Tra checksum đã index của một path tương đối chính xác trong project.
    /// The project scope and binary path comparison prevent cross-project reads.
    /// Project scope và so sánh path nhị phân ngăn việc đọc chéo project.
    pub async fn indexed_checksum(
        &self,
        project_id: u64,
        relative_path: &str,
    ) -> Result<Option<String>, FileServiceError> {
        sqlx::query_scalar(
            "SELECT sha256 FROM code_index_files WHERE project_id=? AND BINARY path=? LIMIT 1",
        )
        .bind(project_id)
        .bind(relative_path)
        .fetch_optional(&self.pool)
        .await
        .map_err(FileServiceError::from)
    }

    /// Look up indexed symbol spans in one exact project-relative file by name or symbol key.
    /// Tra khoảng dòng symbol đã index trong một file chính xác của project theo tên hoặc symbol key.
    /// Preserves project scope and returns deterministic candidates for ambiguity checks.
    /// Giữ nguyên project scope và trả candidate deterministic để kiểm tra mơ hồ.
    pub async fn indexed_symbol_spans(
        &self,
        project_id: u64,
        relative_path: &str,
        symbol: &str,
    ) -> Result<Vec<(String, String, u32, u32)>, FileServiceError> {
        sqlx::query_as(
            "SELECT s.symbol_key, s.name, s.start_line, s.end_line \
             FROM code_index_symbols s \
             JOIN code_index_files f ON f.id = s.file_id AND f.project_id = s.project_id \
             WHERE f.project_id = ? AND BINARY f.path = ? AND (s.symbol_key = ? OR s.name = ?) \
             ORDER BY (s.symbol_key = ?) DESC, s.start_line ASC, s.end_line ASC, s.symbol_key ASC \
             LIMIT 10",
        )
        .bind(project_id)
        .bind(relative_path)
        .bind(symbol)
        .bind(symbol)
        .bind(symbol)
        .fetch_all(&self.pool)
        .await
        .map_err(FileServiceError::from)
    }

    /// Resolve a bounded batch of exact project/path/line matches against fresh file checksums.
    /// Resolve batch match project/path/line chính xác với checksum file hiện hành.
    /// Ambiguous equal spans and stale index files remain unresolved; nested spans prefer the smallest.
    /// Span bằng nhau mơ hồ và index cũ không được resolve; span lồng nhau ưu tiên nhỏ nhất.
    pub async fn indexed_symbols_for_matches(
        &self,
        project_id: u64,
        matches: &[(String, u64)],
    ) -> Result<std::collections::HashMap<(String, u64), (String, String)>, FileServiceError> {
        let mut result = std::collections::HashMap::new();
        if matches.is_empty() || matches.len() > 50 {
            return Ok(result);
        }
        let mut query = sqlx::QueryBuilder::<sqlx::MySql>::new(
            "SELECT f.path,f.sha256,s.symbol_key,s.start_line,s.end_line FROM code_index_symbols s JOIN code_index_files f ON f.id=s.file_id AND f.project_id=s.project_id WHERE f.project_id=",
        );
        query.push_bind(project_id).push(" AND (");
        for (i, (path, line)) in matches.iter().enumerate() {
            if i > 0 {
                query.push(" OR ");
            }
            query
                .push("(BINARY f.path=")
                .push_bind(path)
                .push(" AND s.start_line<=")
                .push_bind(*line)
                .push(" AND s.end_line>=")
                .push_bind(*line)
                .push(")");
        }
        query.push(") ORDER BY f.path,s.start_line,s.end_line,s.symbol_key LIMIT 5001");
        let rows: Vec<(String, String, String, u32, u32)> =
            query.build_query_as().fetch_all(&self.pool).await?;
        if rows.len() > 5000 {
            return Ok(result);
        }
        let mut current = std::collections::HashMap::new();
        for (path, _) in matches {
            if !current.contains_key(path) {
                let scope = self.resolve_search_scope(project_id, Some(path)).await?;
                if let Some(bytes) = Self::read_search_file(&scope, path, 10 * 1024 * 1024)? {
                    current.insert(path.clone(), checksum::calculate(&bytes));
                }
            }
        }
        for (path, line) in matches {
            let mut candidates: Vec<_> = rows
                .iter()
                .filter(|(p, sha, _, start, end)| {
                    p == path
                        && current.get(path) == Some(sha)
                        && *start > 0
                        && *end >= *start
                        && *line >= *start as u64
                        && *line <= *end as u64
                })
                .collect();
            candidates.sort_by_key(|(_, _, _, start, end)| end - start);
            if let Some(first) = candidates.first() {
                if candidates
                    .get(1)
                    .is_some_and(|second| second.4 - second.3 == first.4 - first.3)
                {
                    continue;
                }
                result.insert((path.clone(), *line), (first.2.clone(), first.1.clone()));
            }
        }
        Ok(result)
    }

    /// Create the configured project root for a new project fixture or project lifecycle.
    /// Tạo root project đã cấu hình cho fixture mới hoặc vòng đời project.
    pub async fn create_project_root(&self, project_id: u64) -> Result<PathBuf, FileServiceError> {
        let root = self.root(project_id).await?;
        fs::create_dir_all(&root)?;
        Ok(root)
    }

    /// Remove an empty or disposable project root through the filesystem boundary.
    /// Xóa root project disposable qua boundary filesystem dùng chung.
    pub async fn remove_project_root(&self, project_id: u64) -> Result<(), FileServiceError> {
        let root = self.root(project_id).await?;
        if root.exists() {
            fs::remove_dir_all(root)?;
        }
        Ok(())
    }

    /// Read a project file and return its SHA-256 checksum.
    /// Đọc file project và trả về checksum SHA-256.
    pub async fn read_file(
        &self,
        project_id: u64,
        relative_path: &str,
    ) -> Result<FileContent, FileServiceError> {
        let root = self.root(project_id).await?;
        let _guard = Self::workspace_read_guard_at(&root, project_id)?;
        let path = path_policy::resolve(&root, relative_path)?;
        let content = fs::read(&path)?;
        Ok(FileContent {
            path: relative_path.to_string(),
            checksum: checksum::calculate(&content),
            content,
        })
    }

    /// Read bounded no-follow source bytes under the journal gate; reject canonical aliases and fingerprint races.
    /// Đọc source bounded no-follow dưới journal gate; từ chối alias canonical và race fingerprint.
    pub async fn read_source_snapshot(
        &self,
        project_id: u64,
        relative_path: &str,
        max_bytes: usize,
    ) -> Result<Vec<u8>, FileServiceError> {
        let _guard = self.workspace_read_guard(project_id).await?;
        let scope = self
            .resolve_search_scope(project_id, Some(relative_path))
            .await?;
        if scope.normalized_prefix.as_deref() != Some(relative_path) {
            return Err(FileServiceError::SymlinkOutsideProjectRoot);
        }
        let before = self.file_fingerprint(project_id, relative_path).await?;
        let content = Self::read_search_file(&scope, relative_path, max_bytes)?
            .ok_or(FileServiceError::ReadLimitExceeded)?;
        let after = self.file_fingerprint(project_id, relative_path).await?;
        if before != after {
            return Err(FileServiceError::WorkspaceBusy);
        }
        Ok(content)
    }

    /// Inspect a no-follow source with bounded I/O and check its fingerprint after the read.
    /// Đọc source no-follow với I/O giới hạn và kiểm tra fingerprint sau khi đọc.
    pub(crate) async fn inspect_source_snapshot<T: Send + 'static>(
        &self,
        project_id: u64,
        relative_path: &str,
        max_bytes: usize,
        inspect: impl FnOnce(&mut dyn Read) -> T + Send + 'static,
    ) -> Result<T, FileServiceError> {
        let guard = self.workspace_read_guard(project_id).await?;
        let scope = self
            .resolve_search_scope(project_id, Some(relative_path))
            .await?;
        if scope.normalized_prefix.as_deref() != Some(relative_path) {
            return Err(FileServiceError::SymlinkOutsideProjectRoot);
        }
        let before = self.file_fingerprint(project_id, relative_path).await?;
        let path = relative_path.to_owned();
        let (result, _guard) = tokio::task::spawn_blocking(move || {
            let file = Self::open_search_file(&scope, &path, max_bytes)?
                .ok_or(FileServiceError::ReadLimitExceeded)?;
            let result = inspect(&mut file.take((max_bytes as u64).saturating_add(1)));
            Ok::<_, FileServiceError>((result, guard))
        })
        .await
        .map_err(|error| FileServiceError::Filesystem(io::Error::other(error)))??;
        if before != self.file_fingerprint(project_id, relative_path).await? {
            return Err(FileServiceError::WorkspaceBusy);
        }
        Ok(result)
    }

    /// Read a bounded file using the legacy project read contract.
    /// Đọc file bounded theo contract đọc project hiện hành.
    pub async fn read_file_bounded(
        &self,
        project_id: u64,
        relative_path: &str,
        max_bytes: usize,
    ) -> Result<Vec<u8>, FileServiceError> {
        let root = self.root(project_id).await?;
        let _guard = Self::workspace_read_guard_at(&root, project_id)?;
        let path = path_policy::resolve(&root, relative_path)?;
        if !fs::metadata(&path)?.is_file() {
            return Err(FileServiceError::InvalidRelativePath(
                relative_path.to_owned(),
            ));
        }
        let mut content = Vec::new();
        File::open(path)?
            .take((max_bytes as u64).saturating_add(1))
            .read_to_end(&mut content)?;
        if content.len() > max_bytes {
            return Err(FileServiceError::ReadLimitExceeded);
        }
        Ok(content)
    }

    /// Read project-scoped file metadata through the root policy boundary.
    /// Đọc metadata file theo project qua boundary policy root.
    pub async fn file_fingerprint(
        &self,
        project_id: u64,
        relative_path: &str,
    ) -> Result<FileFingerprint, FileServiceError> {
        let root = self.root(project_id).await?;
        let _guard = Self::workspace_read_guard_at(&root, project_id)?;
        let path = path_policy::resolve(&root, relative_path)?;
        let metadata = fs::metadata(path)?;
        if !metadata.is_file() {
            return Err(FileServiceError::FileNotFound);
        }
        Ok(FileFingerprint {
            size: metadata.len(),
            modified_at: metadata.modified().ok(),
        })
    }

    /// Restore a regular file's mtime through a confined handle after checksum validation.
    /// Khôi phục mtime file thường qua handle trong root sau khi kiểm tra checksum.
    /// Content is bounded to 10 MiB; protected paths and symlinks are rejected.
    /// Nội dung giới hạn 10 MiB; từ chối path nhạy cảm và symlink.
    pub async fn set_file_modified(
        &self,
        project_id: u64,
        relative_path: &str,
        expected_checksum: &str,
        modified: std::time::SystemTime,
    ) -> Result<(), FileServiceError> {
        let root = self.root(project_id).await?;
        let root = fs::canonicalize(root)?;
        let path = Self::search_resolve(&root, relative_path)?;
        let mut options = fs::OpenOptions::new();
        options.read(true);
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(0x20000); // O_NOFOLLOW
        }
        let mut file = options.open(path)?;
        if !file.metadata()?.is_file() {
            return Err(FileServiceError::FileNotFound);
        }
        Self::search_resolve(&root, relative_path)?;
        #[cfg(target_os = "linux")]
        {
            use std::os::fd::AsRawFd;
            let opened = fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd()))?;
            let relative = opened
                .strip_prefix(&root)
                .map_err(|_| FileServiceError::SymlinkOutsideProjectRoot)?;
            if path_policy::is_denied_path(&relative.to_string_lossy()) {
                return Err(FileServiceError::ProtectedPath(relative_path.into()));
            }
        }
        let mut content = Vec::new();
        (&mut file)
            .take(10 * 1024 * 1024 + 1)
            .read_to_end(&mut content)?;
        if content.len() > 10 * 1024 * 1024 {
            return Err(FileServiceError::ReadLimitExceeded);
        }
        let actual = checksum::calculate(&content);
        if actual != expected_checksum {
            return Err(FileServiceError::ChecksumMismatch {
                expected: expected_checksum.into(),
                actual,
            });
        }
        file.set_modified(modified)?;
        Ok(())
    }

    /// Write a file atomically after validating its expected checksum.
    /// Ghi file atomic sau khi kiểm tra expected checksum.
    pub async fn write_file(
        &self,
        project_id: u64,
        relative_path: &str,
        content: &[u8],
        expected_checksum: Option<&str>,
    ) -> Result<FileWriteResult, FileServiceError> {
        let root = self.root(project_id).await?;
        let _guard = Self::workspace_write_guard_wait(&root, project_id).await?;
        let normalized = path_policy::normalize_relative_path(relative_path)?;
        let canonical_root = fs::canonicalize(&root)?;
        let safe_target = canonical_root.join(&normalized);
        let mut ancestor = safe_target.clone();
        while !ancestor.exists() {
            if !ancestor.pop() {
                return Err(FileServiceError::PathTraversalNotAllowed);
            }
        }
        if !fs::canonicalize(ancestor)?.starts_with(&canonical_root) {
            return Err(FileServiceError::SymlinkOutsideProjectRoot);
        }
        if let Some(parent) = Path::new(relative_path).parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(
                    safe_target
                        .parent()
                        .ok_or(FileServiceError::PathTraversalNotAllowed)?,
                )?;
            }
        }
        let path = path_policy::resolve(&root, relative_path)?;
        if path.exists() {
            let current = checksum::calculate(&fs::read(&path)?);
            if expected_checksum != Some(current.as_str()) {
                return Err(FileServiceError::ChecksumMismatch {
                    expected: expected_checksum.unwrap_or_default().to_string(),
                    actual: current,
                });
            }
        } else if expected_checksum.is_some() {
            return Err(FileServiceError::FileNotFound);
        }
        self.atomic_write(&path, content)?;
        Ok(FileWriteResult {
            path: relative_path.to_string(),
            checksum: checksum::calculate(content),
            bytes_written: content.len(),
        })
    }

    /// Delete a project file after checksum and protected-path checks.
    /// Xóa file project sau khi kiểm tra checksum và path được bảo vệ.
    pub async fn delete_file(
        &self,
        project_id: u64,
        relative_path: &str,
        expected_checksum: &str,
    ) -> Result<(), FileServiceError> {
        let root = self.root(project_id).await?;
        let _guard = Self::workspace_write_guard_wait(&root, project_id).await?;
        let path = path_policy::resolve(&root, relative_path)?;
        path_policy::ensure_deletable(&root, &path)?;
        let current = checksum::calculate(&fs::read(&path)?);
        if current != expected_checksum {
            return Err(FileServiceError::ChecksumMismatch {
                expected: expected_checksum.to_string(),
                actual: current,
            });
        }
        fs::remove_file(path)?;
        Ok(())
    }

    /// Resolve a directory inside the project, allowing an empty path for the root.
    /// Xác định thư mục trong project, cho phép đường dẫn rỗng để dùng root.
    pub async fn directory_path(
        &self,
        project_id: u64,
        relative_path: &str,
    ) -> Result<PathBuf, FileServiceError> {
        let root = self.root(project_id).await?;
        let directory = if relative_path.is_empty() {
            "."
        } else {
            relative_path
        };
        path_policy::resolve(&root, directory)
    }

    /// List entries inside the project; an empty directory path lists the root.
    /// Liệt kê mục bên trong project; đường dẫn thư mục rỗng dùng root.
    pub async fn list_directory(
        &self,
        project_id: u64,
        relative_path: &str,
    ) -> Result<Vec<FileMetadata>, FileServiceError> {
        let root = path_policy::resolve(&self.root(project_id).await?, ".")?;
        let directory = if relative_path.is_empty() {
            "."
        } else {
            relative_path
        };
        let path = path_policy::resolve(&root, directory)?;
        fs::read_dir(path)?
            .map(|entry| {
                let entry = entry?;
                let metadata = entry.metadata()?;
                Ok(FileMetadata {
                    path: entry
                        .path()
                        .strip_prefix(&root)
                        .unwrap_or(entry.path().as_path())
                        .to_string_lossy()
                        .replace('\\', "/"),
                    is_directory: metadata.is_dir(),
                    size: metadata.len(),
                    modified_at: metadata.modified().ok(),
                })
            })
            .collect()
    }

    /// Recursively list files below a project-relative directory.
    /// Liệt kê đệ quy các file bên dưới một thư mục tương đối của project.
    pub async fn list_files_recursive(
        &self,
        project_id: u64,
        relative_path: &str,
    ) -> Result<Vec<FileMetadata>, FileServiceError> {
        let mut result = Vec::new();
        let mut pending = vec![relative_path.to_string()];
        while let Some(path) = pending.pop() {
            for entry in self.list_directory(project_id, &path).await? {
                if entry.is_directory {
                    pending.push(entry.path.clone());
                } else {
                    result.push(entry);
                }
            }
        }
        Ok(result)
    }

    /// Read and parse `.forgerust/excerpt`, returning an empty policy if absent.
    /// Đọc và parse `.forgerust/excerpt`, trả policy rỗng nếu file chưa tồn tại.
    pub async fn read_excerpt(
        &self,
        project_id: u64,
    ) -> Result<Vec<ExcerptPattern>, FileServiceError> {
        let root = self.root(project_id).await?;
        let path = root.join(".forgerust/excerpt");
        if !path.exists() {
            return Ok(Vec::new());
        }
        excerpt::parse(&fs::read_to_string(path)?)
    }

    /// Add a validated pattern to `.forgerust/excerpt` atomically.
    /// Thêm pattern hợp lệ vào `.forgerust/excerpt` theo cách atomic.
    pub async fn add_excerpt_pattern(
        &self,
        project_id: u64,
        pattern: &str,
    ) -> Result<Vec<ExcerptPattern>, FileServiceError> {
        let validated = excerpt::validate(pattern)?;
        let mut patterns = self.read_excerpt(project_id).await?;
        if !patterns.iter().any(|item| item.pattern == validated) {
            patterns.push(ExcerptPattern { pattern: validated });
        }
        self.write_excerpt(project_id, &patterns).await?;
        Ok(patterns)
    }

    /// Remove a pattern from `.forgerust/excerpt` atomically.
    /// Xóa pattern khỏi `.forgerust/excerpt` theo cách atomic.
    pub async fn remove_excerpt_pattern(
        &self,
        project_id: u64,
        pattern: &str,
    ) -> Result<Vec<ExcerptPattern>, FileServiceError> {
        let mut patterns = self.read_excerpt(project_id).await?;
        patterns.retain(|item| item.pattern != pattern);
        self.write_excerpt(project_id, &patterns).await?;
        Ok(patterns)
    }

    /// Check whether a relative project path matches the current excerpt policy.
    /// Kiểm tra relative path có khớp policy excerpt hiện tại hay không.
    pub async fn path_matches_excerpt(
        &self,
        project_id: u64,
        relative_path: &str,
    ) -> Result<bool, FileServiceError> {
        let patterns = self.read_excerpt(project_id).await?;
        Ok(excerpt::matches(&patterns, relative_path))
    }

    /// Read `.forgerust/excludes`, returning no patterns when absent.
    /// Đọc `.forgerust/excludes`, trả danh sách rỗng nếu file chưa tồn tại.
    pub async fn read_excludes(
        &self,
        project_id: u64,
    ) -> Result<Vec<ExcerptPattern>, FileServiceError> {
        self.read_policy_file(project_id, "excludes").await
    }

    /// Add a validated watcher/index exclusion pattern atomically.
    /// Thêm pattern loại trừ watcher/index hợp lệ theo cách atomic.
    pub async fn add_exclude(
        &self,
        project_id: u64,
        path: &str,
    ) -> Result<Vec<ExcerptPattern>, FileServiceError> {
        let pattern = excerpt::validate(path)?;
        let mut patterns = self.read_excludes(project_id).await?;
        if !patterns.iter().any(|item| item.pattern == pattern) {
            patterns.push(ExcerptPattern { pattern });
        }
        self.write_policy_file(project_id, "excludes", &patterns)
            .await?;
        Ok(patterns)
    }

    /// Remove one watcher/index exclusion pattern atomically.
    /// Xóa một pattern loại trừ watcher/index theo cách atomic.
    pub async fn remove_exclude(
        &self,
        project_id: u64,
        path: &str,
    ) -> Result<Vec<ExcerptPattern>, FileServiceError> {
        let mut patterns = self.read_excludes(project_id).await?;
        patterns.retain(|item| item.pattern != path);
        self.write_policy_file(project_id, "excludes", &patterns)
            .await?;
        Ok(patterns)
    }

    /// Clear all watcher/index exclusion patterns for one project.
    /// Xóa toàn bộ pattern loại trừ watcher/index của một project.
    pub async fn clear_excludes(&self, project_id: u64) -> Result<(), FileServiceError> {
        let root = self.root(project_id).await?;
        let path = root.join(".forgerust/excludes");
        if path.exists() {
            fs::remove_file(path)?;
        }
        Ok(())
    }

    /// Check whether a relative path matches the exclusion policy.
    /// Kiểm tra relative path có khớp policy loại trừ hay không.
    pub async fn path_matches_exclude(
        &self,
        project_id: u64,
        relative_path: &str,
    ) -> Result<bool, FileServiceError> {
        Ok(excerpt::matches(
            &self.read_excludes(project_id).await?,
            relative_path,
        ))
    }

    /// Read and parse one fixed project policy file.
    /// Đọc và parse một file policy project cố định.
    async fn read_policy_file(
        &self,
        project_id: u64,
        name: &str,
    ) -> Result<Vec<ExcerptPattern>, FileServiceError> {
        let root = self.root(project_id).await?;
        let path = root.join(".forgerust").join(name);
        if !path.exists() {
            return Ok(Vec::new());
        }
        excerpt::parse(&fs::read_to_string(path)?)
    }

    /// Write one project policy file atomically under `.forgerust`.
    /// Ghi atomic một file policy project bên trong `.forgerust`.
    async fn write_policy_file(
        &self,
        project_id: u64,
        name: &str,
        patterns: &[ExcerptPattern],
    ) -> Result<(), FileServiceError> {
        let root = self.root(project_id).await?;
        let directory = root.join(".forgerust");
        fs::create_dir_all(&directory)?;
        let content = patterns
            .iter()
            .map(|item| item.pattern.as_str())
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        self.atomic_write(&directory.join(name), content.as_bytes())
    }

    /// Resolve and canonicalize the server-bound root for execution tools.
    /// Phân giải và canonicalize root do server bind cho execution tool.
    pub(crate) async fn execution_root(
        &self,
        project_id: u64,
    ) -> Result<PathBuf, FileServiceError> {
        let root = self.root(project_id).await?;
        Ok(fs::canonicalize(root)?)
    }

    /// Resolve an existing execution directory or test file inside the project root.
    /// Phân giải directory thực thi hoặc file test trong root project, chặn symlink thoát root.
    pub(crate) async fn execution_path(
        &self,
        project_id: u64,
        relative: &str,
        directory: bool,
    ) -> Result<PathBuf, FileServiceError> {
        let root = self.execution_root(project_id).await?;
        let path = path_policy::resolve(&root, relative)?;
        let metadata = fs::metadata(&path)?;
        if (directory && !metadata.is_dir()) || (!directory && !metadata.is_file()) {
            return Err(FileServiceError::InvalidRelativePath(relative.to_owned()));
        }
        Ok(path)
    }

    /// Resolve project scope and honor native stop checkpoints around the awaited lookup.
    /// Resolve scope project và tuân checkpoint stop native quanh lookup đang await.
    pub(super) async fn root(&self, project_id: u64) -> Result<PathBuf, FileServiceError> {
        crate::modules::mcp::native_operation::checkpoint()
            .map_err(|_| FileServiceError::WorkspaceBusy)?;
        let root: Option<String> = if crate::modules::mcp::native_operation::statement_limit_ms()
            .is_some()
        {
            // The limit is a host constant; project_id remains a bound parameter.
            // Limit là hằng host; project_id vẫn là parameter bind.
            sqlx::query_scalar("SET STATEMENT max_statement_time=1.5 FOR SELECT root_path FROM projects WHERE id = ? LIMIT 1")
                .bind(project_id).fetch_optional(&self.pool).await?
        } else {
            sqlx::query_scalar("SELECT root_path FROM projects WHERE id = ? LIMIT 1")
                .bind(project_id)
                .fetch_optional(&self.pool)
                .await?
        };
        crate::modules::mcp::native_operation::checkpoint()
            .map_err(|_| FileServiceError::WorkspaceBusy)?;
        root.map(PathBuf::from)
            .ok_or(FileServiceError::ProjectNotFound)
    }

    /// Write the complete excerpt policy file atomically.
    /// Ghi toàn bộ file policy excerpt theo cách atomic.
    async fn write_excerpt(
        &self,
        project_id: u64,
        patterns: &[ExcerptPattern],
    ) -> Result<(), FileServiceError> {
        let root = self.root(project_id).await?;
        let directory = root.join(".forgerust");
        fs::create_dir_all(&directory)?;
        let content = patterns
            .iter()
            .map(|item| item.pattern.as_str())
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        self.atomic_write(&directory.join("excerpt"), content.as_bytes())
    }

    /// Atomically replace a file using a temporary file in the same directory.
    /// Thay thế file atomic bằng file tạm trong cùng thư mục.
    pub(super) fn atomic_write(&self, path: &Path, content: &[u8]) -> Result<(), FileServiceError> {
        let parent = path
            .parent()
            .ok_or_else(|| FileServiceError::InvalidRelativePath(path.display().to_string()))?;
        fs::create_dir_all(parent)?;
        let temporary = parent.join(format!(".forgerust-file-{}.tmp", Uuid::new_v4()));
        let result = (|| {
            let mut file = File::create_new(&temporary)?;
            file.write_all(content)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temporary, path)?;
            Ok::<(), io::Error>(())
        })();
        let _ = fs::remove_file(&temporary);
        result.map_err(FileServiceError::from)
    }
}

#[cfg(test)]
mod snapshot_tests {
    use super::*;

    /// Mutate through FileService after a guarded read starts; never publish the stale snapshot.
    /// Thay file qua FileService sau khi bắt đầu đọc có guard; không trả snapshot cũ.
    #[tokio::test]
    async fn file_read_snapshot_mutation_is_rejected() {
        let settings = crate::config::Settings::from_env().unwrap();
        let base =
            std::env::var("FORGERUST_MCP_TEST_DATABASE_URL").unwrap_or(settings.database.url);
        let owner = sqlx::mysql::MySqlPoolOptions::new()
            .max_connections(2)
            .connect(&base)
            .await
            .unwrap();
        let schema = format!("forgerust_mcp_test_{}", Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE DATABASE `{schema}`"))
            .execute(&owner)
            .await
            .unwrap();
        let mut url = url::Url::parse(&base).unwrap();
        url.set_path(&schema);
        let pool = sqlx::mysql::MySqlPoolOptions::new()
            .max_connections(2)
            .connect(url.as_str())
            .await
            .unwrap();
        sqlx::query(
            "CREATE TABLE projects (id BIGINT UNSIGNED PRIMARY KEY, root_path TEXT NOT NULL)",
        )
        .execute(&pool)
        .await
        .unwrap();
        let root = std::env::current_dir()
            .unwrap()
            .join(".forgerust/tmp")
            .join(format!("snapshot-{}", Uuid::new_v4()));
        sqlx::query("INSERT INTO projects(id,root_path) VALUES(1,?)")
            .bind(root.to_str().unwrap())
            .execute(&pool)
            .await
            .unwrap();
        let files = FileService::new(pool.clone());
        files.create_project_root(1).await.unwrap();
        files
            .write_file(1, "sample.md", b"original\n", None)
            .await
            .unwrap();
        let mutator = files.clone();
        let scope = files
            .resolve_search_scope(1, Some("sample.md"))
            .await
            .unwrap();
        let result = files
            .inspect_source_snapshot(1, "sample.md", 1024, move |reader| {
                let mut bounded = [0; 9];
                reader.read_exact(&mut bounded).unwrap();
                // Simulate an external atomic replacement using the confined FileService helper.
                // Mô phỏng thay file atomic bên ngoài bằng helper FileService đã giới hạn root.
                let target = FileService::search_resolve(&scope.project_root, "sample.md").unwrap();
                mutator
                    .atomic_write(&target, b"replacement with different size\n")
                    .unwrap();
                bounded
            })
            .await;
        let rejected = matches!(result, Err(FileServiceError::WorkspaceBusy));
        files.remove_project_root(1).await.unwrap();
        pool.close().await;
        sqlx::query(&format!("DROP DATABASE `{schema}`"))
            .execute(&owner)
            .await
            .unwrap();
        owner.close().await;
        assert!(rejected, "changed snapshot must fail closed");
    }
}
