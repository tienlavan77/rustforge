//! Independent Claude version admission checks; no model calls or Codex compatibility assumptions.
//! Kiểm tra admission version Claude độc lập; không gọi model hoặc suy tương thích từ Codex.

use std::{path::Path, process::Stdio, time::Duration};
use tokio::{process::Command, time::timeout};

/// Reject a non-Claude executable despite forged version markers, before adapter spawn.
/// Chặn executable không phải Claude dù marker version giả, trước khi spawn adapter.
#[tokio::test]
async fn claude_rejects_forged_version_marker() {
    let output = timeout(
        Duration::from_secs(15),
        Command::new(env!("CARGO_BIN_EXE_forgerust"))
            .args([
                "agent",
                "run",
                "--backend",
                "claude",
                "--prompt",
                "public fixture",
            ])
            .env("FORGERUST_CLAUDE_CODE", "/usr/bin/true")
            .env("FORGERUST_CLAUDE_CODE_VERSION", "999.0.0")
            .env("FORGERUST_CLAUDE_ACP", "/not-an-adapter")
            .stdin(Stdio::null())
            .kill_on_drop(true)
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("unsupported_version"));
}

/// Probe the operator-selected actual Claude binary without opening ACP, MCP or a provider prompt.
/// Probe binary Claude thật operator chọn, không mở ACP, MCP hoặc prompt provider.
#[tokio::test]
#[ignore = "requires operator-selected FORGERUST_CLAUDE_CODE; version-only probe, no model request"]
async fn claude_actual_version_admission() {
    let executable =
        std::env::var_os("FORGERUST_CLAUDE_CODE").expect("operator-selected Claude binary");
    let result =
        forgerust::cli::commands::agent_contract::validate_claude_code(Path::new(&executable))
            .await;
    match result {
        Err(error) if error.to_string().starts_with("unsupported_version:") => {
            eprintln!(
                "claude actual version: unsupported_version; adapter_spawned=false; model_request=false"
            );
        }
        Ok(()) => eprintln!(
            "claude version supported; discovery/runner still require independent acceptance"
        ),
        Err(_) => panic!("Claude version probe failed (redacted)"),
    }
}
