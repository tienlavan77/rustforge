//! CLI acceptance for closed ACP direct profiles; never launch a model or use real credentials.
//! Nghiệm thu CLI cho profile ACP direct đang chặn; không mở model hoặc dùng credential thật.

use std::{process::Stdio, time::Duration};
use tokio::{process::Command, time::timeout};

/// Execute the real CLI with controlled operator configuration and sentinel overrides.
/// Chạy CLI thật với cấu hình operator kiểm soát và sentinel override.
async fn invoke(backend: &str, adapter: Option<&str>) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_forgerust"));
    command
        .args([
            "agent",
            "run",
            "--backend",
            backend,
            "--prompt",
            "public test",
        ])
        .env_remove("FORGERUST_CODEX_ACP")
        .env_remove("FORGERUST_CLAUDE_ACP")
        .env_remove("FORGERUST_CLAUDE_CODE")
        .env_remove("FORGERUST_AGENT_RUNTIME")
        .env_remove("FORGERUST_AGENT_NODE")
        .env_remove("FORGERUST_AGENT_PROFILE")
        .env("OPENAI_BASE_URL", "https://must-not-be-used.invalid")
        .env("OPENAI_API_KEY", "ACP_FAKE_SENTINEL_NO_REAL_CREDENTIAL")
        .stdin(Stdio::null())
        .kill_on_drop(true);
    if let Some(adapter) = adapter {
        command.env(
            if backend == "codex" {
                "FORGERUST_CODEX_ACP"
            } else {
                "FORGERUST_CLAUDE_ACP"
            },
            adapter,
        );
    }
    timeout(Duration::from_secs(30), command.output())
        .await
        .unwrap()
        .unwrap()
}

/// Fail closed for both backends without exposing credentials, project content or raw diagnostics.
/// Chặn cả hai backend mà không lộ credential, nội dung project hoặc diagnostic thô.
#[tokio::test]
async fn direct_profiles_refuse_unverified_isolation_before_spawn() {
    for backend in ["codex", "claude"] {
        let missing = invoke(backend, None).await;
        assert!(!missing.status.success());
        assert!(String::from_utf8_lossy(&missing.stderr).contains("not configured"));
        let relative = invoke(backend, Some("relative-adapter")).await;
        assert!(!relative.status.success());
        assert!(String::from_utf8_lossy(&relative.stderr).contains("absolute path"));
        let blocked = invoke(backend, Some("/usr/bin/false")).await;
        assert!(!blocked.status.success());
        let error = String::from_utf8_lossy(&blocked.stderr);
        assert!(error.contains("profile_unavailable[direct_text_only]"));
        for forbidden in ["ACP_FAKE_SENTINEL", "must-not-be-used", "public test"] {
            assert!(!error.contains(forbidden));
        }
        assert!(blocked.stdout.is_empty());
    }
}
