//! Confined server log writer owned by FileService, independent of database startup.
//! Writer log server giới hạn path do FileService quản lý, độc lập startup database.

use super::service::FileService;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

const MAX_LOG_BYTES: u64 = 99_000_000;
const RETENTION: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const CLEANUP_INTERVAL: Duration = Duration::from_secs(60 * 60);

/// Keep the rotating append handle and retention state inside FileService.
/// Giữ handle xoay log và trạng thái lưu trữ trong FileService.
pub(crate) struct LogWriter {
    file: File,
    path: PathBuf,
    day: chrono::NaiveDate,
    last_cleanup: SystemTime,
    limit: u64,
}

impl LogWriter {
    /// Rotate before new-day writes and periodically delete only expired managed archives.
    /// Xoay trước lượt ghi ngày mới và định kỳ xóa đúng archive quản lý đã hết hạn.
    fn maintain(&mut self, now: SystemTime) -> io::Result<()> {
        let day = chrono::DateTime::<chrono::Utc>::from(now).date_naive();
        if self.file.metadata()?.len() > 0 && self.day != day {
            self.rotate(now)?;
        }
        self.day = day;
        if now.duration_since(self.last_cleanup).unwrap_or_default() >= CLEANUP_INTERVAL {
            self.cleanup(now)?;
            self.last_cleanup = now;
        }
        Ok(())
    }

    /// Rename the completed file with UTC time and a unique ID, then reopen the active file.
    /// Đổi tên file hoàn tất với giờ UTC và ID riêng, rồi mở lại file đang ghi.
    fn rotate(&mut self, now: SystemTime) -> io::Result<()> {
        self.file.flush()?;
        let stamp = chrono::DateTime::<chrono::Utc>::from(now).format("%Y%m%d-%H%M%S");
        let archive = self.path.with_file_name(format!(
            "forgerust-server-{stamp}-{}.log",
            uuid::Uuid::new_v4().simple()
        ));
        fs::rename(&self.path, archive)?;
        self.file = open_log(&self.path)?;
        Ok(())
    }

    /// Remove only regular managed archives older than seven days; leave other files untouched.
    /// Chỉ xóa archive thường do logger quản lý cũ hơn bảy ngày; giữ nguyên file khác.
    fn cleanup(&self, now: SystemTime) -> io::Result<()> {
        let directory = self
            .path
            .parent()
            .ok_or_else(|| io::Error::other("Invalid log path"))?;
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let Some(stem) = name
                .strip_prefix("forgerust-server-")
                .and_then(|s| s.strip_suffix(".log"))
            else {
                continue;
            };
            if !stem.is_ascii()
                || stem.len() != 48
                || stem.as_bytes()[15] != b'-'
                || chrono::NaiveDateTime::parse_from_str(&stem[..15], "%Y%m%d-%H%M%S").is_err()
                || !stem[16..].bytes().all(|b| b.is_ascii_hexdigit())
            {
                continue;
            }
            let metadata = fs::symlink_metadata(entry.path())?;
            if metadata.file_type().is_file()
                && now.duration_since(metadata.modified()?).unwrap_or_default() > RETENTION
            {
                fs::remove_file(entry.path())?;
            }
        }
        Ok(())
    }
}

impl Write for LogWriter {
    /// Append at most the remaining capacity, rotating before a file exceeds 99 MB.
    /// Ghi tối đa phần còn trống, xoay trước khi file vượt 99 MB.
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.is_empty() {
            return Ok(0);
        }
        let now = SystemTime::now();
        self.maintain(now)?;
        let mut length = self.file.metadata()?.len();
        if length >= self.limit {
            self.rotate(now)?;
            length = 0;
        }
        let count = bytes.len().min((self.limit - length) as usize);
        self.file.write(&bytes[..count])
    }

    /// Flush the FileService-owned stream without recursive logging.
    /// Flush luồng thuộc FileService, không phát log đệ quy.
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

/// Open a private regular append file without following the final symlink.
/// Mở file thường riêng tư để nối tiếp, không theo symlink cuối.
fn open_log(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("Log destination must be a regular file"));
    }
    Ok(file)
}

