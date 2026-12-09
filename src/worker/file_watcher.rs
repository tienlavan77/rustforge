//! Project source-folder watcher that persists durable index jobs.
//! Watcher thư mục source project ghi durable index job.

use std::path::{Component, Path, PathBuf};

use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::mpsc;

use crate::{
    modules::code_index::{
        job_queue::IndexJobQueue, parser_registry::ParserRegistry, scope::CodeIndexScope,
    },
    shared::error::AppError,
};

use super::context::WorkerContext;

/// Registered watcher and its async event stream.
/// Watcher đã đăng ký và luồng sự kiện bất đồng bộ.
pub struct SourceWatcher {
    _watcher: RecommendedWatcher,
    events: mpsc::UnboundedReceiver<notify::Result<Event>>,
    root: PathBuf,
    source_folder: Option<String>,
}

impl SourceWatcher {
    /// Register a root-confined watch before enumerating existing source files.
    /// Đăng ký theo dõi trong project root trước khi quét các file source hiện có.
    pub async fn start(
        context: &WorkerContext,
        source_folder: Option<String>,
    ) -> Result<Self, AppError> {
        let root = context
            .file_service
            .directory_path(
                context.project_id,
                source_folder.as_deref().unwrap_or_default(),
            )
            .await?;
        let (sender, events) = mpsc::unbounded_channel();
        let mut watcher = RecommendedWatcher::new(
            move |event| {
                let _ = sender.send(event);
            },
            Config::default(),
        )
        .map_err(watcher_error)?;
        watcher
            .watch(&root, RecursiveMode::Recursive)
            .map_err(watcher_error)?;
        Ok(Self {
            _watcher: watcher,
            events,
            root,
            source_folder,
        })
    }

    /// Persist supported, non-excluded file changes, including both sides of a rename.
    /// Lưu thay đổi file được hỗ trợ và không bị exclude, gồm cả hai đường dẫn khi đổi tên.
    pub async fn run(mut self, context: &WorkerContext) -> Result<(), AppError> {
        let scope = CodeIndexScope::new(context.project_id)?;
        let queue = IndexJobQueue::new(context.pool.clone());
        let parsers = ParserRegistry::with_supported_languages();
        while let Some(event) = self.events.recv().await {
            let event = event.map_err(watcher_error)?;
            let event_type = match event.kind {
                EventKind::Create(_) => "create",
                EventKind::Modify(_) => "modify",
                EventKind::Remove(_) => "delete",
                _ => continue,
            };
            for path in event.paths {
                let Some(path) = path.strip_prefix(&self.root).ok().and_then(|relative| {
                    event_relative_path(self.source_folder.as_deref(), relative)
                }) else {
                    continue;
                };
                refresh_cache_for_event(context, event_type, &path).await?;
                if parsers.supports(&path)
                    && !context
                        .file_service
                        .path_matches_exclude(context.project_id, &path)
                        .await?
                {
                    let checksum = if event_type == "delete" {
                        None
                    } else {
                        context
                            .file_service
                            .read_file(context.project_id, &path)
                            .await
                            .ok()
                            .map(|file| file.checksum)
                    };
                    queue
                        .enqueue(scope, &path, event_type, checksum.as_deref())
                        .await?;
                }
            }
        }
        Err(AppError::InternalServerError(
            "Source watcher channel closed".into(),
        ))
    }
}

/// Refresh or evict one cached project path without preloading uncached files.
/// Cập nhật hoặc evict path cache của project mà không preload file chưa cache.
async fn refresh_cache_for_event(
    context: &WorkerContext,
    event_type: &str,
    path: &str,
) -> Result<(), AppError> {
    let key = crate::modules::tools::code_read::CodeCacheKey {
        project_id: context.project_id,
        normalized_relative_path: path.to_owned(),
    };
    if event_type == "delete" || event_type == "rename" {
        context.code_cache.remove(&key);
        return Ok(());
    }
    if context.code_cache.get(&key).is_none() {
        return Ok(());
    }
    let fingerprint = match context
        .file_service
        .file_fingerprint(context.project_id, path)
        .await
    {
        Ok(fingerprint) => fingerprint,
        Err(_) => {
            context.code_cache.remove(&key);
            return Ok(());
        }
    };
    let bytes = match context
        .file_service
        .read_file_bounded(
            context.project_id,
            path,
            crate::modules::tools::code_read::MAX_FULL_FILE_BYTES,
        )
        .await
    {
        Ok(bytes) => bytes,
        Err(_) => {
            context.code_cache.remove(&key);
            return Ok(());
        }
    };
    if context
        .code_cache
        .insert_with_fingerprint(key, bytes, fingerprint)
        .is_err()
    {
        context
            .code_cache
            .remove(&crate::modules::tools::code_read::CodeCacheKey {
                project_id: context.project_id,
                normalized_relative_path: path.to_owned(),
            });
    }
    Ok(())
}

/// Attach context to a filesystem notification error.
/// Bổ sung ngữ cảnh cho lỗi thông báo filesystem.
fn watcher_error(error: notify::Error) -> AppError {
    AppError::InternalServerError(format!("Source watcher failed: {error}"))
}

/// Convert a watcher path into a project-relative path, excluding reserved metadata.
/// Chuyển path watcher thành đường dẫn tương đối, bỏ qua metadata dành riêng.
fn event_relative_path(source_folder: Option<&str>, relative: &Path) -> Option<String> {
    if relative.as_os_str().is_empty() {
        return None;
    }
    let path = Path::new(source_folder.unwrap_or_default()).join(relative);
    let mut components = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(value) => components.push(value.to_str()?),
            Component::CurDir => {}
            _ => return None,
        }
    }
    if components.is_empty() || components.first() == Some(&".forgerust") {
        return None;
    }
    Some(components.join("/"))
}

#[cfg(test)]
mod tests {
    use super::event_relative_path;
    use std::path::Path;

    /// Verify source-folder events become project-relative paths.
    /// Kiểm tra event trong source folder trở thành relative path của project.
    #[test]
    fn normalizes_source_folder_event() {
        assert_eq!(
            event_relative_path(Some("src"), Path::new("main.rs")),
            Some("src/main.rs".into())
        );
    }

    /// Verify metadata paths are ignored before enqueueing jobs.
    /// Kiểm tra metadata path bị bỏ qua trước khi enqueue job.
    #[test]
    fn ignores_metadata_event() {
        assert_eq!(
            event_relative_path(None, Path::new(".forgerust/project.json")),
            None
        );
    }
}
