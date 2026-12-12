//! Production FileService and MCP acceptance for bounded unindexed file excerpts.
//! Nghiệm thu FileService và MCP production cho excerpt file chưa index có giới hạn.

#[path = "support/mcp_http.rs"]
mod support;
use forgerust::modules::tools::{
    edit_overlay::EditWorkspace,
    file_read::{FileReadRequest, read},
};
use serde_json::{Value, json};
use std::process::Stdio;
use support::{Fixture, test_tmp_root};
use tokio::{io::AsyncWriteExt, process::Command};

/// Construct only allowed user excerpt arguments.
/// Tạo riêng argument excerpt mà user được phép truyền.
fn request(path: &str) -> FileReadRequest {
    serde_json::from_value(json!({"path":path})).unwrap()
}

/// Verify immutable overlay precedence, path guards, isolation and no index side effects.
/// Kiểm tra ưu tiên overlay bất biến, guard path, cách ly và không tạo index.
#[tokio::test]
async fn file_read_disk_overlay_and_guards() {
    let mut f = Fixture::isolated().await;
    let id = f.project(&test_tmp_root("file-read")).await;
    let other = f.project(&test_tmp_root("file-read-other")).await;
    let files = &f.state.files;
    files
        .write_file(id, "a.md", "one\r\n界😀\nlast".as_bytes(), None)
        .await
        .unwrap();
    let w = EditWorkspace::new();
    let mut req = request("a.md");
    req.start_line = Some(2);
    req.end_line = Some(2);
    let r = read(files, &w, id, None, req).await.unwrap();
    assert_eq!(r.content, "界😀\n");
    assert_eq!(r.source, "disk");
    assert_eq!(
        r.sha256,
        files.read_file(id, "a.md").await.unwrap().checksum
    );
    let large = (1..=50000)
        .map(|n| format!("line {n}\r\n"))
        .collect::<String>();
    files
        .write_file(id, "large.md", large.as_bytes(), None)
        .await
        .unwrap();
    let mut far = request("large.md");
    far.start_line = Some(49999);
    far.end_line = Some(49999);
    far.max_bytes = Some(7);
    let page = read(files, &w, id, None, far).await.unwrap();
    assert_eq!(page.content, "line 49");
    assert_eq!(page.total_lines, 50000);
    assert_eq!(page.next_line, Some(49999));
    let prefix_bytes = large.find("line 49999\r\n").unwrap();
    assert_eq!(page.next_byte_offset, Some(prefix_bytes + 7));
    assert_eq!(
        page.sha256,
        files.read_file(id, "large.md").await.unwrap().checksum
    );
    assert_eq!(
        read(files, &w, id, None, request("missing.md"))
            .await
            .unwrap_err()
            .0,
        "file_not_found"
    );
    files
        .write_file(id, "oversize.md", &vec![b'x'; 2 * 1024 * 1024 + 1], None)
        .await
        .unwrap();
    let mut oversized = request("oversize.md");
    oversized.max_bytes = Some(65536);
    assert_eq!(
        read(files, &w, id, None, oversized).await.unwrap_err().0,
        "file_too_large"
    );
    let binding = w.begin(id);
    w.write_file(files, id, &binding, "a.md", b"modified\n".to_vec(), None)
        .await
        .unwrap();
    w.write_file(files, id, &binding, "new.md", b"created\n".to_vec(), None)
        .await
        .unwrap();
    for (path, expected) in [("a.md", "modified\n"), ("new.md", "created\n")] {
        let r = read(files, &w, id, Some(&binding), request(path))
            .await
            .unwrap();
        assert_eq!(r.source, "staged");
        assert_eq!(r.content, expected);
        assert_eq!(
            r.sha256,
            forgerust::modules::files::checksum::calculate(expected.as_bytes())
        );
    }
    let mut overlay_range = request("new.md");
    overlay_range.start_line = Some(1);
    overlay_range.end_line = Some(1);
    overlay_range.max_bytes = Some(3);
    let overlay_page = read(files, &w, id, Some(&binding), overlay_range)
        .await
        .unwrap();
    assert_eq!(overlay_page.content, "cre");
    assert_eq!(overlay_page.source, "staged");
    assert_eq!(overlay_page.next_byte_offset, Some(3));
    assert_eq!(overlay_page.next_line, Some(1));
    w.delete_file(files, id, &binding, "a.md").await.unwrap();
    assert_eq!(
        read(files, &w, id, Some(&binding), request("a.md"))
            .await
            .unwrap_err()
            .0,
        "file_not_found"
    );
    assert!(
        read(files, &w, id + 1, Some(&binding), request("a.md"))
            .await
            .is_err()
    );
    for path in [
        "/etc/passwd",
        "../x",
        "./a.md",
        "a//b",
        "a\0b",
        ".env",
        ".git/config",
        ".forgerust/edit-transactions/lock",
    ] {
        assert!(
            read(files, &w, id, None, request(path)).await.is_err(),
            "{path:?}"
        );
    }
    for (start, end, max) in [(0, 1, 1), (4, 2, 1), (1, 501, 1), (1, 2, 0), (1, 2, 65537)] {
        let mut req = request("a.md");
        req.start_line = Some(start);
        req.end_line = Some(end);
        req.max_bytes = Some(max);
        assert!(read(files, &w, id, None, req).await.is_err());
    }
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM code_index_files WHERE project_id=?")
        .bind(id)
        .fetch_one(&f.state.db)
        .await
        .unwrap();
    assert_eq!(count, 0);
    files.remove_project_root(id).await.unwrap();
    assert_eq!(
        read(files, &w, id, None, request("a.md"))
            .await
            .unwrap_err()
            .0,
        "project_root_missing"
    );
    files.remove_project_root(other).await.unwrap();
    f.cleanup().await;
}

