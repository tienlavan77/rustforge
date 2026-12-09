//! Production CLI acceptance tests for MCP stdio and scoped skill loading.
//! Kiểm thử nghiệm thu CLI thật cho MCP stdio và tải skill theo phạm vi.

use std::{
    path::{Path, PathBuf},
    process::{Output, Stdio},
    time::Duration,
};

use forgerust::{
    config::Settings,
    infrastructure::database::{migration::run_migrations, pool::create_pool},
    modules::{
        code_index::{job_queue::IndexJobQueue, scope::CodeIndexScope},
        files::service::FileService,
        skills::{
            ingest::{SkillIngestRequest, SkillIngestSource, ingest},
            load::{MAX_CONTENT_BYTES, MAX_REFERENCE_BYTES},
            model::{SkillMetadata, SkillReferenceInput, SkillScope},
        },
    },
};
use serde_json::{Value, json};
use sqlx::MySqlPool;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
};
use uuid::Uuid;

/// Own the temporary roots used by a production subprocess.
/// Quản lý các root tạm được tiến trình thật sử dụng.
struct Roots(PathBuf);

impl Roots {
    /// Create a unique unregistered working directory.
    /// Tạo thư mục làm việc riêng chưa đăng ký.
    fn new() -> Self {
        let base = std::env::current_dir().unwrap().join(".forgerust/tmp");
        std::fs::create_dir_all(&base).unwrap();
        let root = base.join(format!("mcp-r2-{}", Uuid::new_v4().simple()));
        std::fs::create_dir(&root).unwrap();
        Self(root.canonicalize().unwrap())
    }
}

impl Drop for Roots {
    /// Remove the disposable roots after the test.
    /// Xóa các root tạm sau kiểm thử.
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Execute the real MCP binary with an isolated cwd and configured global root.
/// Chạy binary MCP thật với cwd cô lập và global root đã cấu hình.
async fn run(cwd: &Path, global: &Path, options: &[&str], input: String) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_forgerust"))
        .arg("mcp-server")
        .args(options)
        .current_dir(cwd)
        .env("FORGERUST_GLOBAL_SKILLS_ROOT", global)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    tokio::time::timeout(Duration::from_secs(20), async {
        let (output, _) = tokio::join!(child.wait_with_output(), async move {
            stdin.write_all(input.as_bytes()).await
        });
        output.unwrap()
    })
    .await
    .expect("MCP child must exit on EOF")
}

/// Encode requests and decode every stdout line as one JSON-RPC response.
/// Mã hóa request và kiểm tra từng dòng stdout là một phản hồi JSON-RPC.
async fn exchange(cwd: &Path, global: &Path, options: &[&str], requests: &[Value]) -> Vec<Value> {
    let input = requests
        .iter()
        .map(|request| format!("{request}\n"))
        .collect::<String>();
    let output = run(cwd, global, options, input).await;
    responses(output)
}

/// Assert clean subprocess output and parse protocol messages.
/// Xác nhận output tiến trình sạch rồi phân tích thông điệp giao thức.
fn responses(output: Output) -> Vec<Value> {
    assert!(
        output.status.success(),
        "status={} stderr={} stdout={}",
        output.status,
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(output.stderr.is_empty());
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| {
            let value: Value = serde_json::from_str(line).unwrap();
            assert_eq!(value["jsonrpc"], "2.0");
            value
        })
        .collect()
}

/// Construct a request for a static tool.
/// Tạo request cho một tool tĩnh.
fn call(id: u64, name: &str, arguments: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":arguments}})
}

