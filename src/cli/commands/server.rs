//! Local detached server lifecycle and foreground log following across restarts.
//! Lifecycle server nền và theo dõi log foreground xuyên các lần restart.

use std::{
    collections::HashSet,
    fs,
    net::{SocketAddr, TcpStream, ToSocketAddrs},
    os::unix::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Start and follow logs, or manage the detached server without interrupting log readers.
/// Start và xem log, hoặc quản lý server nền mà không ngắt các terminal đọc log.
pub fn execute(command: Option<crate::cli::command::ServerCommand>) -> Result<()> {
    match command.unwrap_or(crate::cli::command::ServerCommand::Status) {
        crate::cli::command::ServerCommand::Launch => start_detached(),
        crate::cli::command::ServerCommand::Start => {
            {
                let _guard = lifecycle_lock()?;
                start()?;
            }
            follow_logs()
        }
        crate::cli::command::ServerCommand::Restart => {
            let _guard = lifecycle_lock()?;
            stop()?;
            start()
        }
        crate::cli::command::ServerCommand::Stop => {
            let _guard = lifecycle_lock()?;
            stop()
        }
        crate::cli::command::ServerCommand::Status => {
            let _guard = lifecycle_lock()?;
            status()
        }
    }
}

/// Serialize lifecycle commands without keeping the lock in the foreground log viewer.
/// Tuần tự hóa lệnh lifecycle, không giữ khóa khi terminal chỉ xem log.
fn lifecycle_lock() -> Result<fs::File> {
    let path = pid_path().with_extension("lock");
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)?;
    file.lock()?;
    Ok(file)
}

/// Resolve only a loopback address for managing a local server process.
/// Chỉ resolve địa chỉ loopback để quản lý process server cục bộ.
fn server_address() -> Result<SocketAddr> {
    let url = reqwest::Url::parse(&crate::config::local_server_url()?)?;
    let address = (
        url.host_str().ok_or("missing server host")?,
        url.port_or_known_default().ok_or("missing server port")?,
    )
        .to_socket_addrs()?
        .find(|address| address.ip().is_loopback())
        .ok_or("server lifecycle requires a loopback address")?;
    Ok(address)
}

/// Identify one live process generation, excluding zombies and recycled PIDs.
/// Nhận diện một thế hệ process còn sống, loại zombie và PID tái sử dụng.
fn process_generation(pid: u32) -> Option<u64> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let (_, fields) = stat.rsplit_once(") ")?;
    let fields: Vec<_> = fields.split_whitespace().collect();
    if matches!(fields.first().copied(), Some("Z" | "X")) {
        return None;
    }
    fields.get(19)?.parse().ok()
}

/// Check that this process owns a listening socket on the requested port.
/// Kiểm tra process này sở hữu socket listen trên port yêu cầu.
fn owns_listener(pid: u32, port: u16) -> bool {
    let Ok(entries) = fs::read_dir(format!("/proc/{pid}/fd")) else {
        return false;
    };
    let sockets: HashSet<_> = entries
        .flatten()
        .filter_map(|entry| fs::read_link(entry.path()).ok())
        .filter_map(|link| {
            link.to_str()
                .and_then(|value| value.strip_prefix("socket:["))
                .and_then(|value| value.strip_suffix(']'))
                .map(str::to_owned)
        })
        .collect();
    ["tcp", "tcp6"].iter().any(|table| {
        fs::read_to_string(format!("/proc/{pid}/net/{table}")).is_ok_and(|table| {
            table.lines().skip(1).any(|line| {
                let fields: Vec<_> = line.split_whitespace().collect();
                fields.get(3) == Some(&"0A")
                    && fields
                        .get(1)
                        .and_then(|local| local.rsplit_once(':'))
                        .and_then(|(_, value)| u16::from_str_radix(value, 16).ok())
                        == Some(port)
                    && fields.get(9).is_some_and(|inode| sockets.contains(*inode))
            })
        })
    })
}

/// Verify executable and working root before adopting an unrecorded or legacy server PID.
/// Xác minh executable và working root trước khi nhận quản lý PID server cũ/chưa ghi.
fn matches_server(pid: u32) -> bool {
    let Ok(root) = std::env::current_dir().and_then(fs::canonicalize) else {
        return false;
    };
    if fs::read_link(format!("/proc/{pid}/cwd")).ok() != Some(root) {
        return false;
    }
    let Ok(binary) = fs::canonicalize(server_binary()) else {
        return false;
    };
    if fs::read_link(format!("/proc/{pid}/exe")).is_ok_and(|exe| {
        exe.to_string_lossy().trim_end_matches(" (deleted)") == binary.to_string_lossy()
    }) {
        return true;
    }
    fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|args| {
        args.split(|byte| *byte == 0)
            .take(2)
            .any(|arg| arg == binary.as_os_str().as_encoded_bytes())
    })
}

/// Record process start time alongside its PID using an atomic replacement.
/// Ghi thời điểm bắt đầu process cùng PID bằng thay file nguyên tử.
fn record_pid(pid: u32) -> Result<()> {
    let generation = process_generation(pid).ok_or("server process exited before registration")?;
    let path = pid_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension("pid.new");
    fs::write(&temporary, format!("{pid} {generation}"))?;
    fs::rename(temporary, path)?;
    Ok(())
}

