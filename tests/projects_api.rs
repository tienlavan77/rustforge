//! Exercises project CRUD, worker lifecycle, and server shutdown with real workers.
//! Kiểm tra CRUD project, vòng đời worker và shutdown server với worker thật.

use axum::{
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode},
};
use forgerust::{
    app_state::AppState, config::AuthSettings, infrastructure::database::migration::run_migrations,
    server::router::create_router,
};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::{ConnectOptions, MySqlPool, mysql::MySqlPoolOptions};
use std::{
    env,
    time::{SystemTime, UNIX_EPOCH},
};
use tower::ServiceExt;
use uuid::Uuid;

#[derive(Serialize)]
struct Claims {
    sub: String,
    jti: String,
    iss: String,
    aud: String,
    iat: usize,
    exp: usize,
}

/// Configure JWT signing for isolated API test accounts.
/// Cấu hình ký JWT cho tài khoản test API riêng.
fn settings() -> AuthSettings {
    AuthSettings {
        jwt_secret: "project-crud-integration-secret-32-bytes".into(),
        jwt_issuer: "ForgeRust".into(),
        jwt_audience: "ForgeRust API".into(),
        access_token_ttl_secs: 900,
        refresh_token_ttl_secs: 604800,
    }
}

/// Connect and migrate the MariaDB test database.
/// Kết nối và migrate database MariaDB dùng cho test.
async fn pool() -> MySqlPool {
    let settings = forgerust::config::Settings::from_env().unwrap();
    let pool = MySqlPoolOptions::new()
        .max_connections(5)
        .connect(&settings.database.url)
        .await
        .expect("database connection failed");
    run_migrations(&pool).await.expect("migrations failed");
    pool
}

/// Create a temporary administrator and sign its access token.
/// Tạo admin tạm và ký access token cho tài khoản đó.
async fn admin_token(pool: &MySqlPool, settings: &AuthSettings) -> (u64, String) {
    let suffix = Uuid::new_v4().simple().to_string();
    let result = sqlx::query("INSERT INTO users (username, email, password_hash, is_active) VALUES (?, ?, 'integration', 1)")
        .bind(format!("project_crud_{suffix}"))
        .bind(format!("{suffix}@example.test"))
        .execute(pool).await.expect("user insert failed");
    let user_id = result.last_insert_id();
    let role_id: u64 = sqlx::query_scalar("SELECT id FROM roles WHERE role_key = 'admin' LIMIT 1")
        .fetch_one(pool)
        .await
        .expect("admin role missing");
    sqlx::query("INSERT INTO user_roles (user_id, role_id) VALUES (?, ?)")
        .bind(user_id)
        .bind(role_id)
        .execute(pool)
        .await
        .expect("role assignment failed");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as usize;
    let claims = Claims {
        sub: user_id.to_string(),
        jti: Uuid::new_v4().to_string(),
        iss: settings.jwt_issuer.clone(),
        aud: settings.jwt_audience.clone(),
        iat: now,
        exp: now + 900,
    };
    let token = encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &EncodingKey::from_secret(settings.jwt_secret.as_bytes()),
    )
    .unwrap();
    (user_id, token)
}

/// Send an authenticated in-process API request and decode the response.
/// Gửi request API đã xác thực trong process và đọc response.
async fn request(
    app: &axum::Router,
    method: Method,
    uri: &str,
    token: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("Authorization", format!("Bearer {token}"));
    let body = match body {
        Some(value) => {
            builder = builder.header("Content-Type", "application/json");
            Body::from(value.to_string())
        }
        None => Body::empty(),
    };
    let response = app
        .clone()
        .oneshot(builder.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    };
    (status, value)
}

