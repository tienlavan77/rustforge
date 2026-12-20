//! Server logging to stderr and a private append-only file under the working root.
//! Ghi log server ra stderr và file nối tiếp riêng tư trong root đang chạy.

use crate::modules::files::{logging::LogWriter, service::FileService};
use std::{
    io,
    path::{Path, PathBuf},
    sync::Mutex,
};
use tracing_subscriber::{EnvFilter, layer::SubscriberExt, util::SubscriberInitExt};

/// Own server logging setup; the global subscriber retains and flushes the file writer.
/// Quản lý khởi tạo log server; subscriber toàn cục giữ writer ghi file trực tiếp.
pub(super) struct LogService;

impl LogService {
    /// Install one subscriber with the same level for console and persistent diagnostics.
    /// Cài một subscriber với cùng mức log cho console và chẩn đoán bền vững.
    pub(super) fn initialize(
        root: &Path,
        level: &str,
    ) -> Result<PathBuf, Box<dyn std::error::Error>> {
        let filter = EnvFilter::try_new(level)?;
        let (path, file) = FileService::server_log_writer(root)?;
        Self::subscriber(file, filter).try_init()?;
        tracing::info!(log_file = %path.display(), "ForgeRust file logging initialized");
        Ok(path)
    }

    /// Build both sinks without ANSI codes in files or a background queue that can lose events.
    /// Tạo hai đầu ghi, file không mã ANSI hay queue nền có thể mất event.
    fn subscriber(file: LogWriter, filter: EnvFilter) -> impl tracing::Subscriber + Send + Sync {
        tracing_subscriber::registry()
            .with(filter)
            .with(tracing_subscriber::fmt::layer().with_writer(io::stderr))
            .with(
                tracing_subscriber::fmt::layer()
                    .with_ansi(false)
                    .with_writer(Mutex::new(file)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Verify filtering, restart append and immediate diagnostic visibility without a global logger.
    /// Kiểm tra lọc mức log, nối tiếp sau restart và đọc chẩn đoán ngay, không logger toàn cục.
    #[test]
    fn persists_filtered_events_across_reopen() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".forgerust/tmp")
            .join(format!("logging-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        for attempt in 1..=2 {
            let (path, file) = FileService::server_log_writer(&root).unwrap();
            tracing::subscriber::with_default(
                LogService::subscriber(file, EnvFilter::new("warn")),
                || {
                    tracing::info!("filtered_marker");
                    tracing::warn!(
                        attempt,
                        error_code = "TIMELINE_CONFLICT",
                        "diagnostic_marker"
                    );
                },
            );
            let contents = fs::read_to_string(path).unwrap();
            assert_eq!(contents.matches("diagnostic_marker").count(), attempt);
            assert!(contents.contains("TIMELINE_CONFLICT"));
            assert!(!contents.contains("filtered_marker"));
            assert!(!contents.contains('\u{1b}'));
        }
        fs::remove_dir_all(root).unwrap();
    }

    /// Reject a log symlink instead of appending outside the selected root.
    /// Từ chối symlink log thay vì ghi nối tiếp ra ngoài root được chọn.
    #[cfg(unix)]
    #[test]
    fn rejects_redirected_log_file() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".forgerust/tmp")
            .join(format!("logging-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(root.join(".forgerust/log")).unwrap();
        let destination = root.join("untouched.txt");
        fs::write(&destination, "original").unwrap();
        std::os::unix::fs::symlink(
            &destination,
            root.join(".forgerust/log/forgerust-server.log"),
        )
        .unwrap();
        assert!(FileService::server_log_writer(&root).is_err());
        assert_eq!(fs::read_to_string(destination).unwrap(), "original");
        fs::remove_dir_all(root).unwrap();
    }
}
