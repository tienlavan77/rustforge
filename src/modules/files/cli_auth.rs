//! Private per-user CLI credential persistence, separate from project data.
//! Lưu credential CLI riêng từng user, tách biệt dữ liệu project.

use super::service::FileService;
use serde::{Deserialize, Serialize};
#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
pub(crate) struct Credential {
    pub(crate) server: String,
    pub(crate) token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) refresh_token: Option<String>,
}

/// Locate only the explicitly supported per-user credential file.
/// Định vị đúng file credential riêng user được hỗ trợ.
fn credential_path() -> io::Result<PathBuf> {
    let home = std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .ok_or_else(|| io::Error::other("Cannot locate CLI credential directory"))?;
    Ok(PathBuf::from(home).join(".config/forgerust/auth.json"))
}

/// Reject shared or foreign credential directories before accessing secrets.
/// Từ chối thư mục credential chia sẻ hoặc thuộc user khác trước khi truy cập secret.
fn private_directory(path: &Path, create: bool) -> io::Result<bool> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("Invalid credential path"))?;
    if create {
        fs::create_dir_all(parent)?;
    }
    let metadata = match fs::symlink_metadata(parent) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(io::Error::other("Unsafe CLI credential directory"));
    }
    #[cfg(unix)]
    {
        // SAFETY: geteuid takes no pointers and has no failure state.
        // AN TOÀN: geteuid không nhận con trỏ và không có trạng thái lỗi.
        if metadata.uid() != unsafe { libc::geteuid() } {
            return Err(io::Error::other(
                "CLI credential directory belongs to another user",
            ));
        }
        if create {
            fs::set_permissions(parent, fs::Permissions::from_mode(0o700))?;
        } else if metadata.mode() & 0o077 != 0 {
            return Err(io::Error::other(
                "CLI credential directory must have mode 0700",
            ));
        }
    }
    Ok(true)
}

/// Open credentials without following symlinks and verify private ownership and permissions.
/// Mở credential không theo symlink và kiểm tra owner cùng quyền riêng tư.
fn read_credential(path: &Path) -> io::Result<Option<Credential>> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
        Ok(_) => {}
    }
    if !private_directory(path, false)? {
        return Ok(None);
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    let file = match options.open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > 32768 {
        return Err(io::Error::other("Invalid CLI credential file"));
    }
    #[cfg(unix)]
    if metadata.uid() != unsafe { libc::geteuid() } || metadata.mode() & 0o077 != 0 {
        return Err(io::Error::other(
            "CLI credential file must be owned by this user with mode 0600",
        ));
    }
    let mut bytes = Vec::new();
    file.take(32769).read_to_end(&mut bytes)?;
    let entry = serde_json::from_slice(&bytes)
        .map_err(|_| io::Error::other("Invalid CLI credential data (value redacted)"))?;
    Ok(Some(entry))
}

