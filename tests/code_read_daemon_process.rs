//! Real-process acceptance for the bounded code-read daemon and bridge.
//! Kiểm thử process thật cho daemon và bridge code-read bounded.

use std::{error::Error, path::PathBuf, process::Output, time::Duration};

use forgerust::{
    config::Settings,
    infrastructure::database::{migration::run_migrations, pool::create_pool},
    modules::files::service::FileService,
};
use serde_json::{Value, json};
use sqlx::MySqlPool;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::UnixStream,
    process::{Child, Command},
    time::{sleep, timeout},
};
use uuid::Uuid;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

/// Create a disposable registered project whose files remain behind FileService.
/// Tạo project disposable đã đăng ký, mọi file vẫn đi qua FileService.
async fn project(pool: &MySqlPool, files: &FileService, content: &[u8]) -> TestResult<u64> {
    let name = format!("daemon-r4-{}", Uuid::new_v4().simple());
    let root = std::env::current_dir()?.join(".forgerust/tmp").join(&name);
    let id = sqlx::query(
        "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES (?,?,?,TRUE,'active')",
    )
    .bind(&name)
    .bind(&name)
    .bind(root.to_string_lossy().as_ref())
    .execute(pool)
    .await?
    .last_insert_id();
    files.create_project_root(id).await?;
    let written = files.write_file(id, "src/shared.rs", content, None).await?;
    sqlx::query(
        "INSERT INTO code_index_files (project_id,path,language,sha256,size_bytes,indexed_at,index_version) VALUES (?,?,?, ?, ?, CURRENT_TIMESTAMP(6),1)",
    )
    .bind(id)
    .bind("src/shared.rs")
    .bind("rust")
    .bind(&written.checksum)
    .bind(written.bytes_written as u64)
    .execute(pool)
    .await?;
    Ok(id)
}

/// Remove disposable project rows and roots after process acceptance.
/// Xóa row và root project disposable sau kiểm thử process.
async fn cleanup(pool: &MySqlPool, files: &FileService, ids: &[u64]) -> TestResult {
    for id in ids {
        let _ = files.remove_project_root(*id).await;
        sqlx::query("DELETE FROM projects WHERE id=?")
            .bind(id)
            .execute(pool)
            .await?;
    }
    Ok(())
}

/// Start the real daemon binary and wait for its owner-only socket.
/// Khởi động binary daemon thật và chờ socket owner-only xuất hiện.
async fn start_daemon(project_id: u64, socket: &str) -> TestResult<Child> {
    let child = Command::new(env!("CARGO_BIN_EXE_forgerust"))
        .args([
            "mcp",
            "daemon",
            "--project-id",
            &project_id.to_string(),
            "--socket",
            socket,
        ])
        .env("FORGERUST_CODE_READ_DAEMON_TEST_TIMEOUT_MS", "50")
        .current_dir(std::env::current_dir()?)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let path = PathBuf::from(socket);
    for _ in 0..50 {
        if path.exists() && UnixStream::connect(&path).await.is_ok() {
            return Ok(child);
        }
        sleep(Duration::from_millis(20)).await;
    }
    Err("daemon readiness timeout".into())
}