/// Send a real stdio exchange with exact fixture database and always await child exit.
/// Gửi exchange stdio thật với database fixture chính xác và luôn chờ child thoát.
async fn exchange(f: &Fixture, id: Option<u64>, requests: &[Value]) -> Vec<Value> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_forgerust"));
    command
        .arg("mcp-server")
        .env("FORGERUST_DATABASE_URL", &f.settings.database.url);
    if let Some(id) = id {
        command.args(["--project-id", &id.to_string()]);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let input = requests
        .iter()
        .map(|r| format!("{r}\n"))
        .collect::<String>();
    let (result, ()) = tokio::join!(child.wait_with_output(), async move {
        stdin.write_all(input.as_bytes()).await.unwrap();
        drop(stdin)
    });
    let result = result.unwrap();
    assert!(
        result.status.success(),
        "stdio failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    result
        .stdout
        .split(|b| *b == b'\n')
        .filter(|b| !b.is_empty())
        .map(|b| serde_json::from_slice(b).unwrap())
        .collect()
}

/// Prove bound read/edit/read, global/HTTP denial, replay idempotency and caller-field rejection.
/// Chứng minh read/edit/read đúng binding, chặn global/HTTP, replay idempotent và scope caller.
#[tokio::test]
async fn file_read_stdio_policy_and_bootstrap() {
    let mut f = Fixture::isolated().await;
    let root = test_tmp_root("file-read-stdio");
    let id = f.project(&root).await;
    let name: String = sqlx::query_scalar("SELECT name FROM projects WHERE id=?")
        .bind(id)
        .fetch_one(&f.state.db)
        .await
        .unwrap();
    f.state
        .files
        .write_file(
            id,
            ".forgerust/project.json",
            &serde_json::to_vec(&json!({"id":id,"name":name,"slug":name,"root_path":root}))
                .unwrap(),
            None,
        )
        .await
        .unwrap();
    f.state
        .files
        .write_file(id, "read.md", b"one\ntwo\nthree\n", None)
        .await
        .unwrap();
    f.state
        .mcp_http
        .initialize_persistent(&f.state.db)
        .await
        .unwrap();
    f.state
        .mcp_http
        .initialize_persistent(&f.state.db)
        .await
        .unwrap();
    let policies:i64=sqlx::query_scalar("SELECT COUNT(*) FROM mcp_tool_policies p JOIN mcp_tools t ON t.id=p.tool_id WHERE t.name='file_read'").fetch_one(&f.state.db).await.unwrap();
    assert_eq!(policies, 1);
    let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}});
    let call = |id, name, args| json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":args}});
    let responses = exchange(
        &f,
        Some(id),
        &[
            init.clone(),
            call(
                2,
                "file_read",
                json!({"path":"read.md","start_line":2,"end_line":2,"max_bytes":64,"include_line_numbers":true}),
            ),
            call(3, "edit_begin", json!({})),
            call(
                4,
                "write_file",
                json!({"path":"read.md","content":"staged\n"}),
            ),
            call(5, "file_read", json!({"path":"read.md"})),
            call(6, "file_read", json!({"path":"read.md","project_id":id})),
            call(7, "edit_discard", json!({})),
            call(8, "file_read", json!({"path":"read.md"})),
        ],
    )
    .await;
    let by_id = |id| responses.iter().find(|r| r["id"] == id).unwrap();
    assert_eq!(by_id(2)["result"]["structuredContent"]["source"], "disk");
    assert_eq!(by_id(2)["result"]["structuredContent"]["content"], "two\n");
    assert_eq!(
        by_id(2)["result"]["structuredContent"]["numbered_content"],
        "2: two\n"
    );
    assert_eq!(by_id(2)["result"]["structuredContent"]["total_lines"], 3);
    assert_eq!(
        by_id(5)["result"]["structuredContent"]["content"],
        "staged\n"
    );
    assert!(by_id(6)["error"].is_object());
    assert_eq!(
        by_id(8)["result"]["structuredContent"]["content"],
        "one\ntwo\nthree\n"
    );
    let global = exchange(
        &f,
        None,
        &[init, call(2, "file_read", json!({"path":"read.md"}))],
    )
    .await;
    assert!(
        global
            .iter()
            .any(|r| r["id"] == 2 && r["error"].is_object())
    );
    let actor = f.user(true).await;
    let token = f.token(actor, false);
    let http = support::Http::serve(f.state.clone()).await;
    let session = http.open(&token, Some(id)).await;
    http.init(&token, &session).await;
    let (_, list) = http.rpc(&token, &session, "tools/list", json!({})).await;
    assert!(
        !list["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["name"] == "file_read")
    );
    let (_, result) = http
        .tool(&token, &session, "file_read", json!({"path":"read.md"}))
        .await;
    assert!(result["error"].is_object());
    drop(http);
    f.state.files.remove_project_root(id).await.unwrap();
    f.cleanup().await;
}