/// Check real bootstrap, malformed frames, notifications, and continued service.
/// Kiểm tra khởi động thật, frame lỗi, notification và tiếp tục phục vụ.
#[tokio::test]
async fn binary_stdio_protocol() {
    Settings::from_env().unwrap();
    let roots = Roots::new();
    let requests = [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized","params":{}}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
        json!({"jsonrpc":"2.0","id":3,"method":"missing"}),
        call(4, "missing", json!({})),
        call(5, "skills_discover", json!({})),
        call(6, "skills_discover", json!({"query":42})),
        call(7, "skills_discover", json!({"query":"a".repeat(513)})),
        call(8, "skills_discover", json!({"query":"test","limit":51})),
        call(
            9,
            "skills_discover",
            json!({"query":"test","root_path":"../private"}),
        ),
        call(
            10,
            "skills_discover",
            json!({"query":"test","root_path":"https://example.invalid/SKILL.md"}),
        ),
        json!({"jsonrpc":"2.0","id":11,"method":"ping"}),
    ];
    let mut input = format!("broken-json\n{}\n", "x".repeat(70_000));
    for request in requests {
        input.push_str(&format!("{request}\n"));
    }
    let messages = responses(run(&roots.0, &roots.0, &[], input).await);
    assert_eq!(messages.len(), 13);
    assert_eq!(messages[0]["error"]["code"], -32700);
    assert_eq!(messages[1]["error"]["message"], "request_too_large");
    assert_eq!(
        messages[2]["result"]["capabilities"]["tools"]["listChanged"],
        true
    );
    let tools = messages[3]["result"]["tools"].as_array().unwrap();
    assert_eq!(
        tools
            .iter()
            .map(|v| v["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["skills_discover", "skills_load", "skills_discover_and_load"]
    );
    assert!(
        tools[2]["description"]
            .as_str()
            .unwrap()
            .contains("Before coding")
    );
    assert!(
        tools[1]["inputSchema"]["properties"]
            .get("project_id")
            .is_none()
    );
    assert_eq!(messages[4]["error"]["code"], -32601);
    assert_eq!(messages[5]["error"]["message"], "tool_not_found");
    for msg in &messages[6..12] {
        assert_eq!(msg["error"]["message"], "invalid_request");
    }
    assert_eq!(messages[12]["result"], json!({}));
}

/// Exercise live code_search to code_read handoff through a real MCP subprocess.
/// Kiểm tra handoff code_search sang code_read thật qua subprocess MCP.
#[tokio::test]
async fn binary_code_search_to_code_read_handoff() {
    let settings = Settings::from_env().unwrap();
    let pool = create_pool(&settings.database).await.unwrap();
    run_migrations(&pool).await.unwrap();
    let roots = Roots::new();
    let root = roots.0.join("code-read");
    let project = register(&pool, &root).await;
    let files = FileService::new(pool.clone());
    let source = b"pub struct StdioCodeReadFixture;\nimpl StdioCodeReadFixture {\n    pub fn live_symbol(&self) {}\n}\n";
    let written = files
        .write_file(project, "src/fixture.rs", source, None)
        .await
        .unwrap();
    let queue = IndexJobQueue::new(pool.clone());
    let scope = CodeIndexScope::new(project).unwrap();
    queue
        .enqueue(scope, "src/fixture.rs", "rebuild", Some(&written.checksum))
        .await
        .unwrap();
    let mut shutdown = tokio::sync::watch::channel(false).1;
    forgerust::worker::index_worker::run_until_idle(
        project,
        pool.clone(),
        files.clone(),
        &mut shutdown,
    )
    .await
    .unwrap();
    let job_status: String = sqlx::query_scalar(
        "SELECT status FROM code_index_jobs WHERE project_id=? AND path='src/fixture.rs' ORDER BY id DESC LIMIT 1",
    )
    .bind(project)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(job_status, "completed");
    let indexed_checksum: String = sqlx::query_scalar(
        "SELECT sha256 FROM code_index_files WHERE project_id=? AND path='src/fixture.rs'",
    )
    .bind(project)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(indexed_checksum, written.checksum);
    sqlx::query("UPDATE code_index_metadata SET status='ready' WHERE project_id=?")
        .bind(project)
        .execute(&pool)
        .await
        .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_forgerust"))
        .args(["mcp-server", "--project-id", &project.to_string()])
        .current_dir(&roots.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap()).lines();
    let requests = [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
        call(3, "code_search", json!({"query":"live_symbol","limit":10})),
    ];
    for request in requests {
        stdin
            .write_all(format!("{request}\n").as_bytes())
            .await
            .unwrap();
    }
    let _initialize: Value =
        serde_json::from_str(&stdout.next_line().await.unwrap().unwrap()).unwrap();
    let list: Value = serde_json::from_str(&stdout.next_line().await.unwrap().unwrap()).unwrap();
    let names = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect::<Vec<_>>();
    assert!(names.contains(&"code_search"));
    assert!(names.contains(&"code_read"));
    assert!(names.contains(&"code_grep"));
    let search: Value = serde_json::from_str(&stdout.next_line().await.unwrap().unwrap()).unwrap();
    let hit = &search["result"]["structuredContent"]["results"][0];
    assert_eq!(hit["path"], "src/fixture.rs");
    let grep = call(
        31,
        "code_grep",
        json!({"mode":"matches","pattern":"live_symbol","include_symbols":true}),
    );
    stdin
        .write_all(format!("{grep}\n").as_bytes())
        .await
        .unwrap();
    let grep_response: Value =
        serde_json::from_str(&stdout.next_line().await.unwrap().unwrap()).unwrap();
    assert_eq!(
        grep_response["result"]["structuredContent"]["matches"][0]["path"],
        "src/fixture.rs"
    );
    assert!(grep_response["result"]["structuredContent"]["matches"][0]["symbol_key"].is_string());
    // Line-range arguments must be rejected by MCP schema.
    // Tham số start_line/end_line phải bị schema MCP từ chối.
    let rejected_lines = call(
        40,
        "code_read",
        json!({"path":hit["path"],"start_line":1,"end_line":4}),
    );
    stdin
        .write_all(format!("{rejected_lines}\n").as_bytes())
        .await
        .unwrap();
    let rejected_response: Value =
        serde_json::from_str(&stdout.next_line().await.unwrap().unwrap()).unwrap();
    assert_eq!(rejected_response["error"]["message"], "invalid_request");

    let read = call(
        4,
        "code_read",
        json!({"path":hit["path"],"symbol":hit["name"],"expected_sha256":hit["sha256"]}),
    );
    stdin
        .write_all(format!("{read}\n").as_bytes())
        .await
        .unwrap();
    let response: Value =
        serde_json::from_str(&stdout.next_line().await.unwrap().unwrap()).unwrap();
    assert!(
        response["result"]["structuredContent"]["content"]
            .as_str()
            .unwrap()
            .contains("live_symbol")
    );
    assert_eq!(
        response["result"]["structuredContent"]["sha256"],
        written.checksum
    );
    assert_eq!(
        response["result"]["structuredContent"]["stale_against_index"],
        false
    );

    // Mutate source via FileService: code_read must reject stale_index until worker refreshes.
    // Sửa source qua FileService: code_read phải trả stale_index cho tới khi worker cập nhật.
    let updated_source = b"pub struct StdioCodeReadFixture;\nimpl StdioCodeReadFixture {\n    pub fn live_symbol(&self) {}\n    pub fn refreshed_symbol(&self) -> usize { 42 }\n}\n";
    let updated = files
        .write_file(
            project,
            "src/fixture.rs",
            updated_source,
            Some(&written.checksum),
        )
        .await
        .unwrap();
    assert_ne!(updated.checksum, written.checksum);

    let stale_read = call(
        5,
        "code_read",
        json!({"path":"src/fixture.rs","symbol":"live_symbol"}),
    );
    stdin
        .write_all(format!("{stale_read}\n").as_bytes())
        .await
        .unwrap();
    let stale_response: Value =
        serde_json::from_str(&stdout.next_line().await.unwrap().unwrap()).unwrap();
    assert_eq!(stale_response["error"]["message"], "stale_index");
    assert!(stale_response.get("result").is_none());

    queue
        .enqueue(scope, "src/fixture.rs", "modify", Some(&updated.checksum))
        .await
        .unwrap();
    let mut refresh_shutdown = tokio::sync::watch::channel(false).1;
    forgerust::worker::index_worker::run_until_idle(
        project,
        pool.clone(),
        files.clone(),
        &mut refresh_shutdown,
    )
    .await
    .unwrap();
    let refreshed_job_status: String = sqlx::query_scalar(
        "SELECT status FROM code_index_jobs WHERE project_id=? AND path='src/fixture.rs' ORDER BY id DESC LIMIT 1",
    )
    .bind(project)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(refreshed_job_status, "completed");
    let refreshed_checksum: String = sqlx::query_scalar(
        "SELECT sha256 FROM code_index_files WHERE project_id=? AND path='src/fixture.rs'",
    )
    .bind(project)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(refreshed_checksum, updated.checksum);

    let search_refreshed = call(
        6,
        "code_search",
        json!({"query":"refreshed_symbol","limit":10}),
    );
    stdin
        .write_all(format!("{search_refreshed}\n").as_bytes())
        .await
        .unwrap();
    let search2: Value = serde_json::from_str(&stdout.next_line().await.unwrap().unwrap()).unwrap();
    let hit2 = &search2["result"]["structuredContent"]["results"][0];
    assert_eq!(hit2["path"], "src/fixture.rs");
    assert_eq!(hit2["sha256"], updated.checksum);

    let read_refreshed = call(
        7,
        "code_read",
        json!({"path":hit2["path"],"symbol":hit2["symbol_key"],"expected_sha256":hit2["sha256"]}),
    );
    stdin
        .write_all(format!("{read_refreshed}\n").as_bytes())
        .await
        .unwrap();
    let response2: Value =
        serde_json::from_str(&stdout.next_line().await.unwrap().unwrap()).unwrap();
    assert!(
        response2["result"]["structuredContent"]["content"]
            .as_str()
            .unwrap()
            .contains("refreshed_symbol")
    );
    assert_eq!(
        response2["result"]["structuredContent"]["sha256"],
        updated.checksum
    );
    assert_eq!(
        response2["result"]["structuredContent"]["stale_against_index"],
        false
    );
    drop(stdin);
    assert!(child.wait().await.unwrap().success());
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(project)
        .execute(&pool)
        .await
        .unwrap();
}

/// Verify a bound production MCP subprocess exposes and dispatches code_grep.
/// Kiểm tra subprocess MCP production đã bind expose và dispatch code_grep.
#[tokio::test]
async fn binary_code_grep_bound_dispatch_and_validation() {
    let settings = Settings::from_env().unwrap();
    let pool = create_pool(&settings.database).await.unwrap();
    run_migrations(&pool).await.unwrap();
    let roots = Roots::new();
    let project = register(&pool, &roots.0).await;
    let files = FileService::new(pool.clone());
    files
        .write_file(project, "src/greet.rs", b"needle\n", None)
        .await
        .unwrap();
    let responses = exchange(&roots.0, &roots.0, &["--project-id", &project.to_string()], &[
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"code_grep","arguments":{"mode":"matches","pattern":"needle"}}}),
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"code_grep","arguments":{"mode":"matches","patterns":["needle"],"paths":["src"],"glob":["**/*.rs"],"iglob":null,"file_type":["rust"],"type_not":null,"case_mode":"sensitive","sort":"path","include_symbols":false,"limit":1}}}),
        json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"code_grep","arguments":{"mode":"matches","pattern":"needle","unknown":true}}}),
    ]).await;
    assert!(
        responses[1]["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["name"] == "code_grep")
    );
    assert_eq!(
        responses[2]["result"]["structuredContent"]["matches"][0]["path"],
        "src/greet.rs"
    );
    assert_eq!(
        responses[3]["result"]["structuredContent"]["matches"][0]["path"],
        "src/greet.rs"
    );
    assert_eq!(responses[4]["error"]["message"], "invalid_request");
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(project)
        .execute(&pool)
        .await
        .unwrap();
}

