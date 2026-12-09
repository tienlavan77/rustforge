//! Dedicated A/B project exposure evidence through real ForgeRust stdio children.
//! Bằng chứng exposure A/B dedicated qua subprocess ForgeRust stdio thật.

#[path = "support/mcp_http.rs"]
mod support;

use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
    time::Duration,
};
use support::{Fixture, test_tmp_root};

/// Prove explicit skill exposure remains isolated after removing fixture wildcard defaults.
/// Chứng minh exposure skill tường minh vẫn cách ly sau khi bỏ wildcard mặc định trong fixture.
#[tokio::test]
async fn stdio_project_exposure_isolated_between_a_and_b() {
    let mut fixture = Fixture::isolated().await;
    fixture
        .state
        .mcp_http
        .initialize_persistent(&fixture.state.db)
        .await
        .unwrap();
    let root_a = test_tmp_root("mcp-exposure-a");
    let root_b = test_tmp_root("mcp-exposure-b");
    let a = fixture.project(&root_a).await;
    let b = fixture.project(&root_b).await;
    for (id, root, name) in [(a, &root_a, "exposure-a"), (b, &root_b, "exposure-b")] {
        let metadata = serde_json::json!({"id":id,"name":name,"slug":name,"root_path":root.to_string_lossy(),"git_repository_url":null,"description":null,"language":"rust"});
        fixture
            .state
            .files
            .write_file(
                id,
                ".forgerust/project.json",
                serde_json::to_string(&metadata).unwrap().as_bytes(),
                None,
            )
            .await
            .unwrap();
    }
    sqlx::query(
        "DELETE FROM mcp_tool_policies WHERE project_id IS NULL AND capability='SkillSearch'",
    )
    .execute(&fixture.state.db)
    .await
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_forgerust"))
        .args([
            "mcp",
            "project",
            "tools",
            "add",
            "--project-id",
            &a.to_string(),
            "--name",
            "skills_discover",
            "--version",
            "1",
            "--yes",
        ])
        .env("FORGERUST_DATABASE_URL", &fixture.settings.database.url)
        .env("AUTH_JWT_SECRET", &fixture.settings.auth.jwt_secret)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let a_list = spawn_exchange(
        &fixture.settings.database.url,
        a,
        &[
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
        ],
    );
    let b_list = spawn_exchange(
        &fixture.settings.database.url,
        b,
        &[
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
        ],
    );
    assert!(
        a_list[1]["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["name"] == "skills_discover")
    );
    assert!(
        !b_list[1]["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["name"] == "skills_discover")
    );
    let a_call = spawn_exchange(
        &fixture.settings.database.url,
        a,
        &[
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"skills_discover","arguments":{"query":"forgerust","limit":1}}}),
        ],
    );
    let b_call = spawn_exchange(
        &fixture.settings.database.url,
        b,
        &[
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"skills_discover","arguments":{"query":"forgerust","limit":1}}}),
        ],
    );
    assert!(a_call[1]["result"].is_object());
    assert_eq!(b_call[1]["error"]["message"], "tool_not_allowed");
    for project in [a, b] {
        fixture
            .state
            .files
            .remove_project_root(project)
            .await
            .unwrap();
    }
    fixture.cleanup().await;
}

/// Exchange bounded JSON-RPC frames with one real stdio child and require clean EOF.
/// Trao đổi frame JSON-RPC giới hạn với child stdio thật và yêu cầu EOF sạch.
fn spawn_exchange(database_url: &str, project_id: u64, requests: &[Value]) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_forgerust"))
        .args(["mcp-server", "--project-id", &project_id.to_string()])
        .env("FORGERUST_DATABASE_URL", database_url)
        .env(
            "AUTH_JWT_SECRET",
            "mcp-test-secret-mcp-test-secret-mcp-test",
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for request in requests {
        writeln!(input, "{}", request).unwrap();
    }
    drop(input);
    let stdout = BufReader::new(child.stdout.take().unwrap());
    let lines = stdout
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str(&line).ok())
        .collect::<Vec<_>>();
    let status = child.wait_timeout(Duration::from_secs(5)).unwrap();
    if !status.success() {
        let mut error = String::new();
        if let Some(mut stderr) = child.stderr.take() {
            use std::io::Read;
            let _ = stderr.read_to_string(&mut error);
        }
        panic!("MCP child failed: {status}; stderr={error}");
    }
    lines
}

trait ChildWaitTimeout {
    fn wait_timeout(&mut self, timeout: Duration) -> std::io::Result<std::process::ExitStatus>;
}
impl ChildWaitTimeout for std::process::Child {
    /// Wait for a child with a bounded polling deadline.
    /// Chờ child với deadline polling có giới hạn.
    fn wait_timeout(&mut self, timeout: Duration) -> std::io::Result<std::process::ExitStatus> {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            if let Some(status) = self.try_wait()? {
                return Ok(status);
            }
            if std::time::Instant::now() >= deadline {
                let _ = self.kill();
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "child timeout",
                ));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