impl FileService {
    /// Open only a regular log file, rejecting symlink directories and final path redirection.
    /// Chỉ mở file log thường, từ chối symlink thư mục và chuyển hướng path cuối.
    pub(crate) fn server_log_writer(root: &Path) -> io::Result<(PathBuf, LogWriter)> {
        let root = root.canonicalize()?;
        let mut directory = root;
        for component in [".forgerust", "log"] {
            directory.push(component);
            match fs::symlink_metadata(&directory) {
                Ok(metadata) if !metadata.file_type().is_dir() => {
                    return Err(io::Error::other("Log directory must be a real directory"));
                }
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    let mut builder = fs::DirBuilder::new();
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::DirBuilderExt;
                        builder.mode(0o700);
                    }
                    builder.create(&directory)?;
                }
                Err(error) => return Err(error),
            }
        }
        let path = directory.join("forgerust-server.log");
        let file = open_log(&path)?;
        let now = SystemTime::now();
        let modified = file.metadata()?.modified()?;
        let mut writer = LogWriter {
            file,
            path: path.clone(),
            day: chrono::DateTime::<chrono::Utc>::from(modified).date_naive(),
            last_cleanup: now,
            limit: MAX_LOG_BYTES,
        };
        writer.maintain(now)?;
        writer.cleanup(now)?;
        Ok((path, writer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rotate at the actual 99 MB boundary and retain every appended byte in order.
    /// Xoay tại ngưỡng thật 99 MB và giữ mọi byte nối tiếp đúng thứ tự.
    #[test]
    fn rotates_at_size_limit() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".forgerust/tmp")
            .join(format!("log-size-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let (path, mut writer) = FileService::server_log_writer(&root).unwrap();
        writer.file.set_len(MAX_LOG_BYTES - 2).unwrap();
        writer.write_all(b"abcdef").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"cdef");
        let archive = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|file| file != &path)
            .unwrap();
        assert_eq!(fs::metadata(&archive).unwrap().len(), MAX_LOG_BYTES);
        use std::io::{Read, Seek, SeekFrom};
        let mut file = File::open(archive).unwrap();
        file.seek(SeekFrom::End(-2)).unwrap();
        let mut tail = Vec::new();
        file.read_to_end(&mut tail).unwrap();
        assert_eq!(tail, b"ab");
        drop(writer);
        fs::remove_dir_all(root).unwrap();
    }

    /// Rotate across UTC midnight/restart and expire only matching regular archives after seven days.
    /// Xoay qua nửa đêm UTC/restart, chỉ xóa archive thường đúng mẫu sau bảy ngày.
    #[test]
    fn daily_rotation_and_retention_are_scoped() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".forgerust/tmp")
            .join(format!("log-retention-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let (path, mut writer) = FileService::server_log_writer(&root).unwrap();
        writer.write_all(b"yesterday").unwrap();
        let now = SystemTime::now();
        let yesterday = now - Duration::from_secs(86400);
        writer
            .file
            .set_times(fs::FileTimes::new().set_modified(yesterday))
            .unwrap();
        drop(writer);
        let (_, mut writer) = FileService::server_log_writer(&root).unwrap();
        assert_eq!(writer.file.metadata().unwrap().len(), 0);
        writer.write_all(b"today").unwrap();
        let directory = path.parent().unwrap();
        let old = directory.join(format!(
            "forgerust-server-20200101-000000-{}.log",
            uuid::Uuid::new_v4().simple()
        ));
        let recent = directory.join(format!(
            "forgerust-server-20200102-000000-{}.log",
            uuid::Uuid::new_v4().simple()
        ));
        let unrelated = directory.join("owner-notes.log");
        let invalid = directory.join("forgerust-server-invalid.log");
        let expired = now - RETENTION - Duration::from_secs(1);
        for name in [&old, &recent, &unrelated, &invalid] {
            let file = File::create(name).unwrap();
            file.set_times(fs::FileTimes::new().set_modified(if name == &recent {
                now
            } else {
                expired
            }))
            .unwrap();
        }
        writer.last_cleanup = now - CLEANUP_INTERVAL;
        writer.maintain(now).unwrap();
        assert!(!old.exists());
        assert!(recent.exists());
        assert!(unrelated.exists());
        assert!(invalid.exists());
        assert_eq!(fs::read(&path).unwrap(), b"today");
        writer.maintain(now + Duration::from_secs(86400)).unwrap();
        assert_eq!(writer.file.metadata().unwrap().len(), 0);
        drop(writer);
        fs::remove_dir_all(root).unwrap();
    }
}