/// Verify MCP code-grep isolation, denylist and unbound authorization boundaries.
/// Kiểm tra isolation MCP code-grep, denylist và boundary authorization khi chưa bind.
#[tokio::test]
async fn binary_code_grep_security_matrix() {
    let settings = Settings::from_env().unwrap();
    let pool = create_pool(&settings.database).await.unwrap();
    run_migrations(&pool).await.unwrap();
    let roots = Roots::new();
    let project = register(&pool, &roots.0).await;
    let files = FileService::new(pool.clone());
    files
        .write_file(project, "src/ok.rs", b"secret needle", None)
        .await
        .unwrap();
    let bound = exchange(
        &roots.0,
        &roots.0,
        &["--project-id", &project.to_string()],
        &[
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
            call(
                2,
                "code_grep",
                json!({"mode":"matches","pattern":"needle","path":".env"}),
            ),
            call(
                3,
                "code_grep",
                json!({"mode":"matches","pattern":"needle","path":"/etc"}),
            ),
            call(
                4,
                "code_grep",
                json!({"mode":"matches","pattern":"needle","project_id":project + 1}),
            ),
        ],
    )
    .await;
    assert_eq!(bound[1]["error"]["message"], "denied_path");
    assert_eq!(bound[2]["error"]["message"], "invalid_path");
    assert_eq!(bound[3]["error"]["message"], "invalid_request");
    let unbound = exchange(
        &Roots::new().0,
        &roots.0,
        &[],
        &[
            json!({"jsonrpc":"2.0","id":5,"method":"initialize","params":{}}),
            call(6, "code_grep", json!({"mode":"matches","pattern":"needle"})),
        ],
    )
    .await;

    assert_eq!(unbound[1]["error"]["message"], "tool_not_allowed");
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(project)
        .execute(&pool)
        .await
        .unwrap();
}

