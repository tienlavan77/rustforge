//! FileService boundary for canonical grep scopes, traversal and bounded file reads.
//! Boundary FileService cho scope grep canonical, duyệt và đọc file bounded.

use std::{
    collections::HashMap,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use super::{error::FileServiceError, model::SearchScope, path_policy, service::FileService};

/// No-follow iterator that preserves security-filter and traversal errors.
/// Iterator no-follow giữ nguyên lỗi security filter và duyệt cây.
pub(crate) struct SearchWalk {
    walk: ignore::Walk,
    failure: Arc<Mutex<Option<FileServiceError>>>,
    stopped: bool,
}

/// Cache compiled ignore rules for one bounded search traversal.
/// Cache rule ignore đã compile trong một lần duyệt bounded.
#[derive(Default)]
pub(crate) struct SearchIgnoreCache {
    dirs: HashMap<PathBuf, Option<ignore::gitignore::Gitignore>>,
}

/// Immutable traversal policy shared by disk and staged candidates.
/// Policy duyệt bất biến dùng chung cho candidate đĩa và staged.
#[derive(Clone)]
pub(crate) struct SearchFilterPolicy {
    pub include_hidden: bool,
    pub respect_gitignore: bool,
    pub max_depth: Option<usize>,
}

impl Iterator for SearchWalk {
    type Item = Result<ignore::DirEntry, FileServiceError>;

    /// Yield the next eligible entry, stopping immediately after a boundary failure.
    /// Trả entry hợp lệ tiếp theo, dừng ngay sau lỗi boundary.
    fn next(&mut self) -> Option<Self::Item> {
        if self.stopped {
            return None;
        }
        let next = self.walk.next();
        let error = match self.failure.lock() {
            Ok(mut failure) => failure.take(),
            Err(_) => Some(FileServiceError::Filesystem(io::Error::other(
                "search filter lock poisoned",
            ))),
        };
        if let Some(error) = error {
            self.stopped = true;
            return Some(Err(error));
        }
        next.map(|entry| {
            entry.map_err(|error| FileServiceError::Filesystem(io::Error::other(error)))
        })
    }
}

impl FileService {
    /// Resolve an explicit search scope, including safe paths not yet created on disk.
    /// Resolve scope tìm kiếm tường minh, kể cả path an toàn chưa có trên đĩa.
    pub(crate) fn search_scope_at(
        root: &Path,
        relative: Option<&str>,
    ) -> Result<SearchScope, FileServiceError> {
        let root = fs::canonicalize(root).map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                FileServiceError::ProjectRootMissing
            } else {
                error.into()
            }
        })?;
        let prefix = relative
            .map(path_policy::normalize_relative_path)
            .transpose()?
            .filter(|value| !value.is_empty());
        let target = Self::search_resolve(&root, prefix.as_deref().unwrap_or("."))?;
        let prefix = target
            .strip_prefix(&root)
            .map_err(|_| FileServiceError::SymlinkOutsideProjectRoot)?
            .to_str()
            .ok_or_else(|| FileServiceError::InvalidRelativePath("non-UTF-8 target".into()))?
            .to_owned();
        let prefix = (!prefix.is_empty()).then_some(prefix);
        Ok(SearchScope {
            project_root: root,
            target_path: target,
            normalized_prefix: prefix,
        })
    }

    /// Confine both existing and staged paths and reject canonical aliases of sensitive paths.
    /// Giới hạn path thật và staged, từ chối cả alias canonical trỏ tới path nhạy cảm.
    pub(crate) fn search_resolve(root: &Path, relative: &str) -> Result<PathBuf, FileServiceError> {
        let normalized = path_policy::normalize_relative_path(relative)?;
        if path_policy::is_denied_path(&normalized) {
            return Err(FileServiceError::ProtectedPath(normalized));
        }
        let mut candidate = root.join(&normalized);
        let mut missing = Vec::new();
        loop {
            match fs::symlink_metadata(&candidate) {
                Ok(_) => break,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    missing.push(
                        candidate
                            .file_name()
                            .ok_or(FileServiceError::PathTraversalNotAllowed)?
                            .to_owned(),
                    );
                    if !candidate.pop() {
                        return Err(FileServiceError::PathTraversalNotAllowed);
                    }
                }
                Err(error) => return Err(error.into()),
            }
        }
        let mut resolved = fs::canonicalize(candidate)?;
        if !resolved.starts_with(root) {
            return Err(FileServiceError::SymlinkOutsideProjectRoot);
        }
        for part in missing.into_iter().rev() {
            resolved.push(part);
        }
        let canonical_relative = resolved
            .strip_prefix(root)
            .map_err(|_| FileServiceError::SymlinkOutsideProjectRoot)?;
        if path_policy::is_denied_path(&canonical_relative.to_string_lossy()) {
            return Err(FileServiceError::ProtectedPath(normalized));
        }
        Ok(resolved)
    }

    /// Walk within one resolved scope with secrets pruned before descent and no symlink following.
    /// Duyệt scope đã resolve, chặn secret trước khi đi sâu và không theo symlink.
    pub(crate) fn search_walk(
        scope: &SearchScope,
        globs: &ignore::overrides::Override,
        ignore_cache: Arc<Mutex<SearchIgnoreCache>>,
        policy: &SearchFilterPolicy,
    ) -> Result<Option<SearchWalk>, FileServiceError> {
        match fs::symlink_metadata(&scope.target_path) {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        }
        let policy = policy.clone();
        let scope = scope.clone();
        let globs = globs.clone();
        let failure = Arc::new(Mutex::new(None));
        let filter_failure = Arc::clone(&failure);
        let filter_ignore_cache = Arc::clone(&ignore_cache);
        let walker = ignore::WalkBuilder::new(&scope.target_path)
            .standard_filters(false)
            .max_depth(policy.max_depth)
            .parents(false)
            .git_global(false)
            .git_exclude(false)
            // Read ignore rules through confined FileService reads, including directory pruning.
            // Đọc ignore qua FileService giới hạn root, kể cả loại thư mục trước khi duyệt sâu.
            .git_ignore(false)
            .ignore(false)
            .overrides(globs.clone())
            .follow_links(false)
            .sort_by_file_name(|left, right| left.cmp(right))
            .filter_entry(move |entry| {
                let Some(relative) = entry
                    .path()
                    .strip_prefix(&scope.project_root)
                    .ok()
                    .and_then(|path| path.to_str())
                else {
                    return false;
                };
                if path_policy::is_denied_path(relative) {
                    return false;
                }
                // Never resolve a symlink yielded by a no-follow walk.
                // Không resolve symlink do traversal no-follow trả về.
                if entry.file_type().is_some_and(|kind| kind.is_symlink()) {
                    return false;
                }
                match Self::search_candidate_allowed(
                    &scope,
                    relative,
                    &globs,
                    entry.file_type().is_some_and(|kind| kind.is_dir()),
                    &filter_ignore_cache,
                    &policy,
                ) {
                    Ok(allowed) => allowed,
                    Err(error) => {
                        if let Ok(mut failure) = filter_failure.lock() {
                            *failure = Some(error);
                        }
                        false
                    }
                }
            })
            .build();
        Ok(Some(SearchWalk {
            walk: walker,
            failure,
            stopped: false,
        }))
    }

    /// Apply confined ignore rules and hidden defaults to staged and disk candidates alike.
    /// Áp dụng ignore đã giới hạn root và hidden mặc định cho cả staged và ứng viên đĩa.
    pub(crate) fn search_overlay_allowed(
        scope: &SearchScope,
        relative: &str,
        globs: &ignore::overrides::Override,
        cache: &Arc<Mutex<SearchIgnoreCache>>,
        policy: &SearchFilterPolicy,
    ) -> Result<bool, FileServiceError> {
        let path = Path::new(relative);
        let mut ancestors: Vec<_> = path
            .ancestors()
            .skip(1)
            .filter(|p| !p.as_os_str().is_empty())
            .collect();
        ancestors.reverse();
        for parent in ancestors {
            let parent = parent
                .to_str()
                .ok_or(FileServiceError::PathTraversalNotAllowed)?;
            if scope.normalized_prefix.as_ref().is_some_and(|prefix| {
                parent != prefix && !parent.starts_with(&format!("{prefix}/"))
            }) {
                continue;
            }
            if !Self::search_candidate_allowed(scope, parent, globs, true, cache, policy)? {
                return Ok(false);
            }
        }
        Self::search_candidate_allowed(scope, relative, globs, false, cache, policy)
    }

    /// Evaluate root-confined ignore rules for a file or directory before descent.
    /// Đánh giá ignore giới hạn root cho file hoặc thư mục trước khi duyệt sâu.
    fn search_candidate_allowed(
        scope: &SearchScope,
        relative: &str,
        globs: &ignore::overrides::Override,
        is_dir: bool,
        cache: &Arc<Mutex<SearchIgnoreCache>>,
        policy: &SearchFilterPolicy,
    ) -> Result<bool, FileServiceError> {
        let path = Self::search_resolve(
            &scope.project_root,
            if relative.is_empty() { "." } else { relative },
        )?;
        if let Some(max_depth) = policy.max_depth {
            let depth = path
                .strip_prefix(&scope.target_path)
                .map_err(|_| FileServiceError::PathTraversalNotAllowed)?
                .components()
                .count();
            if depth > max_depth {
                return Ok(false);
            }
        }
        if globs.matched(&path, is_dir).is_ignore() {
            return Ok(false);
        }
        // Explicit files have the same hidden/ignore override as rg's explicit path.
        // File chỉ định tường minh có override hidden/ignore giống path tường minh của rg.
        if scope.target_path == path {
            return Ok(true);
        }
        let hidden_suffix = scope
            .normalized_prefix
            .as_deref()
            .and_then(|prefix| relative.strip_prefix(prefix))
            .unwrap_or(relative);
        if !policy.include_hidden && hidden_suffix.split('/').any(|part| part.starts_with('.')) {
            return Ok(false);
        }
        if globs.matched(&path, is_dir).is_whitelist() {
            return Ok(true);
        }
        if !policy.respect_gitignore {
            return Ok(true);
        }
        let mut directories = vec![scope.project_root.clone()];
        let parent = path
            .parent()
            .ok_or(FileServiceError::PathTraversalNotAllowed)?;
        let suffix = parent
            .strip_prefix(&scope.project_root)
            .map_err(|_| FileServiceError::SymlinkOutsideProjectRoot)?;
        let mut directory = scope.project_root.clone();
        for part in suffix.components() {
            directory.push(part);
            directories.push(directory.clone());
        }
        let mut ignored = false;
        for directory in directories {
            let rules = {
                let mut guard = cache.lock().map_err(|_| {
                    FileServiceError::Filesystem(io::Error::other(
                        "search ignore cache lock poisoned",
                    ))
                })?;
                if let Some(rules) = guard.dirs.get(&directory) {
                    rules.clone()
                } else {
                    let mut builder = ignore::gitignore::GitignoreBuilder::new(&directory);
                    for name in [".gitignore", ".ignore"] {
                        let ignore_path = directory.join(name);
                        let relative_ignore = ignore_path
                            .strip_prefix(&scope.project_root)
                            .map_err(|_| FileServiceError::SymlinkOutsideProjectRoot)?;
                        let relative_ignore = relative_ignore.to_str().ok_or_else(|| {
                            FileServiceError::InvalidRelativePath("non-UTF-8 ignore path".into())
                        })?;
                        let content =
                            match Self::read_search_file(scope, relative_ignore, 64 * 1024) {
                                Ok(Some(content)) => content,
                                Ok(None) => return Err(FileServiceError::ReadLimitExceeded),
                                Err(FileServiceError::FileNotFound) => continue,
                                Err(error) => return Err(error),
                            };
                        let text = std::str::from_utf8(&content).map_err(|error| {
                            FileServiceError::Filesystem(io::Error::new(
                                io::ErrorKind::InvalidData,
                                error,
                            ))
                        })?;
                        for line in text.lines() {
                            builder
                                .add_line(Some(ignore_path.clone()), line)
                                .map_err(|error| {
                                    FileServiceError::Filesystem(io::Error::other(error))
                                })?;
                        }
                    }
                    let compiled = builder
                        .build()
                        .map_err(|error| FileServiceError::Filesystem(io::Error::other(error)))?;
                    guard.dirs.insert(directory.clone(), Some(compiled));
                    guard.dirs.get(&directory).cloned().flatten()
                }
            };
            if let Some(rules) = rules {
                let decision = rules.matched_path_or_any_parents(&path, is_dir);
                if decision.is_ignore() {
                    ignored = true;
                } else if decision.is_whitelist() {
                    ignored = false;
                }
            }
        }
        Ok(!ignored)
    }

    /// Obtain a confined regular file modification time for deterministic candidate sorting.
    /// Lấy mtime file thường trong root để sắp candidate deterministic.
    pub(crate) fn search_modified(
        scope: &SearchScope,
        relative: &str,
    ) -> Result<std::time::SystemTime, FileServiceError> {
        let path = Self::search_resolve(&scope.project_root, relative)?;
        let metadata = fs::symlink_metadata(path)?;
        if !metadata.is_file() {
            return Err(FileServiceError::FileNotFound);
        }
        Ok(metadata.modified()?)
    }

    /// Check file metadata without opening content in files-listing mode.
    /// Kiểm tra metadata mà không mở nội dung trong mode liệt kê file.
    pub(crate) fn search_file_eligible(
        scope: &SearchScope,
        relative: &str,
        max_bytes: u64,
    ) -> Result<bool, FileServiceError> {
        let path = Self::search_resolve(&scope.project_root, relative)?;
        let metadata = fs::symlink_metadata(path)?;
        Ok(metadata.is_file() && metadata.len() <= max_bytes)
    }

    /// Read an eligible regular file with a strict allocation cap and rechecked path confinement.
    /// Đọc file thường hợp lệ với giới hạn cấp phát cứng và kiểm tra lại giới hạn path.
    pub(crate) fn read_search_file(
        scope: &SearchScope,
        relative: &str,
        max_bytes: usize,
    ) -> Result<Option<Vec<u8>>, FileServiceError> {
        let Some(file) = Self::open_search_file(scope, relative, max_bytes)? else {
            return Ok(None);
        };
        let mut content = Vec::new();
        file.take(max_bytes as u64 + 1).read_to_end(&mut content)?;
        if content.len() > max_bytes {
            return Ok(None);
        }
        Ok(Some(content))
    }

    /// Open a bounded regular file and verify confinement before reading bytes.
    /// Mở file thường có giới hạn và xác minh phạm vi trước khi đọc byte.
    pub(super) fn open_search_file(
        scope: &SearchScope,
        relative: &str,
        max_bytes: usize,
    ) -> Result<Option<fs::File>, FileServiceError> {
        let path = Self::search_resolve(&scope.project_root, relative)?;
        let metadata = fs::symlink_metadata(&path)?;
        if !metadata.is_file() || metadata.len() > max_bytes as u64 {
            return Ok(None);
        }
        let mut options = fs::OpenOptions::new();
        options.read(true);
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::OpenOptionsExt;
            // O_NOFOLLOW refuses a last-component symlink swapped in after validation.
            // O_NOFOLLOW từ chối symlink cuối bị thay vào sau khi kiểm tra.
            options.custom_flags(0x20000);
        }
        let file = options.open(&path)?;
        let opened = file.metadata()?;
        if !opened.is_file() || opened.len() > max_bytes as u64 {
            return Ok(None);
        }
        Self::search_resolve(&scope.project_root, relative)?;
        #[cfg(target_os = "linux")]
        {
            use std::os::fd::AsRawFd;
            // Check the opened handle before reading, even if a parent symlink was swapped.
            // Kiểm tra handle trước khi đọc, kể cả khi symlink thư mục cha vừa bị thay.
            let opened_path = fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd()))?;
            let opened_relative = opened_path
                .strip_prefix(&scope.project_root)
                .map_err(|_| FileServiceError::SymlinkOutsideProjectRoot)?;
            if path_policy::is_denied_path(&opened_relative.to_string_lossy()) {
                return Err(FileServiceError::ProtectedPath(relative.into()));
            }
        }
        Ok(Some(file))
    }
}

