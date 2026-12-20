//! Local ForgeRust server lifecycle commands.
//! Lệnh lifecycle server ForgeRust cục bộ.

use std::{
    fs,
    net::TcpStream,
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::Duration,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Start, stop, restart or inspect the server owned by this CLI.
/// Khởi động, dừng, restart hoặc kiểm tra server do CLI này quản lý.
pub fn execute(command: Option<crate::cli::command::ServerCommand>) -> Result<()> {
    match command.unwrap_or(crate::cli::command::ServerCommand::Status) {
        crate::cli::command::ServerCommand::Start => start(),
        crate::cli::command::ServerCommand::Restart => {
            let _ = stop();
            start()
        }
        crate::cli::command::ServerCommand::Stop => stop(),
        crate::cli::command::ServerCommand::Status => status(),
    }
}

/// Resolve the CLI-owned pid file without using a project workspace file.
/// Lấy pid file do CLI quản lý, không dùng file workspace của project.
fn pid_path() -> PathBuf {
    std::env::var_os("FORGERUST_SERVER_PID_FILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(".forgerust/tmp/server.pid"))
}

/// Resolve the server executable explicitly or beside the current CLI binary.
/// Tìm binary server rõ ràng hoặc cạnh binary CLI hiện tại.
fn server_binary() -> PathBuf {
    if let Some(path) = std::env::var_os("FORGERUST_SERVER_BIN") {
        return PathBuf::from(path);
    }
    let sibling = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(|dir| dir.join("forgerust-server")))
        .unwrap_or_else(|| PathBuf::from("forgerust-server"));
    if sibling.exists() {
        sibling
    } else {
        PathBuf::from("target/debug/forgerust-server")
    }
}

/// Check whether a process is alive without sending a signal.
/// Kiểm tra process còn sống mà không gửi signal.
fn alive(pid: u32) -> bool {
    std::path::Path::new(&format!("/proc/{pid}"))
        .try_exists()
        .unwrap_or(false)
}

/// Read the CLI-owned server pid if its process still exists.
/// Đọc PID server do CLI quản lý nếu process vẫn tồn tại.
fn owned_pid() -> Result<Option<u32>> {
    let path = pid_path();
    let Ok(value) = fs::read_to_string(&path) else {
        return Ok(None);
    };
    let Ok(pid) = value.trim().parse::<u32>() else {
        let _ = fs::remove_file(path);
        return Ok(None);
    };
    if alive(pid) {
        Ok(Some(pid))
    } else {
        let _ = fs::remove_file(path);
        Ok(None)
    }
}

/// Start one detached server and persist its PID for later CLI lifecycle commands.
/// Khởi động một server tách nền và lưu PID để CLI quản lý lifecycle sau đó.
fn start() -> Result<()> {
    if let Some(pid) = owned_pid()? {
        println!("Server already running: {pid}");
        return Ok(());
    }
    let path = pid_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let child = Command::new("setsid")
        .arg(server_binary())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let pid = child.id();
    fs::write(&path, pid.to_string())?;
    let mut ready = false;
    for _ in 0..50 {
        if TcpStream::connect_timeout(
            &"127.0.0.1:3300".parse().expect("static server address"),
            Duration::from_millis(100),
        )
        .is_ok()
        {
            ready = true;
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    if !ready {
        let _ = fs::remove_file(path);
        return Err(format!("server process {pid} started but port 3300 is not ready").into());
    }
    println!("Server started and listening on 127.0.0.1:3300 (PID {pid})");
    Ok(())
}

/// Stop only the server process recorded by this CLI and clear its PID file.
/// Chỉ dừng server ghi trong PID file của CLI và xóa PID file.
fn stop() -> Result<()> {
    let Some(pid) = owned_pid()? else {
        println!("Server is not managed by this CLI");
        return Ok(());
    };
    let status = Command::new("kill").arg(pid.to_string()).status()?;
    let _ = fs::remove_file(pid_path());
    if !status.success() {
        return Err(format!("failed to stop server {pid}").into());
    }
    println!("Server stopped: {pid}");
    Ok(())
}

/// Report the CLI-owned server state without changing any process.
/// Báo trạng thái server do CLI quản lý mà không thay đổi process.
fn status() -> Result<()> {
    match owned_pid()? {
        Some(pid) => println!("Server: active\nPID: {pid}"),
        None => println!("Server: not managed by this CLI"),
    }
    Ok(())
}