/// Spawn the real binary and verify a trusted side-channel notification precedes a response.
/// Chạy binary thật và xác nhận side-channel đáng tin cậy phát notification trước response.
#[tokio::test]
async fn real_subprocess_operator_mutation_emits_ordered_notification() {
    let roots = Roots::new();
    let control = roots.0.join("operator.control");
    let mut child = Command::new(env!("CARGO_BIN_EXE_forgerust"))
        .arg("mcp-server")
        .current_dir(&roots.0)
        .env("FORGERUST_MCP_OPERATOR_TEST", "1")
        .env("FORGERUST_MCP_OPERATOR_FILE", &control)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap()).lines();
    stdin
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}\n")
        .await
        .unwrap();
    let init: Value = serde_json::from_str(&stdout.next_line().await.unwrap().unwrap()).unwrap();
    assert_eq!(init["result"]["capabilities"]["tools"]["listChanged"], true);
    std::fs::write(&control, "disable skills_discover 1").unwrap();
    stdin
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\",\"params\":{}}\n")
        .await
        .unwrap();
    let notification: Value =
        serde_json::from_str(&stdout.next_line().await.unwrap().unwrap()).unwrap();
    let response: Value =
        serde_json::from_str(&stdout.next_line().await.unwrap().unwrap()).unwrap();
    assert_eq!(notification["method"], "notifications/tools/list_changed");
    assert!(notification.get("id").is_none());
    assert_eq!(response["id"], 2);
    assert_eq!(response["result"], json!({}));
    drop(stdin);
    assert!(child.wait().await.unwrap().success());
}