/// Verify create, read, update and delete on a registered project.
/// Kiểm tra tạo, đọc, sửa và xóa một project đã đăng ký.
#[tokio::test]
async fn project_crud_lifecycle() {
    let pool = pool().await;
    let settings = settings();
    let (user_id, token) = admin_token(&pool, &settings).await;
    let app = create_router(AppState::new(pool.clone(), settings));
    let suffix = Uuid::new_v4().simple().to_string();
    let root = format!("/tmp/forgerust-project-test-{suffix}");
    std::fs::create_dir_all(&root).unwrap();
    let payload = json!({"name": format!("Project CRUD {suffix}"), "slug": format!("project-crud-{suffix}"), "root_path": root, "description": "before", "language": "rust"});

    let (status, created) =
        request(&app, Method::POST, "/api/projects", &token, Some(payload)).await;
    assert_eq!(status, StatusCode::CREATED);
    let id = created["id"].as_u64().unwrap();

    let (status, fetched) = request(
        &app,
        Method::GET,
        &format!("/api/projects/{id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fetched["description"], "before");

    let (status, updated) = request(
        &app,
        Method::PUT,
        &format!("/api/projects/{id}"),
        &token,
        Some(json!({"description":"after"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["description"], "after");
    assert_eq!(updated["language"], "rust");

    let (status, _) = request(
        &app,
        Method::DELETE,
        &format!("/api/projects/{id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = request(
        &app,
        Method::GET,
        &format!("/api/projects/{id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    sqlx::query("DELETE FROM user_roles WHERE user_id = ?")
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM users WHERE id = ?")
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;
}

#[cfg(target_os = "linux")]
mod lifecycle {
    use super::*;
    use std::{io, net::SocketAddr, path::Path, time::Duration};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpStream,
        process::Command,
        time::{sleep, timeout},
    };

    /// Verify real API children, cross-CLI duplicate protection and data isolation.
    /// Kiểm tra process con qua API, chặn CLI mở trùng và cách ly dữ liệu project.
    #[tokio::test]
    async fn worker_lifecycle_and_project_isolation() {
        let pool = pool().await;
        let auth = settings();
        let (user_id, token) = admin_token(&pool, &auth).await;
        let root = env::current_dir()
            .unwrap()
            .join(".forgerust/tmp")
            .join(format!("worker-lifecycle-{}", Uuid::new_v4()));
        let a = fixture(&pool, &root.join("a"), "only_a").await;
        let b = fixture(&pool, &root.join("b"), "only_b").await;
        sqlx::query("INSERT INTO code_index_jobs (project_id, path, event_type) VALUES (?, 'same.rs', 'scan')")
            .bind(b).execute(&pool).await.unwrap();

        let (address, mut server) = start_server(&pool, &auth);

        let test_pool = pool.clone();
        let test_token = token.clone();
        let result =
            tokio::spawn(async move {
                timeout(Duration::from_secs(20), async {
                    while TcpStream::connect(address).await.is_err() {
                        sleep(Duration::from_millis(50)).await;
                    }
                })
                .await
                .unwrap();

                let (code, started) = send(address, &test_token, a, "activate").await.unwrap();
                assert_eq!(code, 200, "{started}");
                let a_pid = started["process_id"].as_u64().unwrap() as u32;
                wait_active(address, &test_token, a, a_pid).await;
                wait_symbol(&test_pool, a, "only_a").await;
                assert_eq!(
                    send(address, &test_token, a, "activate").await.unwrap().0,
                    409
                );
                let duplicate = Command::new(env!("CARGO_BIN_EXE_forgerust"))
                    .env(
                        "FORGERUST_DATABASE_URL",
                        test_pool.connect_options().to_url_lossy().as_str(),
                    )
                    .args(["project", "activate", "--project-id", &a.to_string()])
                    .output()
                    .await
                    .unwrap();
                assert!(!duplicate.status.success());
                assert!(String::from_utf8_lossy(&duplicate.stderr).contains("already running"));
                let b_pending: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM code_index_jobs WHERE project_id = ? AND status = 'pending'",
            ).bind(b).fetch_one(&test_pool).await.unwrap();
                assert_eq!(b_pending, 1, "A must not consume B's queue");
                assert!(symbols(&test_pool, b).await.is_empty());

                let (code, started) = send(address, &test_token, b, "activate").await.unwrap();
                assert_eq!(code, 200, "{started}");
                let b_pid = started["process_id"].as_u64().unwrap() as u32;
                wait_active(address, &test_token, b, b_pid).await;
                wait_symbol(&test_pool, b, "only_b").await;

                let (code, restarted) = send(address, &test_token, a, "restart").await.unwrap();
                assert_eq!(code, 200, "{restarted}");
                let replacement = restarted["process_id"].as_u64().unwrap() as u32;
                assert_ne!(a_pid, replacement);
                wait_exit(a_pid).await;
                wait_active(address, &test_token, a, replacement).await;

                let (code, stopped) = send(address, &test_token, a, "deactivate").await.unwrap();
                assert_eq!(code, 200, "{stopped}");
                assert_eq!(stopped["status"], "stopped");
                assert!(stopped["process_id"].is_null());
                let (_, status) = send(address, &test_token, a, "worker").await.unwrap();
                assert_eq!(status["status"], "stopped");
                wait_exit(replacement).await;
                wait_active(address, &test_token, b, b_pid).await;
                assert_eq!(symbols(&test_pool, a).await, ["only_a"]);
                assert_eq!(symbols(&test_pool, b).await, ["only_b"]);

                cli_action(&test_pool, a, "activate").await;
                let (_, status) = send(address, &test_token, a, "worker").await.unwrap();
                let cli_pid = status["process_id"].as_u64().unwrap() as u32;
                wait_active(address, &test_token, a, cli_pid).await;
                assert_eq!(
                    send(address, &test_token, a, "activate").await.unwrap().0,
                    409
                );
                cli_action(&test_pool, a, "restart").await;
                wait_exit(cli_pid).await;
                let (_, status) = send(address, &test_token, a, "worker").await.unwrap();
                let cli_replacement = status["process_id"].as_u64().unwrap() as u32;
                assert_ne!(cli_pid, cli_replacement);
                wait_active(address, &test_token, a, cli_replacement).await;
                cli_action(&test_pool, a, "deactivate").await;
                wait_exit(cli_replacement).await;
                wait_active(address, &test_token, b, b_pid).await;
            })
            .await;

        for id in [a, b] {
            let _ = send(address, &token, id, "deactivate").await;
        }
        server.kill().await.unwrap();
        for id in [a, b] {
            sqlx::query("DELETE FROM projects WHERE id = ?")
                .bind(id)
                .execute(&pool)
                .await
                .unwrap();
        }
        sqlx::query("DELETE FROM users WHERE id = ?")
            .bind(user_id)
            .execute(&pool)
            .await
            .unwrap();
        std::fs::remove_dir_all(root).unwrap();
        result.unwrap();
    }

    /// Send SIGTERM to the real server and verify cleanup of its worker children only.
    /// Gửi SIGTERM tới server thật và kiểm tra chỉ các worker con của server được dừng.
    #[tokio::test]
    async fn server_sigterm_stops_all_managed_workers() {
        use forgerust::modules::projects::worker_manager::{read_status, request_stop};

        let pool = pool().await;
        let auth = settings();
        let (user_id, token) = admin_token(&pool, &auth).await;
        let root = env::current_dir()
            .unwrap()
            .join(".forgerust/tmp")
            .join(format!("worker-shutdown-{}", Uuid::new_v4()));
        let a = fixture(&pool, &root.join("a"), "managed_a").await;
        let b = fixture(&pool, &root.join("b"), "managed_b").await;
        let detached = fixture(&pool, &root.join("detached"), "independent").await;
        let (address, mut server) = start_server(&pool, &auth);
        let server_pid = server.id().unwrap();
        let test_pool = pool.clone();

        let result = tokio::spawn(async move {
            timeout(Duration::from_secs(15), async {
                while TcpStream::connect(address).await.is_err() {
                    sleep(Duration::from_millis(50)).await;
                }
            })
            .await
            .unwrap();

            let mut workers = Vec::new();
            for id in [a, b] {
                let (code, response) = send(address, &token, id, "activate").await.unwrap();
                assert_eq!(code, 200, "{response}");
                let pid = response["process_id"].as_u64().unwrap() as u32;
                wait_active(address, &token, id, pid).await;
                let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap();
                let parent = status
                    .lines()
                    .find_map(|line| line.strip_prefix("PPid:"))
                    .unwrap();
                assert_eq!(parent.trim().parse::<u32>().unwrap(), server_pid);
                workers.push((id, pid));
            }
            cli_action(&test_pool, detached, "activate").await;
            let (_, detached_pid) = read_status(&test_pool, detached).await.unwrap();
            let detached_pid = detached_pid.unwrap();
            wait_active(address, &token, detached, detached_pid).await;

            assert!(
                Command::new("kill")
                    .args(["-TERM", &server_pid.to_string()])
                    .status()
                    .await
                    .unwrap()
                    .success()
            );
            wait_exit(server_pid).await;
            timeout(Duration::from_secs(5), async {
                for (id, pid) in workers {
                    // The server owns these children, so they must exit and be reaped.
                    // Server sở hữu các process con này nên chúng phải thoát và được thu hồi.
                    assert!(
                        !Path::new(&format!("/proc/{pid}")).exists(),
                        "server exited before reaping worker {pid}"
                    );
                    let state: (String, bool, Option<u64>, bool) = sqlx::query_as(
                        "SELECT w.status, p.is_active, w.process_id, w.stopped_at IS NOT NULL
                         FROM project_workers w JOIN projects p ON p.id = w.project_id
                         WHERE w.project_id = ?",
                    )
                    .bind(id)
                    .fetch_one(&test_pool)
                    .await
                    .unwrap();
                    assert_eq!(state, ("stopped".into(), false, None, true));
                }
            })
            .await
            .expect("server did not stop and reap its workers");
            detached_pid
        })
        .await;

        // Always release test-owned processes and records, even after an assertion failure.
        // Luôn dọn process và bản ghi test, kể cả khi kiểm tra thất bại.
        let server_exit = if result.is_ok() {
            timeout(Duration::from_secs(5), server.wait()).await.ok()
        } else {
            None
        };
        let detached_state = read_status(&pool, detached).await.unwrap();
        let detached_alive = detached_state
            .1
            .and_then(|pid| std::fs::read_to_string(format!("/proc/{pid}/stat")).ok())
            .is_some_and(|stat| {
                stat.rsplit_once(") ")
                    .is_some_and(|(_, tail)| !tail.starts_with(['Z', 'X']))
            });
        for id in [a, b, detached] {
            let _ = request_stop(&pool, id).await;
        }
        if server_exit.is_none() {
            let _ = server.kill().await;
        }
        for id in [a, b, detached] {
            sqlx::query("DELETE FROM projects WHERE id = ?")
                .bind(id)
                .execute(&pool)
                .await
                .unwrap();
        }
        sqlx::query("DELETE FROM users WHERE id = ?")
            .bind(user_id)
            .execute(&pool)
            .await
            .unwrap();
        std::fs::remove_dir_all(root).unwrap();

        let detached_pid = result.unwrap();
        assert!(
            server_exit
                .expect("server shutdown timed out")
                .unwrap()
                .success()
        );
        assert_eq!(detached_state, ("active".into(), Some(detached_pid)));
        assert!(detached_alive);
    }

    /// Start a real server on a temporary loopback port with test JWT settings.
    /// Chạy server thật trên cổng loopback tạm với cấu hình JWT dành cho test.
    fn start_server(pool: &MySqlPool, auth: &AuthSettings) -> (SocketAddr, tokio::process::Child) {
        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = socket.local_addr().unwrap();
        drop(socket);
        let server = Command::new(env!("CARGO_BIN_EXE_forgerust-server"))
            .env(
                "FORGERUST_DATABASE_URL",
                pool.connect_options().to_url_lossy().as_str(),
            )
            .env("APP_HOST", address.ip().to_string())
            .env("APP_PORT", address.port().to_string())
            .env("AUTH_JWT_SECRET", &auth.jwt_secret)
            .env("AUTH_JWT_ISSUER", &auth.jwt_issuer)
            .env("AUTH_JWT_AUDIENCE", &auth.jwt_audience)
            .env("FORGERUST_AUTH_JWT_SECRET", &auth.jwt_secret)
            .env("FORGERUST_AUTH_JWT_ISSUER", &auth.jwt_issuer)
            .env("FORGERUST_AUTH_JWT_AUDIENCE", &auth.jwt_audience)
            .env("MAX_ACTIVE_WORKERS", "2")
            .env("LOG_LEVEL", "warn")
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        (address, server)
    }

    /// Register an inactive project with a same-named file and a unique symbol.
    /// Đăng ký project tắt với file cùng tên và symbol riêng.
    async fn fixture(pool: &MySqlPool, root: &Path, symbol: &str) -> u64 {
        let name = format!("lifecycle-{}", Uuid::new_v4());
        let id = sqlx::query("INSERT INTO projects (name, slug, root_path) VALUES (?, ?, ?)")
            .bind(&name)
            .bind(&name)
            .bind(root.to_str().unwrap())
            .execute(pool)
            .await
            .unwrap()
            .last_insert_id();
        let files = forgerust::modules::files::service::FileService::new(pool.clone());
        files.create_project_root(id).await.unwrap();
        files
            .write_file(
                id,
                ".forgerust/project.json",
                json!({"id":id}).to_string().as_bytes(),
                None,
            )
            .await
            .unwrap();
        files
            .write_file(
                id,
                "same.rs",
                format!("fn {symbol}() {{}}").as_bytes(),
                None,
            )
            .await
            .unwrap();
        id
    }

    /// Send a lifecycle operation over TCP to the actual ForgeRust server.
    /// Gửi lệnh vòng đời qua TCP tới server ForgeRust thật.
    async fn send(
        address: SocketAddr,
        token: &str,
        id: u64,
        action: &str,
    ) -> io::Result<(u16, Value)> {
        timeout(Duration::from_secs(12), async {
            let mut stream = TcpStream::connect(address).await?;
            let method = if action == "worker" { "GET" } else { "POST" };
            stream.write_all(format!("{method} /api/projects/{id}/{action} HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes()).await?;
            let mut response = String::new();
            stream.read_to_string(&mut response).await?;
            let (headers, body) = response.split_once("\r\n\r\n").ok_or_else(|| io::Error::other("Invalid HTTP response"))?;
            let status = headers.split_whitespace().nth(1).and_then(|value| value.parse().ok()).ok_or_else(|| io::Error::other("Missing HTTP status"))?;
            Ok((status, serde_json::from_str(body).unwrap_or(Value::Null)))
        }).await?
    }

    /// Wait until the expected worker has a live process and active heartbeat.
    /// Chờ đúng process worker còn chạy và gửi heartbeat active.
    async fn wait_active(address: SocketAddr, token: &str, id: u64, pid: u32) {
        timeout(Duration::from_secs(15), async {
            loop {
                let (code, status) = send(address, token, id, "worker").await.unwrap();
                assert_eq!(code, 200);
                assert_eq!(status["process_id"], pid, "{status}");
                if status["status"] == "active" {
                    assert!(Path::new(&format!("/proc/{pid}")).exists());
                    break;
                }
                sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .unwrap();
    }

    /// Execute a lifecycle action through the built CLI and check its exit status.
    /// Chạy lệnh vòng đời qua CLI đã build và kiểm tra mã thoát.
    async fn cli_action(pool: &MySqlPool, id: u64, action: &str) {
        let output = timeout(
            Duration::from_secs(24),
            Command::new(env!("CARGO_BIN_EXE_forgerust"))
                .env(
                    "FORGERUST_DATABASE_URL",
                    pool.connect_options().to_url_lossy().as_str(),
                )
                .args(["project", action, "--project-id", &id.to_string()])
                .kill_on_drop(true)
                .output(),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    /// Wait until the previous process has exited, including unreaped children.
    /// Chờ process trước đó thoát, kể cả process đã thoát nhưng chưa được thu hồi.
    async fn wait_exit(pid: u32) {
        timeout(Duration::from_secs(12), async {
            loop {
                match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
                    Ok(stat)
                        if stat
                            .rsplit_once(") ")
                            .is_some_and(|(_, tail)| tail.starts_with(['Z', 'X'])) =>
                    {
                        break;
                    }
                    Err(error) if error.kind() == io::ErrorKind::NotFound => break,
                    _ => sleep(Duration::from_millis(25)).await,
                }
            }
        })
        .await
        .unwrap();
    }

    /// Read symbols only from the requested project's index.
    /// Đọc symbol chỉ từ index của project được yêu cầu.
    async fn symbols(pool: &MySqlPool, id: u64) -> Vec<String> {
        sqlx::query_scalar("SELECT name FROM code_index_symbols WHERE project_id = ? ORDER BY name")
            .bind(id)
            .fetch_all(pool)
            .await
            .unwrap()
    }

    /// Wait for the expected symbol from a real worker scan.
    /// Chờ symbol mong đợi từ lần quét của worker thật.
    async fn wait_symbol(pool: &MySqlPool, id: u64, expected: &str) {
        timeout(Duration::from_secs(15), async {
            while symbols(pool, id).await != [expected] {
                sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .unwrap();
    }
}

/// Verify scoped evidence, exact default behavior, stale opt-in and trace caps through HTTP.
/// Kiểm tra evidence theo project, mặc định exact, tùy chọn stale và giới hạn trace qua HTTP.
#[tokio::test]
async fn graph_api_projects_only_current_scoped_edges() {
    use forgerust::modules::{
        code_index::{
            file_scanner::parse_scanned_file, graph_reconciliation::reconcile_project,
            index_repository::replace_file, parser_registry::ParserRegistry, scope::CodeIndexScope,
        },
        files::checksum,
    };
    let pool = pool().await;
    let auth = settings();
    let (user, token) = admin_token(&pool, &auth).await;
    let app = create_router(AppState::new(pool.clone(), auth));
    let mut ids = Vec::new();
    let parser = ParserRegistry::with_supported_languages();
    for path in ["src/local_target.rs", "src/private_other.rs"] {
        let tag = Uuid::new_v4().simple().to_string();
        let id = sqlx::query("INSERT INTO projects(name,slug,root_path) VALUES(?,?,?)")
            .bind(&tag)
            .bind(&tag)
            .bind(format!("/tmp/{tag}"))
            .execute(&pool)
            .await
            .unwrap()
            .last_insert_id();
        ids.push(id);
        let scope = CodeIndexScope::new(id).unwrap();
        let module = path.trim_start_matches("src/").trim_end_matches(".rs");
        let source = format!("mod {module};\nfn run() {{ crate::{module}::find(); }}");
        for (file, bytes) in [
            ("src/lib.rs", source.as_bytes()),
            (path, b"pub fn find() {}"),
        ] {
            let scanned =
                parse_scanned_file(&parser, file, checksum::calculate(bytes), bytes).unwrap();
            replace_file(scope, &pool, &scanned).await.unwrap();
        }
        reconcile_project(&pool, scope).await.unwrap();
    }
    let url = format!("/api/projects/{}/graph", ids[0]);
    let (status, callees) =
        request(&app, Method::GET, &format!("{url}/callees"), &token, None).await;
    assert_eq!(status, StatusCode::OK, "{callees}");
    assert_eq!(callees.as_array().unwrap().len(), 1);
    assert_eq!(callees[0]["source_symbol"], "src/lib.rs::run");
    assert_eq!(callees[0]["target_path"], "src/local_target.rs");
    assert_eq!(callees[0]["target_symbol"], "src/local_target.rs::find");
    assert_eq!(callees[0]["status"], "resolved");
    for evidence in [
        "line",
        "source_sha256",
        "target_sha256",
        "graph_version",
        "index_version",
        "resolver_version",
    ] {
        assert!(!callees[0][evidence].is_null(), "{evidence}: {callees}");
    }
    for (route, expected) in [
        ("callers", 1),
        ("references", 1),
        ("dependencies", 0),
        ("tests", 0),
    ] {
        let (status, body) =
            request(&app, Method::GET, &format!("{url}/{route}"), &token, None).await;
        assert_eq!(status, StatusCode::OK, "{route}: {body}");
        assert_eq!(body.as_array().unwrap().len(), expected);
        assert!(!body.to_string().contains("private_other"));
    }
    let (status, body) = request(
        &app,
        Method::GET,
        &format!("{url}/impact?symbol=src%2Flocal_target.rs%3A%3Afind"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["callers"].as_array().unwrap().len(), 1);
    assert!(!body.to_string().contains("private_other"));
    for (limit, value) in [("max_nodes", 1), ("max_depth", 0), ("max_files", 1)] {
        let (status, trace) = request(
            &app,
            Method::POST,
            &format!("{url}/trace"),
            &token,
            Some(json!({"root_symbol":"src/lib.rs::run",limit:value})),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{trace}");
        assert_eq!(trace["truncated"], true, "{trace}");
        assert_eq!(trace["truncation_reason"], limit);
    }
    let new_source = b"pub fn find(_: i32) {}";
    let scanned = parse_scanned_file(
        &parser,
        "src/local_target.rs",
        checksum::calculate(new_source),
        new_source,
    )
    .unwrap();
    replace_file(CodeIndexScope::new(ids[0]).unwrap(), &pool, &scanned)
        .await
        .unwrap();
    let (_, exact) = request(&app, Method::GET, &format!("{url}/callees"), &token, None).await;
    assert_eq!(exact, json!([]));
    let (_, stale) = request(
        &app,
        Method::GET,
        &format!("{url}/callees?include_stale=true"),
        &token,
        None,
    )
    .await;
    assert_eq!(stale[0]["status"], "stale");
    assert_eq!(stale[0]["target_sha256"], callees[0]["target_sha256"]);
    sqlx::query("DELETE FROM projects WHERE id IN (?,?)")
        .bind(ids[0])
        .bind(ids[1])
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM users WHERE id=?")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
}

/// Verify ambiguous candidate evidence through the authenticated production API.
/// Kiểm tra evidence candidate mơ hồ qua API production có xác thực.
#[tokio::test]
async fn r12_candidate_api_returns_scoped_candidates() {
    use forgerust::modules::code_index::{
        file_scanner::parse_scanned_file, graph_reconciliation::reconcile_project,
        index_repository::replace_file, parser_registry::ParserRegistry, scope::CodeIndexScope,
    };
    use forgerust::modules::files::checksum;
    let pool = pool().await;
    let auth = settings();
    let (user, token) = admin_token(&pool, &auth).await;
    let n = format!("r12-{}", Uuid::new_v4().simple());
    let pid = sqlx::query("INSERT INTO projects(name,slug,root_path) VALUES(?,?,?)")
        .bind(&n)
        .bind(&n)
        .bind(format!("/tmp/{n}"))
        .execute(&pool)
        .await
        .unwrap()
        .last_insert_id();
    let scope = CodeIndexScope::new(pid).unwrap();
    let parser = ParserRegistry::with_supported_languages();
    for (path, bytes) in [
        ("src/lib.rs", b"pub mod ambiguous;".as_slice()),
        ("src/ambiguous.rs", b"pub struct FirstRepository; pub struct SecondRepository; impl FirstRepository { pub fn find(&self) {} } impl SecondRepository { pub fn find(&self) {} } pub fn call(repo: &dyn Repository) { repo.find(); }".as_slice()),
    ] {
        let scanned = parse_scanned_file(&parser, path, checksum::calculate(bytes), bytes).unwrap();
        replace_file(scope, &pool, &scanned).await.unwrap();
    }
    reconcile_project(&pool, scope).await.unwrap();
    let row: (u64,) =
        sqlx::query_as("SELECT edge_id FROM code_index_edge_candidates WHERE project_id=? LIMIT 1")
            .bind(pid)
            .fetch_one(&pool)
            .await
            .unwrap();
    let app = create_router(AppState::new(pool.clone(), auth));
    let (status, body) = request(
        &app,
        Method::GET,
        &format!("/api/projects/{pid}/graph/candidates/call/{:?}", row.0),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.as_array().unwrap().len() >= 2, "{body}");
    let (exact_status, exact) = request(
        &app,
        Method::GET,
        &format!("/api/projects/{pid}/graph/callees"),
        &token,
        None,
    )
    .await;
    assert_eq!(exact_status, StatusCode::OK);
    assert!(
        exact.as_array().unwrap().is_empty(),
        "ambiguous edge leaked into exact API: {exact}"
    );
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(pid)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM users WHERE id=?")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
}
