//! Real worker startup, control-plane isolation and visible startup failure acceptance.
//! Nghiệm thu worker thật, cách ly control-plane và hiển thị lỗi khởi động.

#![cfg(target_os = "linux")]

#[path = "support/mcp_http.rs"]
mod support;

use std::{
    net::SocketAddr,
    path::Path,
    process::{Output, Stdio},
    time::Duration,
};

use forgerust::modules::{files::service::FileService, projects::worker_manager};
use serde_json::{Value, json};
use sqlx::MySqlPool;
use support::{Fixture, test_tmp_root};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    process::Command,
    time::{sleep, timeout},
};

/// Send one authenticated lifecycle request to a real HTTP server with a finite deadline.
/// Gửi một request lifecycle đã xác thực tới HTTP server thật với thời hạn hữu hạn.
async fn api_activate(address: SocketAddr, token: &str, id: u64) -> Value {
    timeout(Duration::from_secs(20), async {
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream.write_all(format!(
            "POST /api/projects/{id}/activate HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        ).as_bytes()).await.unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).await.unwrap();
        let (headers, body) = response.split_once("\r\n\r\n").unwrap();
        assert!(headers.starts_with("HTTP/1.1 200"), "{response}");
        serde_json::from_str(body).unwrap()
    }).await.expect("API activation deadline")
}

/// Run a real project CLI with hostile application settings and no JWT configuration.
/// Chạy CLI project thật với cấu hình application sai và không có cấu hình JWT.
async fn action(root: &Path, url: Option<&str>, project_id: u64, action: &str) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_forgerust"));
    command
        .args(["project", action, "--project-id", &project_id.to_string()])
        .current_dir(root)
        .env("HOME", root.join(".home"))
        .env("DATABASE_URL", "mysql://unused@127.0.0.1:1/printshop")
        .env("APP_PORT", "invalid-application-port")
        .env_remove("AUTH_JWT_SECRET")
        .env_remove("FORGERUST_MANAGED_WORKER")
        .env_remove("WORKER_DB_MAX_CONNECTIONS")
        .env_remove("WORKER_DB_ACQUIRE_TIMEOUT_SECS")
        .kill_on_drop(true);
    if let Some(url) = url {
        command.env("FORGERUST_DATABASE_URL", url);
    } else {
        command.env_remove("FORGERUST_DATABASE_URL");
    }
    timeout(Duration::from_secs(25), command.output())
        .await
        .expect("CLI action deadline")
        .expect("CLI process")
}

/// Write project metadata and conflicting application settings through FileService.
/// Ghi metadata project và cấu hình application xung đột thông qua FileService.
async fn prepare(fixture: &mut Fixture, root: &Path) -> u64 {
    let id = fixture.project(root).await;
    let metadata = json!({"id":id,"name":"worker-startup","root_path":root});
    fixture
        .state
        .files
        .write_file(
            id,
            ".forgerust/project.json",
            metadata.to_string().as_bytes(),
            None,
        )
        .await
        .unwrap();
    fixture
        .state
        .files
        .write_file(
            id,
            ".env",
            b"DATABASE_URL=mysql://unused@127.0.0.1:1/printshop\nAPP_PORT=invalid\n",
            None,
        )
        .await
        .unwrap();
    id
}

/// Wait for production watcher/index jobs to publish or delete an exact file checksum.
/// Chờ watcher/index job production lưu hoặc xóa checksum của đúng file.
async fn wait_checksum(pool: &MySqlPool, id: u64, expected: Option<&str>) {
    timeout(Duration::from_secs(20), async {
        loop {
            let checksum: Option<String> = sqlx::query_scalar(
                "SELECT sha256 FROM code_index_files WHERE project_id=? AND path='src/probe.rs'",
            )
            .bind(id)
            .fetch_optional(pool)
            .await
            .unwrap();
            if checksum.as_deref() == expected {
                break;
            }
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("worker index checksum deadline");
}

/// Keep control-plane status and stop available even when project identity cannot be read.
/// Giữ status và stop control-plane hoạt động ngay cả khi không đọc được identity project.
#[tokio::test]
async fn worker_control_does_not_require_source_metadata() {
    let mut fixture = Fixture::isolated().await;
    let root = test_tmp_root("worker-control-without-metadata");
    let id = fixture.project(&root).await;
    let url = fixture.settings.database.url.clone();
    for verb in ["worker", "deactivate"] {
        let output = action(&root, Some(&url), id, verb).await;
        assert!(
            output.status.success(),
            "{verb}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let missing = action(&root, Some(&url), u64::MAX, "worker").await;
    assert!(!missing.status.success());
    let activate = action(&root, Some(&url), id, "activate").await;
    assert!(
        !activate.status.success(),
        "activate must still verify identity"
    );
    fixture.state.files.remove_project_root(id).await.unwrap();
    fixture.cleanup().await;
}

/// Verify activate, watcher updates, duplicate protection, restart and stop from a foreign `.env`.
/// Kiểm tra activate, watcher cập nhật, chặn trùng, restart và stop khi `.env` thuộc ứng dụng khác.
#[tokio::test]
async fn worker_uses_control_plane_and_waits_for_readiness() {
    let mut fixture = Fixture::isolated().await;
    let root = test_tmp_root("worker-control-plane");
    let id = prepare(&mut fixture, &root).await;
    let pool = fixture.state.db.clone();
    let files = FileService::new(pool.clone());
    let url = fixture.settings.database.url.clone();
    let initial = files
        .write_file(id, "src/probe.rs", b"pub fn initial_probe() {}", None)
        .await
        .unwrap();
    let task_root = root.clone();
    let result = tokio::spawn(async move {
        let output = action(&task_root, Some(&url), id, "activate").await;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(String::from_utf8_lossy(&output.stdout).contains("Worker started"));
        let (status, pid) = worker_manager::read_status(&pool, id).await.unwrap();
        assert_eq!(status, "active", "CLI must await watcher readiness");
        let pid = pid.unwrap();
        assert!(Path::new(&format!("/proc/{pid}")).exists());
        wait_checksum(&pool, id, Some(&initial.checksum)).await;

        let modified = files
            .write_file(
                id,
                "src/probe.rs",
                b"pub fn modified_probe() {}",
                Some(&initial.checksum),
            )
            .await
            .unwrap();
        wait_checksum(&pool, id, Some(&modified.checksum)).await;
        files
            .delete_file(id, "src/probe.rs", &modified.checksum)
            .await
            .unwrap();
        wait_checksum(&pool, id, None).await;

        let duplicate = action(&task_root, Some(&url), id, "activate").await;
        assert!(!duplicate.status.success());
        assert!(String::from_utf8_lossy(&duplicate.stderr).contains("already running"));
        let restart = action(&task_root, Some(&url), id, "restart").await;
        assert!(
            restart.status.success(),
            "{}",
            String::from_utf8_lossy(&restart.stderr)
        );
        let state = worker_manager::read_status(&pool, id).await.unwrap();
        assert_eq!(state.0, "active");
        assert_ne!(state.1, Some(pid));
        let stop = action(&task_root, Some(&url), id, "deactivate").await;
        assert!(
            stop.status.success(),
            "{}",
            String::from_utf8_lossy(&stop.stderr)
        );
        assert_eq!(
            worker_manager::read_status(&pool, id).await.unwrap(),
            ("stopped".into(), None)
        );
    })
    .await;
    worker_manager::request_stop(&fixture.state.db, id)
        .await
        .unwrap();
    fixture.state.files.remove_project_root(id).await.unwrap();
    fixture.cleanup().await;
    result.unwrap();
}

/// Reject a missing watch root without falsely printing success, then allow a corrected restart.
/// Từ chối root watcher không tồn tại, không báo thành công giả và cho chạy lại sau khi sửa.
#[tokio::test]
async fn startup_failure_is_visible_and_releases_ownership() {
    let mut fixture = Fixture::isolated().await;
    let root = test_tmp_root("worker-startup-failure");
    let id = prepare(&mut fixture, &root).await;
    sqlx::query("UPDATE projects SET source_folder='missing-source' WHERE id=?")
        .bind(id)
        .execute(&fixture.state.db)
        .await
        .unwrap();
    let output = action(&root, Some(&fixture.settings.database.url), id, "activate").await;
    let state: (String, Option<u32>, bool, Option<String>) = sqlx::query_as(
        "SELECT w.status,w.process_id,p.is_active,w.error_message FROM project_workers w JOIN projects p ON p.id=w.project_id WHERE p.id=?",
    ).bind(id).fetch_one(&fixture.state.db).await.unwrap();
    sqlx::query("UPDATE projects SET source_folder=NULL WHERE id=?")
        .bind(id)
        .execute(&fixture.state.db)
        .await
        .unwrap();
    let retry = action(&root, Some(&fixture.settings.database.url), id, "activate").await;
    worker_manager::request_stop(&fixture.state.db, id)
        .await
        .unwrap();
    fixture.state.files.remove_project_root(id).await.unwrap();
    fixture.cleanup().await;
    assert!(!output.status.success());
    assert!(!String::from_utf8_lossy(&output.stdout).contains("Worker started"));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("Source watcher failed"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(state.0, "error");
    assert_eq!(state.1, None);
    assert!(!state.2);
    assert!(state.3.unwrap().contains("Source watcher failed"));
    assert!(
        retry.status.success(),
        "{}",
        String::from_utf8_lossy(&retry.stderr)
    );
}

/// Load user ForgeRust configuration instead of an inherited or project-local application URL.
/// Đọc cấu hình ForgeRust của user thay cho URL ứng dụng từ environment hoặc `.env` project.
#[tokio::test]
async fn worker_uses_user_control_plane_fallback() {
    let mut fixture = Fixture::isolated().await;
    let root = test_tmp_root("worker-user-config");
    let id = prepare(&mut fixture, &root).await;
    fixture
        .state
        .files
        .write_file(
            id,
            ".home/.config/forgerust/.env",
            format!("DATABASE_URL={}\n", fixture.settings.database.url).as_bytes(),
            None,
        )
        .await
        .unwrap();
    let output = action(&root, None, id, "activate").await;
    let state = worker_manager::read_status(&fixture.state.db, id)
        .await
        .unwrap();
    worker_manager::request_stop(&fixture.state.db, id)
        .await
        .unwrap();
    fixture.state.files.remove_project_root(id).await.unwrap();
    fixture.cleanup().await;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(state.0, "active");
    assert!(state.1.is_some());
}

/// Prefer the explicit server control plane over application aliases and reap children on shutdown.
/// Ưu tiên control-plane server tường minh hơn alias application và thu hồi child khi shutdown.
#[tokio::test]
async fn server_worker_inherits_parent_database_and_stops_cleanly() {
    let mut fixture = Fixture::isolated().await;
    let root = test_tmp_root("worker-server-control-plane");
    let id = prepare(&mut fixture, &root).await;
    let user = fixture.user(true).await;
    let token = fixture.token(user, false);
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let mut server = Command::new(env!("CARGO_BIN_EXE_forgerust-server"))
        .current_dir(&root)
        .env("DATABASE_URL", "mysql://unused@127.0.0.1:1/printshop")
        .env("FORGERUST_DATABASE_URL", &fixture.settings.database.url)
        .env("APP_HOST", "127.0.0.1")
        .env("APP_PORT", address.port().to_string())
        .env("APP_ENV", "test")
        .env("AUTH_JWT_SECRET", &fixture.settings.auth.jwt_secret)
        .env("AUTH_JWT_ISSUER", &fixture.settings.auth.jwt_issuer)
        .env("AUTH_JWT_AUDIENCE", &fixture.settings.auth.jwt_audience)
        .env("LOG_LEVEL", "error")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let pool = fixture.state.db.clone();
    let result = tokio::spawn(async move {
        timeout(Duration::from_secs(15), async {
            while TcpStream::connect(address).await.is_err() {
                sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .expect("server startup deadline");
        let response = api_activate(address, &token, id).await;
        let pid = response["process_id"].as_u64().unwrap() as u32;
        assert_eq!(
            worker_manager::read_status(&pool, id).await.unwrap(),
            ("active".into(), Some(pid))
        );
        pid
    })
    .await;
    let signal = Command::new("kill")
        .args(["-TERM", &server.id().unwrap().to_string()])
        .status()
        .await
        .unwrap();
    let exit = timeout(Duration::from_secs(25), server.wait()).await;
    let state = worker_manager::read_status(&fixture.state.db, id)
        .await
        .unwrap();
    worker_manager::request_stop(&fixture.state.db, id)
        .await
        .unwrap();
    fixture.state.files.remove_project_root(id).await.unwrap();
    fixture.cleanup().await;
    let pid = result.unwrap();
    assert!(signal.success());
    assert!(exit.expect("server shutdown deadline").unwrap().success());
    assert_eq!(state, ("stopped".into(), None));
    assert!(
        !Path::new(&format!("/proc/{pid}")).exists(),
        "server must reap its worker"
    );
}