/// Register a disposable project and write its metadata through FileService.
/// Đăng ký project tạm và ghi metadata qua FileService.
async fn register(pool: &MySqlPool, root: &Path) -> u64 {
    let slug = format!("mcp-{}", Uuid::new_v4().simple());
    let id = sqlx::query(
        "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES (?,?,?,0,'stopped')",
    )
    .bind(&slug)
    .bind(&slug)
    .bind(root.to_str().unwrap())
    .execute(pool)
    .await
    .unwrap()
    .last_insert_id();
    let files = FileService::new(pool.clone());
    files.create_project_root(id).await.unwrap();
    files
        .write_file(
            id,
            ".forgerust/project.json",
            &serde_json::to_vec(&json!({
                "id":id,"name":slug,"slug":slug,"root_path":root
            }))
            .unwrap(),
            None,
        )
        .await
        .unwrap();
    id
}

/// Publish deterministic catalog evidence for a disposable skill fixture.
/// Lưu bằng chứng catalog cho skill kiểm thử riêng.
async fn fixture(
    pool: &MySqlPool,
    scope: SkillScope,
    slug: String,
    locator: &str,
    body: &str,
    reference: Option<&str>,
) -> u64 {
    let project = matches!(scope, SkillScope::Project(_));
    let references = reference
        .into_iter()
        .map(|content| SkillReferenceInput {
            relative_path: locator.replace("SKILL.md", "references/rules.md"),
            title: "Rules".into(),
            content: content.into(),
            content_checksum: String::new(),
        })
        .collect();
    ingest(
        pool,
        SkillIngestRequest {
            scope,
            source: SkillIngestSource::Folder,
            metadata: SkillMetadata {
                name: slug.clone(),
                slug,
                description: "MCP acceptance fixture".into(),
                version: "1".into(),
                languages: vec!["rust".into()],
                tasks: vec!["coding".into()],
                triggers: vec![],
                priority: 1,
                precedence: if project { "project" } else { "global" }.into(),
                source_path: locator.into(),
            },
            content: body.into(),
            references,
        },
    )
    .await
    .unwrap()
    .skill_id
}