/// Atomically replace credentials with a private file; never truncate an existing target.
/// Thay credential nguyên tử bằng file riêng tư; không truncate target có sẵn.
fn write_credential_pair(
    path: &Path,
    server: &str,
    token: &str,
    refresh_token: Option<&str>,
) -> io::Result<()> {
    private_directory(path, true)?;
    let temporary = path.with_file_name(format!(".auth-{}.json", uuid::Uuid::new_v4()));
    let result = (|| {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
        let mut file = options.open(&temporary)?;
        let bytes = serde_json::to_vec(&Credential {
            server: server.into(),
            token: token.into(),
            refresh_token: refresh_token.map(str::to_owned),
        })
        .map_err(|_| io::Error::other("Cannot encode CLI credentials"))?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        fs::rename(&temporary, path)?;
        fs::File::open(
            path.parent()
                .ok_or_else(|| io::Error::other("Invalid credential path"))?,
        )?
        .sync_all()
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

/// Preserve legacy access-only credentials while writing through the same atomic boundary.
/// Giữ credential chỉ access cũ qua cùng boundary ghi nguyên tử.
fn write_credential(path: &Path, server: &str, token: &str) -> io::Result<()> {
    write_credential_pair(path, server, token, None)
}

impl FileService {
    /// Read both tokens for one exact server, including legacy access-only files.
    /// Đọc hai token cho đúng server, hỗ trợ file cũ chỉ có access token.
    pub(crate) fn cli_auth_pair_load(server: &str) -> io::Result<Option<Credential>> {
        Ok(read_credential(&credential_path()?)?.filter(|entry| entry.server == server))
    }

    /// Replace both rotated tokens atomically with private permissions.
    /// Thay cả hai token sau rotation nguyên tử với quyền riêng tư.
    pub(crate) fn cli_auth_pair_save(
        server: &str,
        access: &str,
        refresh: Option<&str>,
    ) -> io::Result<()> {
        write_credential_pair(&credential_path()?, server, access, refresh)
    }

    /// Acquire an exclusive cross-process refresh lock without blocking the async runtime.
    /// Lấy khóa refresh xuyên process mà không block async runtime.
    pub(crate) async fn cli_auth_refresh_lock() -> io::Result<fs::File> {
        let path = credential_path()?;
        private_directory(&path, true)?;
        let mut options = fs::OpenOptions::new();
        options.create(true).write(true).read(true);
        #[cfg(unix)]
        options
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        let file = options.open(path.with_file_name("auth-refresh.lock"))?;
        if !file.metadata()?.is_file() {
            return Err(io::Error::other("Invalid credential lock"));
        }
        #[cfg(unix)]
        {
            use std::os::fd::AsRawFd;
            let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(35);
            loop {
                // SAFETY: flock receives a valid owned file descriptor and constant flags.
                // AN TOÀN: flock nhận descriptor thuộc file hợp lệ và flag cố định.
                if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
                    break;
                }
                let error = io::Error::last_os_error();
                if error.kind() != io::ErrorKind::WouldBlock {
                    return Err(error);
                }
                if tokio::time::Instant::now() >= deadline {
                    return Err(io::Error::other("Credential refresh is busy"));
                }
                tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            }
        }
        Ok(file)
    }

    /// Load credentials only for the exact normalized login endpoint.
    /// Chỉ nạp credential cho endpoint đăng nhập đã chuẩn hóa khớp chính xác.
    pub(crate) fn cli_auth_load(server: &str) -> io::Result<Option<String>> {
        Ok(read_credential(&credential_path()?)?
            .filter(|entry| entry.server == server)
            .map(|entry| entry.token))
    }

    /// Store a login token with private permissions through the shared file boundary.
    /// Lưu token đăng nhập với quyền riêng tư qua boundary file dùng chung.
    pub(crate) fn cli_auth_save(server: &str, token: &str) -> io::Result<()> {
        write_credential(&credential_path()?, server, token)
    }

    /// Remove this server's saved login without touching project history or other configuration.
    /// Xóa đăng nhập lưu của server này, giữ lịch sử project và cấu hình khác.
    pub(crate) fn cli_auth_remove(server: &str) -> io::Result<()> {
        let path = credential_path()?;
        if read_credential(&path)?.is_some_and(|entry| entry.server == server) {
            fs::remove_file(path)?;
        }
        Ok(())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// Preserve access-only compatibility and replace both credentials after refresh rotation.
    /// Giữ tương thích chỉ access và thay cả credential sau refresh rotation.
    #[test]
    fn rotating_credential_pair_roundtrip() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(".forgerust/tmp")
            .join(format!("auth-pair-{}", uuid::Uuid::new_v4()));
        let path = root.join("config/auth.json");
        write_credential(&path, "https://one/api/auth/login", "legacy").unwrap();
        assert!(
            read_credential(&path)
                .unwrap()
                .unwrap()
                .refresh_token
                .is_none()
        );
        write_credential_pair(
            &path,
            "https://one/api/auth/login",
            "access-new",
            Some("refresh-new"),
        )
        .unwrap();
        let entry = read_credential(&path).unwrap().unwrap();
        assert_eq!(entry.token, "access-new");
        assert_eq!(entry.refresh_token.as_deref(), Some("refresh-new"));
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        fs::remove_dir_all(root).unwrap();
    }

    /// Persist privately, replace atomically and reject permissive or symlinked credentials.
    /// Lưu riêng tư, thay nguyên tử và từ chối credential quyền rộng hoặc symlink.
    #[test]
    fn private_credential_roundtrip() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(".forgerust/tmp")
            .join(format!("auth-test-{}", uuid::Uuid::new_v4()));
        let path = root.join("config/auth.json");
        write_credential(&path, "https://one/api/auth/login", "first").unwrap();
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        assert_eq!(
            fs::metadata(path.parent().unwrap()).unwrap().mode() & 0o777,
            0o700
        );
        assert_eq!(read_credential(&path).unwrap().unwrap().token, "first");
        write_credential(&path, "https://two/api/auth/login", "second").unwrap();
        let entry = read_credential(&path).unwrap().unwrap();
        assert_eq!(entry.server, "https://two/api/auth/login");
        assert_eq!(entry.token, "second");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(read_credential(&path).is_err());
        fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(root.join("missing"), &path).unwrap();
        assert!(read_credential(&path).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
