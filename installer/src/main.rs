//! Standalone verified Rust installer; delegates private database/Admin setup to the signed CLI.
//! Installer Rust độc lập có xác minh; giao setup database/Admin cho CLI đã ký.
use clap::Parser;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const REPOSITORY: &str = "tienlavan77/rustforge";
const PUBLIC_KEY: &str = match option_env!("FORGERUST_RELEASE_PUBLIC_KEY") {
    Some(v) => v,
    None => "",
};
#[derive(Parser)]
#[command(
    version,
    disable_version_flag = true,
    about = "Install a verified ForgeRust release and set up this project"
)]
struct Options {
    #[arg(long)]
    project_root: Option<PathBuf>,
    #[arg(long)]
    version: Option<String>,
    #[arg(long)]
    no_start: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema_version: u8,
    version: String,
    target: String,
    commit: String,
    schema_sha256: String,
    files: Vec<Artifact>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Artifact {
    name: String,
    bytes: u64,
    sha256: String,
}
/// Restrict release paths to canonical SemVer without build metadata.
/// Giới hạn path release theo SemVer canonical không có build metadata.
fn version(value: &str) -> Result<()> {
    let v = semver::Version::parse(value)?;
    if v.to_string() != value || !v.build.is_empty() || value.len() > 64 {
        return Err("Invalid canonical release version".into());
    }
    Ok(())
}
/// Stream bounded HTTPS assets into fresh files; the client rejects protocol downgrades.
/// Stream asset HTTPS bounded vào file mới; client từ chối hạ cấp protocol.
fn download(client: &reqwest::blocking::Client, url: &str, path: &Path, limit: u64) -> Result<()> {
    if !url.starts_with("https://") {
        return Err("Release download requires HTTPS".into());
    }
    let mut response = client.get(url).send()?.error_for_status()?;
    if response.content_length().is_some_and(|s| s > limit) {
        return Err("Release asset exceeds limit".into());
    }
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(path)?;
    let mut buffer = [0; 65536];
    let mut size = 0u64;
    loop {
        let count = response.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        size = size
            .checked_add(count as u64)
            .ok_or("Download size overflow")?;
        if size > limit {
            return Err("Release asset exceeds limit".into());
        }
        file.write_all(&buffer[..count])?;
    }
    file.sync_all()?;
    Ok(())
}
/// Authenticate exact manifest bytes before interpreting executable paths.
/// Xác thực byte manifest trước khi dùng path executable.
fn authenticate(stage: &Path, key: &str) -> Result<Manifest> {
    if key.is_empty() {
        return Err("Installer is missing its embedded trust key".into());
    }
    let bytes = fs::read(stage.join("manifest.json"))?;
    if bytes.len() > 65536 || fs::metadata(stage.join("manifest.sig"))?.len() != 64 {
        return Err("Invalid manifest size".into());
    }
    fs::write(stage.join("public.pem"), key)?;
    let valid = Command::new("openssl")
        .args(["pkeyutl", "-verify", "-pubin", "-rawin", "-inkey"])
        .arg(stage.join("public.pem"))
        .arg("-in")
        .arg(stage.join("manifest.json"))
        .arg("-sigfile")
        .arg(stage.join("manifest.sig"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if !valid.success() {
        return Err("Release manifest signature verification failed".into());
    }
    let manifest: Manifest = serde_json::from_slice(&bytes)?;
    manifest.validate()?;
    Ok(manifest)
}
impl Manifest {
    /// Allow exactly the two known binaries and strict platform/checksum metadata.
    /// Chỉ cho đúng hai binary và metadata platform/checksum hợp lệ.
    fn validate(&self) -> Result<()> {
        version(&self.version)?;
        let hash = |s: &str| {
            s.len() == 71
                && s.starts_with("sha256:")
                && s[7..]
                    .bytes()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        };
        if self.schema_version != 1
            || self.target != "x86_64-unknown-linux-gnu"
            || self.commit.len() != 40
            || !self.commit.bytes().all(|c| c.is_ascii_hexdigit())
            || !hash(&self.schema_sha256)
            || self.files.len() != 2
        {
            return Err("Unsupported manifest".into());
        }
        for name in ["forgerust", "forgerust-server"] {
            let matches: Vec<_> = self.files.iter().filter(|f| f.name == name).collect();
            if matches.len() != 1
                || matches[0].bytes == 0
                || matches[0].bytes > 1_073_741_824
                || !hash(&matches[0].sha256)
            {
                return Err("Invalid executable manifest".into());
            }
        }
        Ok(())
    }
}
/// Hash an executable without loading its entire content into memory.
/// Băm executable không nạp toàn bộ nội dung vào memory.
fn checksum(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut digest = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        let size = file.read(&mut buffer)?;
        if size == 0 {
            break;
        }
        digest.update(&buffer[..size]);
    }
    Ok(format!("sha256:{:x}", digest.finalize()))
}
/// Sync a fresh file then replace the target atomically in its parent directory.
/// Sync file mới rồi thay target nguyên tử trong thư mục cha.
fn atomic(path: &Path, bytes: &[u8], mode: u32) -> Result<()> {
    let parent = path.parent().ok_or("Missing target directory")?;
    let temporary = parent.join(format!(".installer-{}", std::process::id()));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(mode)
        .open(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(temporary, path)?;
    File::open(parent)?.sync_all()?;
    Ok(())
}
/// Track only a staging directory created by this invocation.
/// Theo dõi chỉ staging directory do invocation này tạo.
struct Scratch(PathBuf);
impl Drop for Scratch {
    /// Remove incomplete downloads without touching a published release.
    /// Xóa download chưa hoàn tất không đụng release đã publish.
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
/// Complete a journaled installation switch, keeping dotenv and database untouched.
/// Hoàn tất switch installation có journal, không đụng dotenv hoặc database.
fn publish(store: &Path, home: &Path, root: &Path, selected: &str, key: &str) -> Result<()> {
    version(selected)?;
    let target = store.join("releases").join(selected);
    if target.canonicalize()? != target {
        return Err("Installed release path must not be a symlink".into());
    }
    let manifest = authenticate(&target, key)?;
    if manifest.version != selected {
        return Err("Installed signed version mismatch".into());
    }
    for file in &manifest.files {
        let path = target.join(&file.name);
        let metadata = fs::symlink_metadata(&path)?;
        if !metadata.is_file()
            || metadata.file_type().is_symlink()
            || metadata.len() != file.bytes
            || checksum(&path)? != file.sha256
        {
            return Err("Interrupted installation has invalid executable content".into());
        }
    }
    let layout = Command::new(target.join("forgerust"))
        .arg("distribution-layout")
        .output()?;
    if !layout.status.success() || layout.stdout != b"installation-root-v1\n" {
        return Err("Selected release does not support installation-local binaries; use a compatible installer/release".into());
    }
    let new = store.join(format!(".current-{}", std::process::id()));
    std::os::unix::fs::symlink(format!("releases/{selected}"), &new)?;
    fs::rename(new, store.join("current"))?;
    File::open(store)?.sync_all()?;
    let bin = home.join(".local/bin");
    fs::create_dir_all(&bin)?;
    atomic(
        &bin.join("forgerust"),
        launcher_script(store)?.as_bytes(),
        0o755,
    )?;
    for name in ["forgerust", "forgerust-server"] {
        let temporary = store.join(format!(".{name}-{}", std::process::id()));
        std::os::unix::fs::symlink(format!("current/{name}"), &temporary)?;
        fs::rename(temporary, store.join(name))?;
    }
    let state = serde_json::json!({"current":selected,"previous":null,"project_root":root});
    atomic(
        &store.join("install-state.json"),
        &serde_json::to_vec(&state)?,
        0o600,
    )?;
    atomic(&store.join("install-journal.json"), b"null", 0o600)?;
    Ok(())
}

/// Bind production configuration without changing a project command's working directory.
/// Gắn config production nhưng giữ working directory cho command thao tác project.
fn launcher_script(store: &Path) -> Result<String> {
    let quoted = store
        .to_str()
        .ok_or("Installation path must be UTF-8")?
        .replace('\'', "'\\''");
    Ok(format!(
        "#!/bin/sh\nif [ -z \"${{FORGERUST_CONFIG_FILE+x}}\" ]; then export FORGERUST_CONFIG_FILE='{quoted}/.env'; fi\ncase \"${{1-}}\" in server|start|stop|restart|setup|update|rollback|status|migrate) cd '{quoted}' || exit 1;; esac\nexec '{quoted}/current/forgerust' \"$@\"\n"
    ))
}
/// Run setup after releasing the installation lock so the wizard can obtain it.
/// Chạy setup sau khi nhả installation lock để wizard lấy được khóa.
fn setup(root: &Path, dir: &Path, no_start: bool) -> Result<()> {
    let mut command = Command::new(dir.join("forgerust"));
    command
        .arg("setup")
        .current_dir(root)
        .env("FORGERUST_CONFIG_FILE", root.join(".env"));
    if no_start {
        command.arg("--no-start");
    }
    if !command.status()?.success() {
        return Err("Setup incomplete; rerun forgerust --project-root <path> setup. Configuration and data retained".into());
    }
    Ok(())
}
/// Install authenticated binaries then invoke the Rust setup wizard in the project root.
/// Cài binary đã xác thực rồi gọi wizard setup Rust tại project root.
fn install(options: Options) -> Result<()> {
    if std::env::consts::OS != "linux" || std::env::consts::ARCH != "x86_64" {
        return Err("Supported target: Linux x86_64".into());
    }
    if PUBLIC_KEY.is_empty() {
        return Err("Use a published installer with an embedded trust key".into());
    }
    let root = options
        .project_root
        .unwrap_or(std::env::current_dir()?)
        .canonicalize()?;
    if !root.is_dir() {
        return Err("Project root must be a directory".into());
    }
    let home = PathBuf::from(std::env::var_os("HOME").ok_or("HOME is required")?);
    let store = root.clone();
    if fs::symlink_metadata(&store)?.file_type().is_symlink() {
        return Err("Unsafe installation root".into());
    }
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(store.join("install.lock"))?;
    lock.try_lock()
        .map_err(|_| "Another installation operation is running")?;
    if store.join("install-state.json").try_exists()? {
        return Err(
            "Already installed: use forgerust setup to resume, or forgerust update to upgrade"
                .into(),
        );
    }
    let releases = store.join("releases");
    fs::create_dir_all(&releases)?;
    if fs::symlink_metadata(&releases)?.file_type().is_symlink() {
        return Err("Unsafe release directory".into());
    }
    let stage = releases.join(format!(".installer-{}", std::process::id()));
    fs::create_dir(&stage)?;
    let scratch = Scratch(stage);
    let client = reqwest::blocking::Client::builder()
        .https_only(true)
        .user_agent("ForgeRust-installer")
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(600))
        .build()?;
    let pending = match fs::read(store.join("install-journal.json")) {
        Ok(bytes) => {
            if bytes.len() > 65536 {
                return Err("Invalid install journal".into());
            }
            Some(serde_json::from_slice::<serde_json::Value>(&bytes)?)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    let pending_version = pending
        .as_ref()
        .filter(|v| !v.is_null())
        .map(|v| -> Result<String> {
            if v["project_root"].as_str() != root.to_str() {
                return Err("Pending installation belongs to another project".into());
            }
            Ok(v["version"]
                .as_str()
                .ok_or("Invalid install journal")?
                .to_owned())
        })
        .transpose()?;
    let selected = match pending_version.or(options.version) {
        Some(v) => v,
        None => {
            let path = scratch.0.join("latest.json");
            download(
                &client,
                &format!("https://api.github.com/repos/{REPOSITORY}/releases/latest"),
                &path,
                65536,
            )?;
            let v: serde_json::Value = serde_json::from_slice(&fs::read(path)?)?;
            if v["draft"] != false || v["prerelease"] != false {
                return Err("Latest release must be published stable".into());
            }
            v["tag_name"]
                .as_str()
                .and_then(|v| v.strip_prefix('v'))
                .ok_or("Invalid latest tag")?
                .to_owned()
        }
    };
    version(&selected)?;
    let intent = serde_json::json!({"version":selected,"project_root":root});
    atomic(
        &store.join("install-journal.json"),
        &serde_json::to_vec(&intent)?,
        0o600,
    )?;
    let destination = releases.join(&selected);
    if destination.try_exists()? {
        publish(&store, &home, &root, &selected, PUBLIC_KEY)?;
        drop(lock);
        return setup(&root, &destination, options.no_start);
    }
    let base = format!("https://github.com/{REPOSITORY}/releases/download/v{selected}");
    download(
        &client,
        &format!("{base}/manifest.json"),
        &scratch.0.join("manifest.json"),
        65536,
    )?;
    download(
        &client,
        &format!("{base}/manifest.sig"),
        &scratch.0.join("manifest.sig"),
        64,
    )?;
    let manifest = authenticate(&scratch.0, PUBLIC_KEY)?;
    if manifest.version != selected {
        return Err("Signed version and release tag differ".into());
    }
    for f in &manifest.files {
        let path = scratch.0.join(&f.name);
        download(
            &client,
            &format!("{base}/{}-linux-x86_64", f.name),
            &path,
            f.bytes,
        )?;
        if fs::metadata(&path)?.len() != f.bytes || checksum(&path)? != f.sha256 {
            return Err("Executable checksum mismatch".into());
        }
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    }
    fs::rename(&scratch.0, &destination)?;
    File::open(&releases)?.sync_all()?;
    publish(&store, &home, &root, &selected, PUBLIC_KEY)?;
    drop(lock);
    println!("ForgeRust {selected} installed. Starting local database/Admin setup.");
    setup(&root, &destination, options.no_start)?;
    println!("Setup complete. Add ~/.local/bin to PATH if needed.");
    Ok(())
}
/// Report installation failure without printing project secrets.
/// Báo lỗi cài đặt không in secret dự án.
fn main() {
    if let Err(error) = install(Options::parse()) {
        eprintln!("Installer failed: {error}");
        std::process::exit(1);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    /// Preserve project cwd and explicit config while lifecycle commands select the installation.
    /// Giữ cwd project/config tường minh; command lifecycle chuyển đúng thư mục installation.
    #[test]
    fn launcher_binds_config_and_preserves_project_cwd() {
        let fixture = std::env::temp_dir().join(format!("fr-launcher-{}", std::process::id()));
        let store = fixture.join("install ' $ directory");
        let project = fixture.join("project");
        fs::create_dir_all(store.join("current")).unwrap();
        fs::create_dir_all(&project).unwrap();
        let executable = store.join("current/forgerust");
        fs::write(
            &executable,
            b"#!/bin/sh\nprintf '%s\\n' \"$PWD\" \"$FORGERUST_CONFIG_FILE\" \"$@\"\n",
        )
        .unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
        let launcher = fixture.join("launcher");
        fs::write(&launcher, launcher_script(&store).unwrap()).unwrap();
        let output = Command::new("sh")
            .arg(&launcher)
            .args(["project", "create"])
            .env_remove("FORGERUST_CONFIG_FILE")
            .current_dir(&project)
            .output()
            .unwrap();
        assert!(output.status.success());
        let expected = format!(
            "{}\n{}\nproject\ncreate\n",
            project.display(),
            store.join(".env").display()
        );
        assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
        let output = Command::new("sh")
            .arg(&launcher)
            .args(["server", "restart"])
            .env("FORGERUST_CONFIG_FILE", "custom-config")
            .current_dir(&project)
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            format!("{}\ncustom-config\nserver\nrestart\n", store.display())
        );
        fs::remove_dir_all(fixture).unwrap();
    }
    /// Keep release selection distinct from Clap's automatic version flag.
    /// Giữ chọn release riêng với flag version tự động của Clap.
    #[test]
    fn installer_command_contract() {
        let options =
            Options::try_parse_from(["forgerust-installer", "--version", "1.0.0", "--no-start"])
                .unwrap();
        assert_eq!(options.version.as_deref(), Some("1.0.0"));
        assert!(options.no_start);
        assert_eq!(
            Options::try_parse_from(["forgerust-installer", "--help"])
                .err()
                .unwrap()
                .kind(),
            clap::error::ErrorKind::DisplayHelp
        );
    }
    /// Reject release path injection before constructing any target.
    /// Từ chối path injection version trước khi tạo target.
    #[test]
    fn version_guards() {
        assert!(version("1.0.0").is_ok());
        for v in ["../1.0.0", "01.0.0", "1.0.0+build", "1.0.0\n"] {
            assert!(version(v).is_err());
        }
    }
    /// Reject escaping or duplicate executable names after authentication.
    /// Từ chối tên executable thoát root hoặc trùng sau xác thực.
    #[test]
    fn layout_guards() {
        let value = serde_json::json!({"schema_version":1,"version":"1.0.0","target":"x86_64-unknown-linux-gnu","commit":"a".repeat(40),"schema_sha256":format!("sha256:{}","a".repeat(64)),"files":[{"name":"forgerust","bytes":1,"sha256":format!("sha256:{}","b".repeat(64))},{"name":"forgerust-server","bytes":1,"sha256":format!("sha256:{}","b".repeat(64))}]});
        let mut manifest: Manifest = serde_json::from_value(value).unwrap();
        assert!(manifest.validate().is_ok());
        manifest.files[0].name = "../evil".into();
        assert!(manifest.validate().is_err());
        manifest.files[0].name = "forgerust-server".into();
        assert!(manifest.validate().is_err());
    }
    /// Reconcile an interrupted switch only after checking signatures and executable bytes.
    /// Đối soát switch gián đoạn chỉ sau khi kiểm tra chữ ký và byte executable.
    #[test]
    fn signed_install_recovery_and_tamper() {
        let root = std::env::temp_dir().join(format!(
            "fr-rust-install-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let home = root.join("home");
        let project = root.join("project");
        let store = project.clone();
        let target = store.join("releases/1.0.0");
        fs::create_dir_all(&target).unwrap();
        fs::write(project.join(".env"), b"AUTH_JWT_SECRET=preserved\n").unwrap();
        let private = root.join("key.pem");
        assert!(
            Command::new("openssl")
                .args(["genpkey", "-algorithm", "Ed25519", "-out"])
                .arg(&private)
                .stderr(Stdio::null())
                .status()
                .unwrap()
                .success()
        );
        let public = Command::new("openssl")
            .args(["pkey", "-in"])
            .arg(&private)
            .arg("-pubout")
            .output()
            .unwrap();
        let key = String::from_utf8(public.stdout).unwrap();
        for name in ["forgerust", "forgerust-server"] {
            fs::write(
                target.join(name),
                b"#!/bin/sh\nprintf 'installation-root-v1\\n'\n",
            )
            .unwrap();
            fs::set_permissions(target.join(name), fs::Permissions::from_mode(0o755)).unwrap();
        }
        let value = serde_json::json!({"schema_version":1,"version":"1.0.0","target":"x86_64-unknown-linux-gnu","commit":"a".repeat(40),"schema_sha256":format!("sha256:{}","a".repeat(64)),"files":[{"name":"forgerust","bytes":fs::metadata(target.join("forgerust")).unwrap().len(),"sha256":checksum(&target.join("forgerust")).unwrap()},{"name":"forgerust-server","bytes":fs::metadata(target.join("forgerust-server")).unwrap().len(),"sha256":checksum(&target.join("forgerust-server")).unwrap()}]});
        fs::write(
            target.join("manifest.json"),
            serde_json::to_vec(&value).unwrap(),
        )
        .unwrap();
        assert!(
            Command::new("openssl")
                .args(["pkeyutl", "-sign", "-rawin", "-inkey"])
                .arg(&private)
                .arg("-in")
                .arg(target.join("manifest.json"))
                .arg("-out")
                .arg(target.join("manifest.sig"))
                .status()
                .unwrap()
                .success()
        );
        publish(&store, &home, &project, "1.0.0", &key).unwrap();
        assert_eq!(
            fs::read_link(store.join("current")).unwrap(),
            PathBuf::from("releases/1.0.0")
        );
        assert_eq!(
            fs::read_link(project.join("forgerust")).unwrap(),
            PathBuf::from("current/forgerust")
        );
        assert_eq!(
            fs::read_link(project.join("forgerust-server")).unwrap(),
            PathBuf::from("current/forgerust-server")
        );
        let launcher = fs::read_to_string(home.join(".local/bin/forgerust")).unwrap();
        assert!(launcher.contains("FORGERUST_CONFIG_FILE"));
        assert!(launcher.contains(project.to_str().unwrap()));
        assert!(!home.join(".local/share/forgerust").exists());
        assert_eq!(
            fs::read(project.join(".env")).unwrap(),
            b"AUTH_JWT_SECRET=preserved\n"
        );
        publish(&store, &home, &project, "1.0.0", &key).unwrap();
        fs::write(target.join("forgerust"), b"tampered-binary").unwrap();
        assert!(publish(&store, &home, &project, "1.0.0", &key).is_err());
        let mut bytes = fs::read(target.join("manifest.json")).unwrap();
        bytes.push(b' ');
        fs::write(target.join("manifest.json"), bytes).unwrap();
        assert!(authenticate(&target, &key).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