/// Build a load request from discovery evidence without a project override.
/// Tạo request tải từ bằng chứng tìm kiếm, không ghi đè project.
fn load_args(hit: &Value) -> Value {
    json!({"skill_id":hit["skill_id"],"scope":hit["scope"],"expected_checksum":hit["content_checksum"],
        "expected_revision":hit["source_revision"],"include_references":true,"reference_limit":1})
}

/// Assert startup failure yields no protocol session and safe diagnostics.
/// Xác nhận lỗi khởi động không mở phiên và thông báo không lộ chi tiết.
async fn startup_error(cwd: &Path, global: &Path, options: &[&str], expected: &str) {
    let output = run(cwd, global, options, String::new()).await;
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains(expected), "{stderr}");
    assert!(!stderr.contains(cwd.to_str().unwrap()));
}

/// Check a session revalidates status after discovery and before reading a file.
/// Kiểm tra phiên xác minh lại trạng thái sau khi tìm và trước khi đọc file.
async fn rejects_inactive_after_discovery(
    pool: &MySqlPool,
    cwd: &Path,
    global: &Path,
    project: u64,
    skill: u64,
    discover: &Value,
    load: &Value,
) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_forgerust"))
        .args(["mcp-server", "--project-id", &project.to_string()])
        .env("FORGERUST_GLOBAL_SKILLS_ROOT", global)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap()).lines();
    tokio::time::timeout(Duration::from_secs(20), async {
        for status in ["stale", "deleted", "invalid"] {
            sqlx::query("UPDATE skills SET status='active' WHERE id=? AND project_id=?")
                .bind(skill)
                .bind(project)
                .execute(pool)
                .await
                .unwrap();
            stdin
                .write_all(format!("{discover}\n").as_bytes())
                .await
                .unwrap();
            let reply: Value =
                serde_json::from_str(&stdout.next_line().await.unwrap().unwrap()).unwrap();
            assert!(
                reply["result"]["structuredContent"]["results"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|r| r["skill_id"] == skill)
            );
            sqlx::query("UPDATE skills SET status=? WHERE id=? AND project_id=?")
                .bind(status)
                .bind(skill)
                .bind(project)
                .execute(pool)
                .await
                .unwrap();
            stdin
                .write_all(format!("{load}\n").as_bytes())
                .await
                .unwrap();
            let reply: Value =
                serde_json::from_str(&stdout.next_line().await.unwrap().unwrap()).unwrap();
            assert_eq!(reply["error"]["message"], "skill_not_active");
        }
        drop(stdin);
        assert!(child.wait().await.unwrap().success());
    })
    .await
    .expect("Session must reject inactive skills and exit on EOF");
}

