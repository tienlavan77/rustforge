//! Disposable project/MariaDB evidence for Node/npm execution through MCP HTTP.
//! Bằng chứng Node/npm qua MCP HTTP với project/MariaDB dùng một lần.

#[path = "support/mcp_http.rs"]
mod support;
use axum::http::StatusCode;
use futures_util::FutureExt;
use serde_json::json;
use support::{Fixture, Http};

/// Exercise catalog/persistence and real Node/npm pass/fail, cwd and usage errors.
/// Kiểm tra catalog/persistence và Node/npm thật: pass/fail, cwd và lỗi usage.
#[tokio::test]
async fn node_npm_mcp_execution_and_scope() {
    let mut fixture = Fixture::isolated().await;
    fixture
        .state
        .mcp_http
        .initialize_persistent(&fixture.state.db)
        .await
        .unwrap();
    let root = support::test_tmp_root("node-execution");
    let project = fixture.project(&root).await;
    let result = std::panic::AssertUnwindSafe(async {
    sqlx::query("UPDATE projects SET is_active=1 WHERE id=?")
        .bind(project)
        .execute(&fixture.state.db)
        .await
        .unwrap();
    let files = fixture.state.files.clone();
    files
        .write_file(
            project,
            "ui/package.json",
            br#"{"scripts":{"test":"node --test test.cjs","test:unit":"node --test","pretest":"node -e \"console.log('PRETEST_MARKER')\"","posttest":"node -e \"console.log('POSTTEST_MARKER')\""}}"#,
            None,
        )
        .await
        .unwrap();
    files
        .write_file(
            project,
            "ui/test.cjs",
            b"const {test}=require('node:test'); test('fixture',()=>{});\n",
            None,
        )
        .await
        .unwrap();
    let admin = fixture.user(true).await;
    let token = fixture.token(admin, false);
    let http = Http::serve(fixture.state.clone()).await;
    let session = http.open(&token, Some(project)).await;
    http.init(&token, &session).await;
    let listed = http.rpc(&token, &session, "tools/list", json!({})).await;
    for name in ["node", "npm"] {
        assert!(
            listed.1["result"]["tools"]
                .as_array()
                .unwrap()
                .iter()
                .any(|t| t["name"] == name)
        );
    }
    for (name, arguments) in [
        (
            "node",
            json!({"action":"test","cwd":"ui","files":["test.cjs"]}),
        ),
        ("npm", json!({"action":"test","cwd":"ui"})),
        (
            "npm",
            json!({"action":"run","script":"test:unit","cwd":"ui","args":["test.cjs"]}),
        ),
    ] {
        let result = http
            .rpc(
                &token,
                &session,
                "tools/call",
                json!({"name":name,"arguments":arguments}),
            )
            .await;
        assert_eq!(result.0, StatusCode::OK);
        let body = &result.1["result"]["structuredContent"];
        assert_eq!(body["status"], "passed", "{result:?}");
        assert_eq!(body["exit_code"], 0);
        assert_eq!(body["cwd"], "ui");
        assert_eq!(body["project_id"], project);
        if name == "npm" && body["action"] == "test" {
            assert!(body["stdout"].as_str().unwrap().contains("PRETEST_MARKER"));
            assert!(body["stdout"].as_str().unwrap().contains("POSTTEST_MARKER"));
        }
    }
    let checksum = files.read_file(project, "ui/test.cjs").await.unwrap().checksum;
    files.write_file(project, "ui/test.cjs", b"const {test}=require('node:test'); test('fixture',()=>{throw new Error('fixture failure')});\n", Some(&checksum)).await.unwrap();
    let failed = http
        .rpc(
            &token,
            &session,
            "tools/call",
            json!({"name":"node","arguments":{"action":"test","cwd":"ui","files":["test.cjs"]}}),
        )
        .await;
    assert_eq!(
        failed.1["result"]["structuredContent"]["status"], "failed",
        "{failed:?}"
    );
    assert_eq!(failed.1["result"]["structuredContent"]["isError"], true);
    for (name, arguments) in [
        ("node", json!({"action":"test","cwd":"../"})),
        ("node", json!({"action":"test","files":["../test.cjs"]})),
        (
            "npm",
            json!({"action":"run","script":"test:missing","cwd":"ui"}),
        ),
        ("npm", json!({"action":"test","cwd":"."})),
    ] {
        let rejected = http
            .rpc(
                &token,
                &session,
                "tools/call",
                json!({"name":name,"arguments":arguments}),
            )
            .await;
        assert_eq!(
            rejected.1["result"]["structuredContent"]["isError"], true,
            "{rejected:?}"
        );
        assert!(rejected.1["result"]["structuredContent"]["usage_ref"].is_string());
    }
    files
        .write_file(project, "broken/package.json", b"{invalid json", None)
        .await
        .unwrap();
    let malformed = http
        .rpc(
            &token,
            &session,
            "tools/call",
            json!({"name":"npm","arguments":{"action":"test","cwd":"broken"}}),
        )
        .await;
    assert_eq!(
        malformed.1["result"]["structuredContent"]["error_code"],
        "package_json_invalid"
    );
    let global = http.open(&token, None).await;
    http.init(&token, &global).await;
    let global_tools = http.rpc(&token, &global, "tools/list", json!({})).await;
    assert!(
        !global_tools.1["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| matches!(tool["name"].as_str(), Some("node" | "npm")))
    );
    let override_scope = http
        .rpc(
            &token,
            &session,
            "tools/call",
            json!({"name":"node","arguments":{"action":"test","project_id":project+1}}),
        )
        .await;
    assert!(
        override_scope.1.get("error").is_some(),
        "{override_scope:?}"
    );
    // Replay bootstrap/load to verify new persisted handlers are accepted, not duplicated.
    // Chạy lại bootstrap/load để xác minh handler lưu bền được chấp nhận, không nhân đôi.
    fixture
        .state
        .mcp_http
        .initialize_persistent(&fixture.state.db)
        .await
        .unwrap();
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM mcp_tools WHERE name IN ('node','npm')")
            .fetch_one(&fixture.state.db)
            .await
            .unwrap();
    assert_eq!(count, 2);
    }).catch_unwind().await;
    fixture
        .state
        .files
        .remove_project_root(project)
        .await
        .unwrap();
    fixture.cleanup().await;
    if let Err(payload) = result {
        std::panic::resume_unwind(payload);
    }
}