/// Disposable filesystem fixture that uses the FileService boundary without MariaDB.
/// Fixture filesystem disposable dùng boundary FileService không cần MariaDB.
#[cfg(test)]
pub(crate) struct SearchFixture {
    pub root: PathBuf,
}

#[cfg(test)]
impl SearchFixture {
    /// Create a unique fixture under the repository-owned temporary directory.
    /// Tạo fixture duy nhất trong thư mục tạm của repository.
    pub(crate) fn new() -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".forgerust/tmp")
            .join(format!("code-grep-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        Self {
            root: fs::canonicalize(root).unwrap(),
        }
    }

    /// Write test content through FileService's atomic writer, including test-only secret fixtures.
    /// Ghi nội dung test qua atomic writer FileService, kể cả fixture secret chỉ dùng cho test.
    pub(crate) fn write(&self, relative: &str, bytes: &[u8]) {
        let normalized = path_policy::normalize_relative_path(relative).unwrap();
        let target = self.root.join(normalized);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        let pool = sqlx::mysql::MySqlPoolOptions::new()
            .connect_lazy("mysql://localhost/unused")
            .unwrap();
        FileService::new(pool).atomic_write(&target, bytes).unwrap();
    }

    /// Create a symlink only inside this disposable project fixture.
    /// Tạo symlink chỉ trong fixture project disposable này.
    #[cfg(unix)]
    pub(crate) fn symlink(&self, name: &str, target: &Path) {
        let normalized = path_policy::normalize_relative_path(name).unwrap();
        std::os::unix::fs::symlink(target, self.root.join(normalized)).unwrap();
    }
}

#[cfg(test)]
impl Drop for SearchFixture {
    /// Remove only the fixture root owned by this test.
    /// Chỉ xóa root fixture thuộc sở hữu test này.
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
