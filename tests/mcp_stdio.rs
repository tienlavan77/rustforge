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
        let root = std::env::temp_dir().join(format!("mcp-r2-{}", Uuid::new_v4().simple()));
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
        "{}",
        String::from_utf8_lossy(&output.stderr)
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
    for (path, replacement, expected) in [
        (
            &global_ref,
            vec![b'x'; MAX_REFERENCE_BYTES + 1],
            "skill_reference_limit_exceeded",
        ),
        (
            &global_file,
            vec![b'x'; MAX_CONTENT_BYTES + 1],
            "skill_content_limit_exceeded",
        ),
    ] {
        let original = std::fs::read(path).unwrap();
        std::fs::write(path, replacement).unwrap();
        let responses = exchange(&roots.0, &global, &explicit, &load_global).await;
        assert_eq!(responses[1]["error"]["message"], expected);
        std::fs::write(path, original).unwrap();
    }
    std::fs::write(&global_file, "global source drift").unwrap();
    assert_eq!(
        exchange(&roots.0, &global, &explicit, &load_global).await[1]["error"]["message"],
        "skill_checksum_mismatch"
    );
    std::fs::remove_file(&global_file).unwrap();
    assert_eq!(
        exchange(&roots.0, &global, &explicit, &load_global).await[1]["error"]["message"],
        "skill_source_not_found"
    );
    #[cfg(unix)]
    {
        let outside = roots.0.join("outside.md");
        std::fs::write(&outside, "global live source").unwrap();
        std::os::unix::fs::symlink(outside, &global_file).unwrap();
        assert_eq!(
            exchange(&roots.0, &global, &explicit, &load_global).await[1]["error"]["message"],
            "skill_source_unavailable"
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