/// Follow the log filename across server replacement, truncation and rotation.
/// Theo dõi tên file log xuyên thay process server, truncate và xoay log.
fn follow_logs() -> Result<()> {
    let log = std::env::current_dir()?.join(".forgerust/log/forgerust-server.log");
    println!(
        "Following {} (Ctrl+C: stop viewing; server keeps running)",
        log.display()
    );
    // Replacing the CLI avoids leaving a tail child when Ctrl+C closes this viewer.
    // Thay process CLI để không để sót process tail khi Ctrl+C đóng trình xem.
    Err(Command::new("tail")
        .args([
            "--follow=name",
            "--retry",
            "--sleep-interval=0.2",
            "--max-unchanged-stats=1",
            "-n",
            "50",
            "--",
        ])
        .arg(log)
        .exec()
        .into())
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
    process_generation(pid).is_some()
}

/// Read the CLI-owned server pid if its process still exists.
/// Đọc PID server do CLI quản lý nếu process vẫn tồn tại.
fn owned_pid() -> Result<Option<u32>> {
    let path = pid_path();
    match fs::read_to_string(&path) {
        Ok(value) => {
            let fields: Vec<_> = value.split_whitespace().collect();
            if let Some(pid) = fields.first().and_then(|value| value.parse::<u32>().ok()) {
                if alive(pid) {
                    let generation = fields.get(1).and_then(|value| value.parse::<u64>().ok());
                    if !matches_server(pid)
                        || (fields.len() > 1 && generation != process_generation(pid))
                    {
                        return Err(format!("PID file does not match the server process {pid}; refusing to signal it").into());
                    }
                    record_pid(pid)?;
                    return Ok(Some(pid));
                }
            }
            fs::remove_file(&path)?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let address = server_address()?;
    let mut candidates = fs::read_dir("/proc")?
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
        .filter(|pid| alive(*pid) && matches_server(*pid) && owns_listener(*pid, address.port()));
    let candidate = candidates.next();
    if candidates.next().is_some() {
        return Err("multiple matching servers; refusing ambiguous lifecycle operation".into());
    }
    if let Some(pid) = candidate {
        record_pid(pid)?;
    }
    Ok(candidate)
}

/// Start one detached server and persist its PID for later CLI lifecycle commands.
/// Khởi động một server tách nền và lưu PID để CLI quản lý lifecycle sau đó.
/// Allow database and registry initialization up to sixty seconds before rejecting startup.
/// Chờ tối đa sáu mươi giây cho database và registry khởi tạo trước khi từ chối startup.
fn start() -> Result<()> {
    if let Some(pid) = owned_pid()? {
        println!("Server already running: {pid}");
        return Ok(());
    }
    let address = server_address()?;
    if TcpStream::connect_timeout(&address, Duration::from_millis(100)).is_ok() {
        return Err(
            format!("{address} is occupied by an unmanaged process; no server started").into(),
        );
    }
    let path = pid_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut child = Command::new("setsid")
        .arg(server_binary())
        .env(
            "FORGERUST_CONFIG_FILE",
            std::env::var_os("FORGERUST_CONFIG_FILE")
                .map(PathBuf::from)
                .unwrap_or(std::env::current_dir()?.join(".env")),
        )
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let pid = child.id();
    record_pid(pid)?;
    let mut ready = false;
    let startup_timeout = Duration::from_secs(60);
    let deadline = Instant::now() + startup_timeout;
    while Instant::now() < deadline {
        if let Some(status) = child.try_wait()? {
            fs::remove_file(&path)?;
            return Err(
                format!("server exited during startup ({status}); check server log").into(),
            );
        }
        if owns_listener(pid, address.port())
            && TcpStream::connect_timeout(&address, Duration::from_millis(100)).is_ok()
        {
            ready = true;
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    if !ready {
        let _ = child.kill();
        let _ = child.wait();
        fs::remove_file(path)?;
        return Err(format!(
            "server {pid} did not own a ready listener at {address} after {}s; child stopped; check .forgerust/log/forgerust-server.log for database/registry startup errors",
            startup_timeout.as_secs()
        )
        .into());
    }
    println!("Server started and listening on {address} (PID {pid})");
    Ok(())
}

/// Signal the owned server and wait for shutdown before clearing its PID file.
/// Gửi signal server sở hữu và đợi dừng trước khi xóa PID file.
fn stop() -> Result<()> {
    let Some(pid) = owned_pid()? else {
        println!("Server is not managed by this CLI");
        return Ok(());
    };
    let status = Command::new("kill").arg(pid.to_string()).status()?;
    if !status.success() {
        return Err(format!("failed to stop server {pid}").into());
    }
    for _ in 0..350 {
        let state = fs::read_to_string(format!("/proc/{pid}/stat")).ok();
        let stopped = state.as_deref().is_none_or(|stat| {
            stat.rsplit_once(") ")
                .is_some_and(|(_, fields)| fields.starts_with('Z'))
        });
        if stopped {
            fs::remove_file(pid_path())?;
            println!("Server stopped: {pid}");
            return Ok(());
        }
        thread::sleep(Duration::from_millis(100));
    }
    Err(
        format!("server {pid} has not stopped after 35 seconds; PID retained, restart aborted")
            .into(),
    )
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

/// Start without entering the log follower, retaining lifecycle serialization.
/// Khởi động không vào log follower, giữ tuần tự hóa lifecycle.
pub(crate) fn start_detached() -> Result<()> {
    let _guard = lifecycle_lock()?;
    start()
}
/// Return whether this root has a managed live server, rejecting ambiguous ownership.
/// Trả server đang chạy được quản lý của root, từ chối ownership mơ hồ.
pub(crate) fn managed_running() -> Result<bool> {
    let _guard = lifecycle_lock()?;
    Ok(owned_pid()?.is_some())
}
