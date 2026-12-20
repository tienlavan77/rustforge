//! Explicitly opted-in real Codex ACP smoke against an operator-approved gateway and disposable project.
//! Smoke Codex ACP thật opt-in rõ ràng qua gateway operator duyệt và project disposable.

#[path = "support/mcp_http.rs"]
mod support;

use forgerust::{
    cli::commands::{agent::supervised_isolated, agent_runner::AgentRunner},
    modules::mcp::agent_session::BoundMcpSession,
};
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::io::AsyncWrite;

struct Deltas {
    bytes: Vec<u8>,
    writes: usize,
    notify: std::sync::Arc<tokio::sync::Notify>,
}

impl AsyncWrite for Deltas {
    /// Observe live deltas without printing model text or writing a transcript.
    /// Quan sát delta live không in text model hoặc ghi transcript.
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        self.writes += 1;
        self.bytes.extend_from_slice(buf);
        self.notify.notify_one();
        std::task::Poll::Ready(Ok(buf.len()))
    }
    /// Flush in-memory evidence only.
    /// Flush riêng evidence trong memory.
    fn poll_flush(
        self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::task::Poll::Ready(Ok(()))
    }
    /// Close in-memory evidence only.
    /// Đóng riêng evidence trong memory.
    fn poll_shutdown(
        self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::task::Poll::Ready(Ok(()))
    }
}

/// Run completion/tool-read and cancellation using real upstream Codex, never a fake ACP fixture.
/// Chạy completion/tool-read và cancel với Codex upstream thật, không dùng ACP fixture giả.
#[tokio::test]
#[ignore = "explicit live gateway consent and FORGERUST_AGENT_RUNTIME/FORGERUST_AGENT_NODE/FORGERUST_AGENT_PROFILE required"]
async fn codex_upstream_live_completion_mcp_and_cancel() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter("forgerust::agent=info")
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .try_init();
    let runtime =
        PathBuf::from(std::env::var_os("FORGERUST_AGENT_RUNTIME").expect("approved runtime"));
    let node = PathBuf::from(std::env::var_os("FORGERUST_AGENT_NODE").expect("approved node"));
    let profile =
        PathBuf::from(std::env::var_os("FORGERUST_AGENT_PROFILE").expect("approved profile"));
    let mut fixture = support::Fixture::isolated().await;
    let root = support::test_tmp_root("acp-r10-live");
    let project = fixture.project(&root).await;
    fixture
        .state
        .files
        .write_file(
            project,
            ".forgerust/project.json",
            json!({"id":project,"root_path":root})
                .to_string()
                .as_bytes(),
            None,
        )
        .await
        .unwrap();
    let marker = format!("fixture-{}", uuid::Uuid::new_v4().simple());
    fixture
        .state
        .files
        .write_file(
            project,
            "sample.md",
            format!("first\n{marker}\nlast\n").as_bytes(),
            None,
        )
        .await
        .unwrap();
    let bridge = Path::new(env!("CARGO_BIN_EXE_forgerust"));
    let bound =
        BoundMcpSession::create(fixture.state.db.clone(), project, Duration::from_secs(300))
            .await
            .unwrap();
    let declaration = bound.codex_declaration(bridge).unwrap();
    let port = declaration["env"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "FORGERUST_ACP_MCP_ADDRESS")
        .unwrap()["value"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let runner = AgentRunner::prepare_codex_from_profile(
        &runtime,
        &node,
        &profile,
        Some(port),
        Duration::from_secs(300),
    )
    .await
    .unwrap();
    let mut deltas = Deltas {
        bytes: vec![],
        writes: 0,
        notify: Default::default(),
    };
    let result=supervised_isolated(runner,
        "Call the forgerust file_read tool for sample.md with start_line=2, end_line=2, max_bytes=128. Read by path, not symbol. Return the exact second-line value, then count from 1 to 30. Do not use shell or other tools.",
        Duration::from_secs(120),&mut deltas,std::future::pending(),Some(bound),bridge).await;
    if let Err(ref error) = result {
        eprintln!("live supervisor classification: {error}");
    }
    let completion_ok = result.is_ok();
    let read_ok = String::from_utf8_lossy(&deltas.bytes).contains(&marker);
    let streaming_ok = deltas.writes >= 2;
    eprintln!(
        "codex completion={completion_ok}; tool_read={read_ok}; deltas={}; cleanup=awaited",
        deltas.writes
    );
    let runner = AgentRunner::prepare_codex_from_profile(
        &runtime,
        &node,
        &profile,
        None,
        Duration::from_secs(180),
    )
    .await
    .unwrap();
    let notify = std::sync::Arc::new(tokio::sync::Notify::new());
    let mut cancelled = Deltas {
        bytes: vec![],
        writes: 0,
        notify: notify.clone(),
    };
    let cancel = async {
        notify.notified().await;
    };
    let result = supervised_isolated(
        runner,
        "Write a long numbered list of 200 simple programming tips. Start immediately.",
        Duration::from_secs(90),
        &mut cancelled,
        cancel,
        None,
        bridge,
    )
    .await;
    let cancelled_ok = result
        .as_ref()
        .is_err_and(|e| e.to_string().contains("cancelled"));
    eprintln!(
        "codex cancel_requested_after_delta={}; cancelled={cancelled_ok}; cleanup=awaited",
        cancelled.writes > 0
    );
    fixture
        .state
        .files
        .remove_project_root(project)
        .await
        .unwrap();
    fixture.cleanup().await;
    assert!(completion_ok, "live completion failed (redacted)");
    assert!(read_ok, "live tool read not evidenced");
    assert!(streaming_ok, "two live deltas required");
    assert!(cancelled_ok, "live cancellation not evidenced");
}

/// Exercise terminal-generated SIGINT in the real CLI after a live Codex text delta.
/// Kiểm tra SIGINT do terminal phát trong CLI thật sau text delta Codex live.
#[tokio::test]
#[ignore = "explicit live consent and pinned FORGERUST_AGENT_* runtime/profile required"]
async fn codex_cli_real_pty_ctrl_c() {
    let runtime = PathBuf::from(std::env::var_os("FORGERUST_AGENT_RUNTIME").expect("runtime"));
    let output = tokio::time::timeout(
        Duration::from_secs(155),
        tokio::process::Command::new("/usr/bin/python3")
            .args([
                "-I",
                "-u",
                "-c",
                include_str!("support/agent_pty.py"),
                env!("CARGO_BIN_EXE_forgerust"),
            ])
            .env(
                "FORGERUST_CODEX_ACP",
                runtime.join("@agentclientprotocol/codex-acp/dist/index.js"),
            )
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true)
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(output.status.success(), "PTY live test failed (redacted)");
    let evidence: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(evidence["ctrl_c_sent_via_pty"], true);
    assert_eq!(evidence["cancelled_result"], true);
    assert_eq!(evidence["owned_processes_still_executing"], 0);
    eprintln!("PTY evidence: {evidence}");
}