/// Exercise project resolution, visible skills, real files and guarded loads through stdio.
/// Kiểm tra resolve project, visibility, file thật và guard tải skill qua stdio.
#[tokio::test]
async fn binary_scoped_skill_workflow() {
    let settings = Settings::from_env().unwrap();
    let pool = create_pool(&settings.database).await.unwrap();
    run_migrations(&pool).await.unwrap();
    let roots = Roots::new();
    let root_a = roots.0.join("a");
    let root_b = roots.0.join("b");
    let global = roots.0.join("global");
    let a = register(&pool, &root_a).await;
    let b = register(&pool, &root_b).await;
    eprintln!(
        "MCP fixture projects A={a} {} B={b} {}",
        root_a.display(),
        root_b.display()
    );

    let key = Uuid::new_v4().simple().to_string();
    let files = FileService::new(pool.clone());
    let project_locator = ".agents/skills/demo/SKILL.md";
    let global_locator = "demo/SKILL.md";
    let global_file = global.join(global_locator);
    std::fs::create_dir_all(global.join("demo/references")).unwrap();
    std::fs::write(&global_file, "global live source").unwrap();
    let global_ref = global.join("demo/references/rules.md");
    std::fs::write(&global_ref, "global rules").unwrap();
    files
        .write_file(a, project_locator, b"project A live source", None)
        .await
        .unwrap();
    files
        .write_file(b, project_locator, b"project B live source", None)
        .await
        .unwrap();
    let g = fixture(
        &pool,
        SkillScope::Global,
        format!("global-{key}"),
        global_locator,
        "global live source",
        Some("global rules"),
    )
    .await;
    let pa = fixture(
        &pool,
        SkillScope::Project(a),
        format!("a-{key}"),
        project_locator,
        "project A live source",
        None,
    )
    .await;
    let pb = fixture(
        &pool,
        SkillScope::Project(b),
        format!("b-{key}"),
        project_locator,
        "project B live source",
        None,
    )
    .await;

    let discover = call(
        1,
        "skills_discover",
        json!({"query":key,"language":"rust","task":"coding","limit":8}),
    );
    let from_root = exchange(
        &roots.0,
        &global,
        &["--project-root", root_a.to_str().unwrap()],
        std::slice::from_ref(&discover),
    )
    .await;
    let a_id = a.to_string();
    let b_id = b.to_string();
    let explicit = ["--project-id", a_id.as_str()];
    let explicit_b = ["--project-id", b_id.as_str()];
    let (from_id, from_b) = tokio::join!(
        exchange(
            &roots.0,
            &global,
            &explicit,
            std::slice::from_ref(&discover)
        ),
        exchange(
            &root_a,
            &global,
            &explicit_b,
            std::slice::from_ref(&discover)
        )
    );
    assert_eq!(from_root, from_id);
    assert_eq!(
        from_id,
        exchange(&root_a, &global, &[], std::slice::from_ref(&discover)).await
    );
    let project = &from_id[0]["result"]["structuredContent"];
    assert_eq!(project["project_context"]["project_id"], a);
    assert_eq!(
        from_b[0]["result"]["structuredContent"]["project_context"]["project_id"],
        b
    );
    assert!(
        from_b[0]["result"]["structuredContent"]["results"]
            .as_array()
            .unwrap()
            .iter()
            .any(|hit| hit["skill_id"] == pb)
    );
    let hits = project["results"].as_array().unwrap();
    assert_eq!(hits.len(), 2);
    assert!(
        hits.iter()
            .all(|hit| hit.get("source_path").is_none() && hit.get("content").is_none())
    );
    let gh = hits.iter().find(|hit| hit["skill_id"] == g).unwrap();
    let ah = hits.iter().find(|hit| hit["skill_id"] == pa).unwrap();
    let global_only = exchange(&roots.0, &global, &[], std::slice::from_ref(&discover)).await;
    let global_only = &global_only[0]["result"]["structuredContent"];
    assert_eq!(
        global_only["project_context"],
        json!({"project_id":null,"scope":"global_only"})
    );
    assert_eq!(global_only["results"], json!([gh]));

    let mut cases = vec![
        discover.clone(),
        call(2, "skills_load", load_args(gh)),
        call(3, "skills_load", load_args(ah)),
        call(
            4,
            "skills_discover_and_load",
            json!({"query":format!("a-{key}")}),
        ),
    ];
    for (key, val) in [
        ("skill_id", json!(pb)),
        ("scope", json!("global")),
        ("project_id", json!(b)),
        ("expected_checksum", json!("0".repeat(64))),
        ("expected_revision", json!("old-revision")),
        ("reference_limit", json!(65)),
        ("path", json!("/private/SKILL.md")),
    ] {
        let mut args = load_args(ah);
        args[key] = val;
        cases.push(call(cases.len() as u64 + 1, "skills_load", args));
    }
    let replies = exchange(&roots.0, &global, &explicit, &cases).await;
    let gdoc = &replies[1]["result"]["structuredContent"];
    assert_eq!(gdoc["project_id"], Value::Null);
    assert_eq!(gdoc["content"], "global live source");
    assert_eq!(gdoc["content_checksum"], gh["content_checksum"]);
    assert_eq!(gdoc["source_revision"], gh["source_revision"]);
    assert_eq!(gdoc["references"][0]["content"], "global rules");
    assert_eq!(replies[2]["result"]["structuredContent"]["project_id"], a);
    assert_eq!(
        replies[2]["result"]["structuredContent"]["content"],
        "project A live source"
    );
    assert_eq!(
        replies[3]["result"]["structuredContent"]["content"],
        "project A live source"
    );
    for (reply, expected) in replies[4..].iter().zip([
        "selected_skill_not_in_result_set",
        "skill_scope_mismatch",
        "project_context_mismatch",
        "skill_checksum_mismatch",
        "skill_revision_mismatch",
        "invalid_request",
        "invalid_request",
    ]) {
        assert_eq!(reply["error"]["message"], expected);
    }

    rejects_inactive_after_discovery(
        &pool,
        &roots.0,
        &global,
        a,
        pa,
        &discover,
        &call(2, "skills_load", load_args(ah)),
    )
    .await;

    let load_global = [discover.clone(), call(2, "skills_load", load_args(gh))];
    for (path, replacement) in [
        (&global_ref, vec![b'x'; MAX_REFERENCE_BYTES + 1]),
        (&global_file, vec![b'x'; MAX_CONTENT_BYTES + 1]),
    ] {
        let original = std::fs::read(path).unwrap();
        std::fs::write(path, replacement).unwrap();
        let responses = exchange(&roots.0, &global, &explicit, &load_global).await;
        assert!(responses[1].get("result").is_some());
        std::fs::write(path, original).unwrap();
    }
    std::fs::write(&global_file, "global source drift").unwrap();
    assert!(
        exchange(&roots.0, &global, &explicit, &load_global).await[1]
            .get("result")
            .is_some()
    );
    std::fs::remove_file(&global_file).unwrap();
    assert!(
        exchange(&roots.0, &global, &explicit, &load_global).await[1]
            .get("result")
            .is_some()
    );
    #[cfg(unix)]
    {
        let outside = roots.0.join("outside.md");
        std::fs::write(&outside, "global live source").unwrap();
        std::os::unix::fs::symlink(outside, &global_file).unwrap();
        assert!(
            exchange(&roots.0, &global, &explicit, &load_global).await[1]
                .get("result")
                .is_some()
        );
    }

    startup_error(&roots.0, &global, &["--project-id", "0"], "was not found").await;
    startup_error(
        &roots.0,
        &global,
        &["--project-root", roots.0.to_str().unwrap()],
        "not registered",
    )
    .await;
    let duplicate = register(&pool, &roots.0.join("duplicate")).await;
    sqlx::query("UPDATE projects SET root_path=? WHERE id=?")
        .bind(root_a.to_str().unwrap())
        .bind(duplicate)
        .execute(&pool)
        .await
        .unwrap();
    startup_error(
        &root_a,
        &global,
        &[],
        "Multiple projects share this root; pass --project-id",
    )
    .await;
    let duplicate_id = duplicate.to_string();
    startup_error(
        &root_a,
        &global,
        &["--project-id", &duplicate_id],
        "metadata ID or root does not match",
    )
    .await;

    sqlx::query("DELETE FROM skills WHERE id=? AND project_id IS NULL")
        .bind(g)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM projects WHERE id IN (?,?,?)")
        .bind(a)
        .bind(b)
        .bind(duplicate)
        .execute(&pool)
        .await
        .unwrap();
}