/// Run one independent bridge child process and parse its bounded JSON result.
/// Chạy một process bridge độc lập và parse JSON bounded trả về.
async fn bridge(project_id: u64, socket: &str, request: Value) -> TestResult<(Output, Value)> {
    let request = serde_json::to_string(&request)?;
    let output = timeout(
        Duration::from_secs(10),
        Command::new(env!("CARGO_BIN_EXE_forgerust"))
            .args([
                "mcp",
                "bridge",
                "--project-id",
                &project_id.to_string(),
                "--socket",
                socket,
                "--request",
                &request,
            ])
            .current_dir(std::env::current_dir()?)
            .output(),
    )
    .await??;
    let value = serde_json::from_slice::<Value>(&output.stdout).map_err(|error| {
        format!(
            "bridge failed status={} stdout={} stderr={} parse={error}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })?;
    Ok((output, value))
}

/// Send SIGTERM and require bounded daemon exit plus socket cleanup.
/// Gửi SIGTERM và yêu cầu daemon thoát bounded cùng cleanup socket.
async fn stop_daemon(mut child: Child, socket: &str) -> TestResult {
    if let Some(pid) = child.id() {
        let status = std::process::Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .status()?;
        assert!(status.success());
    }
    let status = timeout(Duration::from_secs(5), child.wait()).await??;
    assert!(status.success());
    for _ in 0..50 {
        if !PathBuf::from(socket).exists() {
            return Ok(());
        }
        sleep(Duration::from_millis(20)).await;
    }
    Err("daemon socket cleanup timeout".into())
}

/// Verify two OS clients share one daemon cache and preserve project isolation.
/// Kiểm tra hai client OS dùng chung daemon cache và giữ isolation project.
#[tokio::test]
async fn two_clients_share_daemon_cache_and_restart() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let files = FileService::new(pool.clone());
    let first = project(&pool, &files, b"project-a\n").await?;
    let second = project(&pool, &files, b"project-b\n").await?;
    let socket = format!(".forgerust/tmp/daemon-r4-{}.sock", Uuid::new_v4().simple());
    let mut daemon = start_daemon(first, &socket).await?;

    let (_, before) = bridge(
        first,
        &socket,
        json!({"version":1,"request_id":"s0","project_id":first,"operation":"stats","path":""}),
    )
    .await?;
    assert_eq!(before["stats"]["cache_hits"], 0);
    let (_, warm) = bridge(first, &socket, json!({"version":1,"request_id":"a","project_id":first,"operation":"code_read","path":"src/shared.rs"})).await?;
    assert_eq!(warm["ok"], true);
    let (_, hit) = bridge(first, &socket, json!({"version":1,"request_id":"b","project_id":first,"operation":"code_read","path":"src/shared.rs"})).await?;
    assert_eq!(hit["result"]["content"], "project-a\n");
    let (_, stats) = bridge(
        first,
        &socket,
        json!({"version":1,"request_id":"s1","project_id":first,"operation":"stats","path":""}),
    )
    .await?;
    assert_eq!(stats["stats"]["cache_misses"], 1);
    assert_eq!(stats["stats"]["cache_hits"], 1);

    let (_, isolated) = bridge(first, &socket, json!({"version":1,"request_id":"iso","project_id":second,"operation":"code_read","path":"src/shared.rs"})).await?;
    assert_eq!(isolated["error"], "project_context_mismatch");
    let (_, bad) = bridge(first, &socket, json!({"version":99,"request_id":"bad","project_id":first,"operation":"code_read","path":"src/shared.rs"})).await?;
    assert_eq!(bad["error"], "unsupported_version");

    let mut malformed = UnixStream::connect(&socket).await?;
    malformed.write_all(b"not-json\n").await?;
    let mut malformed_response = String::new();
    BufReader::new(malformed)
        .read_line(&mut malformed_response)
        .await?;
    assert!(malformed_response.contains("invalid_request"));

    let oversized = UnixStream::connect(&socket).await?;
    let (oversized_read, mut oversized_write) = oversized.into_split();
    oversized_write
        .write_all(&vec![b'x'; 64 * 1024 + 1])
        .await?;
    oversized_write.write_all(b"\n").await?;
    let mut oversized_response = String::new();
    timeout(
        Duration::from_secs(2),
        BufReader::new(oversized_read).read_line(&mut oversized_response),
    )
    .await??;
    assert!(oversized_response.contains("request_too_large"));
    let (_, alive) = bridge(
        first,
        &socket,
        json!({"version":1,"request_id":"alive","project_id":first,"operation":"stats","path":""}),
    )
    .await?;
    assert_eq!(alive["ok"], true);

    let (_, timed) = bridge(
        first,
        &socket,
        json!({"version":1,"request_id":"timeout","project_id":first,"operation":"test_delay","path":""}),
    )
    .await?;
    assert_eq!(timed["error"], "timeout");

    let mut in_flight = UnixStream::connect(&socket).await?;
    in_flight
        .write_all(b"{\"version\":1,\"request_id\":\"kill\",\"project_id\":1,\"operation\":\"test_delay\",\"path\":\"\"}\n")
        .await?;
    let daemon_pid = daemon.id().ok_or("daemon pid unavailable")?;
    std::process::Command::new("kill")
        .args(["-KILL", &daemon_pid.to_string()])
        .status()?;
    let mut killed_response = Vec::new();
    let _ = timeout(
        Duration::from_secs(2),
        in_flight.read_to_end(&mut killed_response),
    )
    .await;
    let _ = daemon.wait().await;

    daemon = start_daemon(first, &socket).await?;
    let (_, cold) = bridge(first, &socket, json!({"version":1,"request_id":"cold","project_id":first,"operation":"code_read","path":"src/shared.rs"})).await?;
    assert_eq!(cold["result"]["content"], "project-a\n");
    let (_, cold_stats) = bridge(
        first,
        &socket,
        json!({"version":1,"request_id":"s2","project_id":first,"operation":"stats","path":""}),
    )
    .await?;
    assert_eq!(cold_stats["stats"]["cache_misses"], 1);
    stop_daemon(daemon, &socket).await?;
    cleanup(&pool, &files, &[first, second]).await?;
    pool.close().await;
    Ok(())
}
