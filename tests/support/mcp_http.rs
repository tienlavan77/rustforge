//! Loopback HTTP client and disposable MariaDB fixtures for MCP acceptance.
//! HTTP client loopback và fixture MariaDB dùng một lần cho nghiệm thu MCP.

#![allow(dead_code)]

use std::{
    net::SocketAddr,
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use axum::{
    body::Body,
    http::{Method, Request, Response, StatusCode},
};
use forgerust::{
    app_state::AppState,
    config::{AuthSettings, Settings},
    infrastructure::database::{migration::run_migrations, pool::create_pool},
    server::router::create_router,
};
use http_body_util::BodyExt;
use hyper::body::Incoming;
use hyper_util::rt::TokioIo;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde_json::{Value, json};
use tokio::{
    net::{TcpListener, TcpStream},
    task::JoinHandle,
};
use uuid::Uuid;

/// Allocate disposable MCP fixture paths under the project-owned `.forgerust/tmp` directory.
/// Cấp phát đường dẫn fixture MCP tạm trong `.forgerust/tmp` thuộc project.
pub fn test_tmp_root(label: &str) -> std::path::PathBuf {
    let base = std::env::current_dir()
        .expect("test current directory")
        .join(".forgerust/tmp");
    std::fs::create_dir_all(&base).expect("create project test temporary directory");
    base.join(format!("{label}-{}", Uuid::new_v4().simple()))
}

pub const SESSIONS: &str = "/api/mcp/sessions";
pub const DEADLINE: Duration = Duration::from_secs(10);

pub struct Fixture {
    pub state: AppState,
    pub settings: Settings,
    users: Vec<u64>,
    projects: Vec<u64>,
    isolated: Option<(sqlx::MySqlPool, String)>,
}

/// Open a MariaDB client for an explicitly local disposable database.
/// Mở MariaDB client cho database kiểm thử cục bộ dùng một lần.
fn database_client(program: &str, url: &url::Url) -> tokio::process::Command {
    let host = url.host_str().expect("test database host");
    assert!(matches!(host, "127.0.0.1" | "localhost" | "[::1]"));
    assert!(
        url.query().is_none(),
        "dump fixture uses a plain local TCP URL"
    );
    let mut command = tokio::process::Command::new(program);
    command.kill_on_drop(true);
    command.args([
        "--no-defaults",
        "--protocol=TCP",
        "--host",
        host.trim_matches(['[', ']']),
    ]);
    command
        .arg("--port")
        .arg(url.port().unwrap_or(3306).to_string());
    let decode = |value: &str| {
        let encoded = value.replace('+', "%2B").replace('&', "%26");
        url::form_urlencoded::parse(format!("value={encoded}").as_bytes())
            .next()
            .unwrap()
            .1
            .into_owned()
    };
    command.arg("--user").arg(decode(url.username()));
    command.env_remove("MYSQL_PWD");
    if let Some(password) = url.password() {
        command.env("MYSQL_PWD", decode(password));
    }
    command
}

impl Fixture {
    /// Restore a full logical dump of one disposable schema into a separate target.
    /// Khôi phục bản dump logic đầy đủ của một schema dùng một lần sang đích riêng.
    pub async fn restore_dump(&self) -> (sqlx::MySqlPool, String) {
        use std::process::Stdio;
        use tokio::io::AsyncWriteExt;

        let Some((owner, source)) = &self.isolated else {
            panic!("restore requires isolated fixture");
        };
        let mut url = url::Url::parse(&self.settings.database.url).unwrap();
        let dump = tokio::time::timeout(
            DEADLINE,
            database_client("mariadb-dump", &url)
                .args([
                    "--single-transaction",
                    "--skip-lock-tables",
                    "--no-tablespaces",
                    source,
                ])
                .output(),
        )
        .await
        .expect("disposable logical dump timed out")
        .expect("mariadb-dump is required for MCP recovery acceptance");
        assert!(dump.status.success(), "disposable logical dump failed");
        assert!(!dump.stdout.is_empty());

        let target = format!("forgerust_mcp_restore_{}", Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE DATABASE `{target}`"))
            .execute(owner)
            .await
            .unwrap();
        // Remove dump lock statements so a disposable restore only needs table DDL/DML privileges.
        // Loại bỏ câu lệnh lock để restore disposable chỉ cần quyền DDL/DML bảng.
        let restore_dump = dump
            .stdout
            .split(|byte| *byte == b'\n')
            .filter(|line| {
                let text = String::from_utf8_lossy(line);
                !text.starts_with("LOCK TABLES") && !text.starts_with("UNLOCK TABLES")
            })
            .flat_map(|line| line.iter().copied().chain(std::iter::once(b'\n')))
            .collect::<Vec<_>>();
        let mut restore = database_client("mariadb", &url)
            .arg(&target)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("mariadb client is required for MCP recovery acceptance");
        let mut input = restore.stdin.take().unwrap();
        let restored = tokio::time::timeout(DEADLINE, async {
            input.write_all(&restore_dump).await?;
            drop(input);
            restore.wait().await
        })
        .await;
        if !matches!(restored, Ok(Ok(status)) if status.success()) {
            if tokio::time::timeout(DEADLINE, restore.kill())
                .await
                .is_err()
            {
                panic!("disposable restore client could not be stopped");
            }
            sqlx::query(&format!("DROP DATABASE `{target}`"))
                .execute(owner)
                .await
                .unwrap();
            panic!("disposable logical restore failed");
        }
        let mut settings = self.settings.database.clone();
        url.set_path(&target);
        settings.url = url.to_string();
        let pool = create_pool(&settings).await.unwrap();
        (pool, target)
    }

    /// Drop a restored disposable schema through the fixture owner connection.
    /// Xóa schema restore disposable qua connection owner của fixture.
    pub async fn drop_restore(&self, pool: sqlx::MySqlPool, schema: &str) {
        pool.close().await;
        let Some((owner, _)) = &self.isolated else {
            return;
        };
        sqlx::query(&format!("DROP DATABASE `{schema}`"))
            .execute(owner)
            .await
            .unwrap();
    }
    /// Load production settings and migrate the configured test database.
    /// Nạp cấu hình production và chạy migration database kiểm thử.
    pub async fn new() -> Self {
        let settings = Settings::from_env().unwrap();
        let pool = create_pool(&settings.database).await.unwrap();
        run_migrations(&pool).await.unwrap();
        Self {
            state: AppState::new(pool, settings.auth.clone()),
            settings,
            users: vec![],
            projects: vec![],
            isolated: None,
        }
    }

    /// Migrate a unique disposable schema without clearing configured application tables.
    /// Migrate schema tạm duy nhất mà không xóa bảng ứng dụng đã cấu hình.
    pub async fn isolated() -> Self {
        let mut settings = Settings::from_env().unwrap();
        let base = std::env::var("FORGERUST_MCP_TEST_DATABASE_URL")
            .unwrap_or_else(|_| settings.database.url.clone());
        let mut url = url::Url::parse(&base).expect("valid test DB URL");
        let schema = format!("forgerust_mcp_test_{}", Uuid::new_v4().simple());
        let owner = sqlx::mysql::MySqlPoolOptions::new()
            .max_connections(2)
            .min_connections(0)
            .acquire_timeout(Duration::from_secs(30))
            .idle_timeout(Some(Duration::from_secs(5)))
            .connect(&base)
            .await
            .expect("connect to MariaDB fixture");
        sqlx::query(&format!("CREATE DATABASE `{schema}`"))
            .execute(&owner)
            .await
            .expect("fixture requires CREATE DATABASE; set FORGERUST_MCP_TEST_DATABASE_URL");
        url.set_path(&schema);
        settings.database.url = url.to_string();
        let pool = sqlx::mysql::MySqlPoolOptions::new()
            .max_connections(2)
            .min_connections(0)
            .acquire_timeout(Duration::from_secs(30))
            .idle_timeout(Some(Duration::from_secs(5)))
            .connect(&settings.database.url)
            .await
            .unwrap();
        run_migrations(&pool).await.unwrap();
        Self {
            state: AppState::new(pool, settings.auth.clone()),
            settings,
            users: vec![],
            projects: vec![],
            isolated: Some((owner, schema)),
        }
    }

    /// Create an active user with optional Admin role stored in MariaDB.
    /// Tạo user active với role Admin tùy chọn được lưu trong MariaDB.
    pub async fn user(&mut self, admin: bool) -> u64 {
        let suffix = Uuid::new_v4().simple();
        let user = sqlx::query(
            "INSERT INTO users(username,email,password_hash,is_active) VALUES (?,?,?,1)",
        )
        .bind(format!("mcp-http-{suffix}"))
        .bind(format!("{suffix}@example.test"))
        .bind("fixture")
        .execute(&self.state.db)
        .await
        .unwrap()
        .last_insert_id();
        self.users.push(user);
        if admin {
            let rows = sqlx::query("INSERT INTO user_roles(user_id,role_id) SELECT ?,id FROM roles WHERE role_key='admin'")
                .bind(user).execute(&self.state.db).await.unwrap().rows_affected();
            assert_eq!(rows, 1);
        }
        user
    }

    /// Sign a production-format token for a disposable test user.
    /// Ký token định dạng production cho user kiểm thử dùng một lần.
    pub fn token(&self, user: u64, expired: bool) -> String {
        token(&self.settings.auth, user, expired)
    }

    /// Register a disposable project whose files can be written through FileService.
    /// Đăng ký project dùng một lần để ghi file qua FileService.
    pub async fn project(&mut self, root: &Path) -> u64 {
        let slug = format!("mcp-http-{}", Uuid::new_v4().simple());
        let id = sqlx::query(
            "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES (?,?,?,0,'stopped')",
        )
        .bind(&slug)
        .bind(&slug)
        .bind(root.to_str().unwrap())
        .execute(&self.state.db)
        .await
        .unwrap()
        .last_insert_id();
        self.projects.push(id);
        self.state.files.create_project_root(id).await.unwrap();
        id
    }

    /// Delete records owned by this fixture.
    /// Xóa các bản ghi thuộc fixture này.
    pub async fn cleanup(self) {
        if let Some((owner, schema)) = self.isolated {
            self.state.db.close().await;
            sqlx::query(&format!("DROP DATABASE `{schema}`"))
                .execute(&owner)
                .await
                .unwrap();
            return;
        }
        for id in self.projects {
            sqlx::query("DELETE FROM projects WHERE id=?")
                .bind(id)
                .execute(&self.state.db)
                .await
                .unwrap();
        }
        for id in self.users {
            sqlx::query("DELETE FROM users WHERE id=?")
                .bind(id)
                .execute(&self.state.db)
                .await
                .unwrap();
        }
    }
}

/// Construct current or expired JWT claims; project permissions always come from DB roles.
/// Tạo JWT còn hạn hoặc hết hạn; quyền project luôn lấy từ role trong DB.
fn token(settings: &AuthSettings, user: u64, expired: bool) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let (iat, exp) = if expired {
        (now - 3600, now - 1200)
    } else {
        (now, now + 900)
    };
    encode(
        &Header::new(Algorithm::HS256),
        &json!({
            "sub":user.to_string(), "jti":Uuid::new_v4(), "iss":settings.jwt_issuer,
            "aud":settings.jwt_audience,"iat":iat,"exp":exp
        }),
        &EncodingKey::from_secret(settings.jwt_secret.as_bytes()),
    )
    .unwrap()
}

pub struct Http {
    pub address: SocketAddr,
    task: JoinHandle<()>,
}

impl Http {
    /// Serve the unmodified production router over a real loopback TCP listener.
    /// Chạy router production nguyên bản trên TCP listener loopback thật.
    pub async fn serve(state: AppState) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let task = tokio::spawn(async move {
            axum::serve(listener, create_router(state)).await.unwrap();
        });
        Self { address, task }
    }

    /// Send HTTP/1.1 over one connection without buffering response streams.
    /// Gửi HTTP/1.1 qua một kết nối mà không buffer stream phản hồi.
    pub async fn send(&self, request: Request<Body>) -> Wire {
        let address = self.address;
        tokio::time::timeout(DEADLINE, async {
            let socket = TcpStream::connect(address).await.unwrap();
            let (mut sender, connection) =
                hyper::client::conn::http1::handshake(TokioIo::new(socket))
                    .await
                    .unwrap();
            let task = tokio::spawn(async move {
                let _ = connection.await;
            });
            let response = sender.send_request(request).await.unwrap();
            Wire {
                response,
                task,
                sse_bytes: Vec::new(),
            }
        })
        .await
        .expect("HTTP response headers deadline")
    }

    /// Send a request and decode its finite JSON body, if present.
    /// Gửi request và giải mã body JSON hữu hạn nếu có.
    pub async fn json(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        value: Value,
    ) -> (StatusCode, Value) {
        self.send(request(method, path, token, value))
            .await
            .json()
            .await
    }

    /// Create an owned MCP session for a project or global scope.
    /// Tạo phiên MCP thuộc chủ sở hữu cho project hoặc phạm vi global.
    pub async fn open(&self, token: &str, project: Option<u64>) -> String {
        let (status, response) = self
            .json(
                Method::POST,
                SESSIONS,
                Some(token),
                json!({"project_id":project}),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{response}");
        assert_eq!(response["session"]["project_id"], json!(project));
        response["session"]["session_id"].as_str().unwrap().into()
    }

    /// Invoke a JSON-RPC method through the HTTP message endpoint.
    /// Gọi method JSON-RPC qua endpoint HTTP message.
    pub async fn rpc(
        &self,
        token: &str,
        id: &str,
        method: &str,
        params: Value,
    ) -> (StatusCode, Value) {
        self.json(
            Method::POST,
            &path(id, "/messages"),
            Some(token),
            rpc(method, params),
        )
        .await
    }

    /// Initialize or refresh the session and return the live snapshot revision.
    /// Khởi tạo hoặc refresh phiên rồi trả revision snapshot live.
    pub async fn init(&self, token: &str, id: &str) -> u64 {
        let (status, response) = self.rpc(token, id, "initialize", json!({})).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(response["result"]["session_id"], id);
        assert_eq!(
            response["result"]["capabilities"]["tools"]["listChanged"],
            true
        );
        response["result"]["snapshot_revision"].as_u64().unwrap()
    }

    /// Call a shared skill tool through the production HTTP router.
    /// Gọi tool skill dùng chung qua router HTTP production.
    pub async fn tool(
        &self,
        token: &str,
        id: &str,
        name: &str,
        arguments: Value,
    ) -> (StatusCode, Value) {
        self.rpc(
            token,
            id,
            "tools/call",
            json!({"name":name,"arguments":arguments}),
        )
        .await
    }
}

impl Drop for Http {
    /// Stop accepting new connections when the fixture ends.
    /// Ngừng nhận kết nối mới khi fixture kết thúc.
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub struct Wire {
    pub response: Response<Incoming>,
    task: JoinHandle<()>,
    sse_bytes: Vec<u8>,
}

impl Wire {
    /// Read a bounded test response and redact non-JSON text from diagnostics.
    /// Đọc response kiểm thử hữu hạn và không in text ngoài JSON vào chẩn đoán.
    pub async fn json(mut self) -> (StatusCode, Value) {
        let status = self.response.status();
        let bytes = tokio::time::timeout(DEADLINE, self.response.body_mut().collect())
            .await
            .unwrap()
            .unwrap()
            .to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    /// Read and parse one SSE JSON record even when TCP splits an event.
    /// Đọc và giải mã một bản ghi SSE JSON kể cả khi TCP chia nhỏ event.
    pub async fn event(&mut self) -> Option<Value> {
        loop {
            if let Some(end) = self.sse_bytes.windows(2).position(|w| w == b"\n\n") {
                let frame: Vec<_> = self.sse_bytes.drain(..end + 2).collect();
                if let Some(data) = std::str::from_utf8(&frame)
                    .unwrap()
                    .lines()
                    .find_map(|line| line.strip_prefix("data: "))
                {
                    return Some(serde_json::from_str(data).unwrap());
                }
                continue;
            }
            let frame = self.response.body_mut().frame().await?.unwrap();
            if let Ok(data) = frame.into_data() {
                self.sse_bytes.extend_from_slice(&data);
            }
        }
    }
}

impl Drop for Wire {
    /// Disconnect the real HTTP client, including an open SSE connection.
    /// Ngắt HTTP client thật, kể cả kết nối SSE đang mở.
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Build a trusted test request with optional Bearer credentials.
/// Tạo request kiểm thử với Bearer credential tùy chọn.
pub fn request(method: Method, path: &str, token: Option<&str>, value: Value) -> Request<Body> {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header("Host", "localhost");
    if let Some(token) = token {
        request = request.header("Authorization", format!("Bearer {token}"));
    }
    let body = if value.is_null() {
        Body::empty()
    } else {
        request = request.header("Content-Type", "application/json");
        Body::from(value.to_string())
    };
    request.body(body).unwrap()
}

/// Build a JSON-RPC 2.0 request with a known correlation ID.
/// Tạo request JSON-RPC 2.0 với ID đối chiếu cố định.
pub fn rpc(method: &str, params: Value) -> Value {
    json!({"jsonrpc":"2.0","id":9,"method":method,"params":params})
}

/// Return the route for a single MCP session or one of its resources.
/// Trả route của một phiên MCP hoặc một tài nguyên của phiên.
pub fn path(id: &str, suffix: &str) -> String {
    format!("{SESSIONS}/{id}{suffix}")
}
