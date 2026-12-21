//! Transactional binary updates with authenticated rollback and a durable recovery journal.
//! Nâng binary có journal phục hồi bền vững và rollback xác thực.
use super::{
    PUBLIC_KEY, REPOSITORY, Result,
    manifest::{self, Manifest},
};
use crate::modules::files::{
    checksum,
    distribution::{DistributionFiles, atomic},
};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    current: String,
    previous: Option<String>,
    project_root: PathBuf,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    old: State,
    next: String,
    was_running: bool,
    phase: String,
}
/// Remove incomplete downloads on every return path, including validation failure.
/// Xóa download chưa hoàn tất trên mọi nhánh trả kết quả, gồm lỗi validation.
struct Scratch(PathBuf);
impl Drop for Scratch {
    /// Best-effort cleanup affects only a freshly generated staging directory.
    /// Dọn best-effort chỉ tác động staging directory vừa sinh.
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
/// Read strictly scoped installation metadata before selecting any binary.
/// Đọc metadata installation đúng scope trước khi chọn binary.
fn state(store: &DistributionFiles) -> Result<State> {
    let state: State = serde_json::from_slice(
        &store
            .read("install-state.json")?
            .ok_or("No managed installation; run the installer first")?,
    )?;
    manifest::version(&state.current)?;
    if let Some(v) = &state.previous {
        manifest::version(v)?;
    }
    if state.project_root.canonicalize()? != std::env::current_dir()?.canonicalize()? {
        return Err("Run from the installation project root (or pass --project-root)".into());
    }
    Ok(state)
}
/// Persist a journal transition before changing a process or symlink.
/// Lưu bước journal trước khi đổi process hoặc symlink.
fn journal(store: &DistributionFiles, value: &Journal) -> Result<()> {
    store.write("update-journal.json", &serde_json::to_vec(value)?)?;
    Ok(())
}
/// Run a verified companion CLI with explicit root/config and selected sibling server.
/// Chạy CLI đã xác minh với root/config tường minh và sibling server đã chọn.
fn command(dir: &Path, root: &Path, args: &[&str]) -> Result<()> {
    let output = Command::new(dir.join("forgerust"))
        .args(args)
        .current_dir(root)
        .env("FORGERUST_CONFIG_FILE", root.join(".env"))
        .env("FORGERUST_SERVER_BIN", dir.join("forgerust-server"))
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "Release operation {} failed ({}); inspect project server log and schema compatibility",
            args.first().copied().unwrap_or("unknown"),
            output.status
        )
        .into());
    }
    Ok(())
}
/// Check a local health response identifies the selected release and connected database.
/// Kiểm tra health cục bộ định danh đúng release và database đã kết nối.
pub(super) async fn health(expected: &str) -> Result<()> {
    let base = crate::config::local_server_url()?;
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(2))
        .build()?;
    let url = url::Url::parse(&base)?;
    let host = url.host_str().ok_or("Missing server host")?;
    if host != "localhost"
        && !host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
    {
        return Err("Update health check requires a local server".into());
    }
    for _ in 0..60 {
        if let Ok(response) = client.get(format!("{base}/api/health/ready")).send().await {
            if response.status().is_success() {
                if let Ok(bytes) = response.bytes().await {
                    if bytes.len() < 16384 {
                        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                            if v["status"] == "ready" && v["version"] == expected {
                                return Ok(());
                            }
                        }
                    }
                }
            }
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    Err("New server did not report the expected ready version; recovery required".into())
}
/// Reject long-lived release processes that cannot yet be drained safely by this updater.
/// Từ chối process release chạy dài chưa thể drain an toàn bởi updater.
fn workers_stopped(store: &DistributionFiles) -> Result<()> {
    for item in std::fs::read_dir("/proc")?.flatten() {
        if item
            .file_name()
            .to_str()
            .and_then(|v| v.parse::<u32>().ok())
            .is_none()
        {
            continue;
        }
        let Ok(exe) = std::fs::read_link(item.path().join("exe")) else {
            continue;
        };
        if !exe.starts_with(&store.0) {
            continue;
        }
        if exe
            .file_name()
            .is_some_and(|name| name == "forgerust-server")
            && std::fs::read_link(item.path().join("cwd")).ok()
                != Some(std::env::current_dir()?.canonicalize()?)
        {
            return Err("Another project server uses this installation; stop it before upgrading shared binaries".into());
        }
        let Ok(args) = std::fs::read(item.path().join("cmdline")) else {
            continue;
        };
        if args
            .split(|b| *b == 0)
            .any(|s| matches!(s, b"worker" | b"mcp-server"))
        {
            return Err("Stop installation workers/MCP servers before update; active process versions must not be mixed".into());
        }
    }
    Ok(())
}
/// Reverify a saved release in a fresh scratch directory.
/// Xác minh lại release đã lưu trong scratch mới.
fn saved(store: &DistributionFiles, value: &str) -> Result<(PathBuf, Manifest)> {
    manifest::version(value)?;
    let dir = store.0.join("releases").join(value);
    if dir.canonicalize()? != dir {
        return Err("Installed release path must not be a symlink".into());
    }
    let scratch = Scratch(store.stage(value)?);
    let verified = manifest::installed(&dir, &scratch.0)?;
    if verified.version != value {
        return Err("Installed release version mismatch".into());
    }
    Ok((dir, verified))
}
/// Restore the old authenticated release after an interrupted switch, only if schema still matches.
/// Khôi phục release cũ đã xác thực sau switch gián đoạn, chỉ khi schema còn tương thích.
async fn recover(store: &DistributionFiles) -> Result<()> {
    let Some(bytes) = store.read("update-journal.json")? else {
        return Ok(());
    };
    let v: serde_json::Value = serde_json::from_slice(&bytes)?;
    if v.is_null() {
        return Ok(());
    }
    let j: Journal = serde_json::from_value(v)?;
    manifest::version(&j.next)?;
    if !matches!(
        j.phase.as_str(),
        "prepared" | "stopped" | "switching" | "switched"
    ) {
        return Err("Unknown update recovery phase; journal retained".into());
    }
    if j.old.project_root.canonicalize()? != std::env::current_dir()?.canonicalize()? {
        return Err("Pending recovery belongs to another project".into());
    }
    let (old, _) = saved(store, &j.old.current)?;
    command(&old, &j.old.project_root, &["distribution-verify-schema"])?;
    // Stop only a managed listener. The selected CLI checks ownership before signalling.
    // Chỉ dừng listener được quản lý; CLI kiểm tra ownership trước khi signal.
    let selected = store.0.join("current").canonicalize()?;
    let next = store.0.join("releases").join(&j.next);
    let stop_dir = if selected == old {
        old.clone()
    } else if selected == next {
        saved(store, &j.next)?.0
    } else {
        return Err("Current release does not match recovery journal; no process stopped".into());
    };
    command(&stop_dir, &j.old.project_root, &["stop"])?;
    store.switch(&j.old.current)?;
    store.write("install-state.json", &serde_json::to_vec(&j.old)?)?;
    if j.was_running {
        command(&old, &j.old.project_root, &["server", "launch"])?;
        health(&j.old.current).await?;
    }
    store.write("update-journal.json", b"null")?;
    println!("Recovered previous release {}", j.old.current);
    Ok(())
}
/// Switch two binaries transactionally, retaining recovery information until health is confirmed.
/// Chuyển hai binary có transaction, giữ recovery tới khi xác nhận health.
async fn activate(
    store: &DistributionFiles,
    old: State,
    next: &Manifest,
    dir: &Path,
) -> Result<()> {
    if store.0.canonicalize()? == old.project_root.canonicalize()? {
        require_local_layout(dir)?;
    }
    workers_stopped(store)?;
    let (_, previous) = saved(store, &old.current)?;
    // Exact schema compatibility is the initial policy. Cross-schema updates require a future
    // reviewed expand/contract declaration; never assume that newer DDL is rollback-compatible.
    // Policy đầu là schema chính xác; thay DDL cần khai báo expand/contract đã review riêng.
    if previous.schema_sha256 != next.schema_sha256 {
        return Err("Schema-changing update is not automatically rollback-safe; this release requires a reviewed migration rollout".into());
    }
    command(dir, &old.project_root, &["distribution-verify-schema"])?;
    let running = crate::cli::commands::server::managed_running()?;
    let mut j = Journal {
        old: old.clone(),
        next: next.version.clone(),
        was_running: running,
        phase: "prepared".into(),
    };
    journal(store, &j)?;
    let result = async {
        if running {
            command(
                &store.0.join("releases").join(&old.current),
                &old.project_root,
                &["stop"],
            )?;
        }
        j.phase = "stopped".into();
        journal(store, &j)?;
        command(dir, &old.project_root, &["migrate"])?;
        j.phase = "switching".into();
        journal(store, &j)?;
        store.switch(&next.version)?;
        j.phase = "switched".into();
        journal(store, &j)?;
        if running {
            command(dir, &old.project_root, &["server", "launch"])?;
            health(&next.version).await?;
        }
        let new = State {
            current: next.version.clone(),
            previous: Some(old.current.clone()),
            project_root: old.project_root.clone(),
        };
        store.write("install-state.json", &serde_json::to_vec(&new)?)?;
        store.write("update-journal.json", b"null")?;
        Ok::<(), Box<dyn std::error::Error>>(())
    }
    .await;
    if let Err(error) = result {
        eprintln!("Update failed; restoring previous release.");
        if let Err(recovery) = recover(store).await {
            return Err(
                format!("{error}; recovery incomplete: {recovery}. Journal retained").into(),
            );
        }
        return Err(error);
    }
    println!("Installed ForgeRust {}", next.version);
    Ok(())
}

/// Refuse releases that cannot operate an installation-local store before stopping the server.
/// Từ chối release không hỗ trợ kho tại installation trước khi dừng server.
fn require_local_layout(dir: &Path) -> Result<()> {
    let output = Command::new(dir.join("forgerust"))
        .arg("distribution-layout")
        .output()?;
    if !output.status.success() || output.stdout != b"installation-root-v1\n" {
        return Err("Target release does not support installation-local binaries; update/rollback refused before stopping server".into());
    }
    Ok(())
}
/// Download a signed GitHub release before stopping any managed process.
/// Tải release GitHub có chữ ký trước khi dừng process được quản lý.
pub(crate) async fn update(value: Option<String>, check: bool) -> Result<()> {
    manifest::target()?;
    let store = if check {
        DistributionFiles::existing()?
    } else {
        DistributionFiles::open()?
    };
    let _lock = if check { None } else { Some(store.lock()?) };
    // Check-only never repairs an interrupted installation or switches binaries.
    // Check-only không phục hồi installation gián đoạn hoặc chuyển binary.
    if !check {
        recover(&store).await?;
    }
    let old = state(&store)?;
    let requested = match value {
        Some(v) => {
            manifest::version(&v)?;
            v
        }
        None => {
            let bytes = manifest::download(
                &format!("https://api.github.com/repos/{REPOSITORY}/releases/latest"),
                65536,
            )
            .await?;
            let info: serde_json::Value = serde_json::from_slice(&bytes)?;
            if info["draft"] != false || info["prerelease"] != false {
                return Err("Latest release must be published stable".into());
            }
            info["tag_name"]
                .as_str()
                .and_then(|v| v.strip_prefix('v'))
                .ok_or("Invalid latest release tag")?
                .to_owned()
        }
    };
    let next = manifest::version(&requested)?;
    println!("Installed: {}; available: {requested}", old.current);
    if next <= manifest::version(&old.current)? {
        println!("No newer release; use rollback for an older installed version.");
        return Ok(());
    }
    if check {
        return Ok(());
    }
    if store.0.join("releases").join(&requested).try_exists()? {
        let (dir, manifest) = saved(&store, &requested)?;
        return activate(&store, old, &manifest, &dir).await;
    }
    let scratch = Scratch(store.stage(&requested)?);
    let base = format!("https://github.com/{REPOSITORY}/releases/download/v{requested}");
    let bytes = manifest::download(&format!("{base}/manifest.json"), 65536).await?;
    let sig = manifest::download(&format!("{base}/manifest.sig"), 64).await?;
    let manifest = manifest::verify(&scratch.0, &bytes, &sig, PUBLIC_KEY)?;
    if manifest.version != requested {
        return Err("Release tag and signed version differ".into());
    }
    for file in &manifest.files {
        let bytes = manifest::download(
            &format!("{base}/{}-linux-x86_64", file.name),
            file.bytes as usize,
        )
        .await?;
        if bytes.len() as u64 != file.bytes || checksum::calculate(&bytes) != file.sha256 {
            return Err("Downloaded executable checksum mismatch".into());
        }
        atomic(&scratch.0.join(&file.name), &bytes, 0o755)?;
    }
    let dir = store.publish(&scratch.0, &requested)?;
    activate(&store, old, &manifest, &dir).await
}
/// Roll back to an authenticated installed release without downloading or resetting project data.
/// Rollback release đã cài có xác thực, không download hoặc reset dữ liệu dự án.
pub(crate) async fn rollback(value: Option<String>) -> Result<()> {
    let store = DistributionFiles::open()?;
    let _lock = store.lock()?;
    recover(&store).await?;
    let old = state(&store)?;
    let target = value
        .or_else(|| old.previous.clone())
        .ok_or("No previous installed release")?;
    if manifest::version(&target)? >= manifest::version(&old.current)? {
        return Err("Rollback requires an older installed version".into());
    }
    let (dir, manifest) = saved(&store, &target)?;
    activate(&store, old, &manifest, &dir).await
}
