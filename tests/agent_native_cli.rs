//! Real CLI native routing/preflight acceptance without provider traffic or real keys.
//! Nghiệm thu routing/preflight native qua CLI thật không traffic provider hoặc key thật.

use std::{process::Stdio, time::Duration};
use tokio::{
    io::AsyncReadExt,
    process::Command,
    time::{Instant, timeout, timeout_at},
};

/// Construct a clean native invocation with ACP sentinels that must never execute.
/// Dựng invocation native sạch với sentinel ACP không bao giờ được thực thi.
fn command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_forgerust"));
    command
        .args([
            "agent",
            "run",
            "--backend",
            "native-anthropic",
            "--prompt",
            "PROMPT_SENTINEL",
        ])
        .env_remove("FORGERUST_NATIVE_OBSERVER")
        .env_remove("ANTHROPIC_API_KEY")
        .env_remove("FORGERUST_NATIVE_CONFIG_FILE")
        .env_remove("FORGERUST_NATIVE_PROTOCOL")
        .env_remove("FORGERUST_NATIVE_ALLOWED_MODELS")
        .env_remove("FORGERUST_CLAUDE_BASE_URL")
        .env_remove("FORGERUST_NATIVE_ACTOR_ID")
        .env_remove("FORGERUST_NATIVE_PROJECT_ID")
        .env_remove("FORGERUST_NATIVE_PROFILE")
        .env("FORGERUST_CLAUDE_MODEL", "claude-sonnet-4-5-20250929")
        .env("FORGERUST_CLAUDE_CODE", "/must-not-execute-native-sentinel")
        .env("FORGERUST_CLAUDE_ACP", "/must-not-execute-native-sentinel")
        .env("FORGERUST_CODEX_ACP", "/must-not-execute-native-sentinel")
        .env("RUST_LOG", "off")
        .stdin(Stdio::null())
        .kill_on_drop(true);
    command
}

/// Bound both pipes and the child lifetime; reap the owned child before checking diagnostics.
/// Giới hạn cả hai pipe và lifetime child; reap child sở hữu trước khi kiểm tra diagnostic.
async fn rejected(mut command: Command, diagnostic: &str) {
    const CAP: usize = 8192;
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut child = command.spawn().unwrap();
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let capture = async {
        let mut out = Vec::new();
        let mut err = Vec::new();
        let mut stdout = stdout.take((CAP + 1) as u64);
        let mut stderr = stderr.take((CAP + 1) as u64);
        tokio::try_join!(stdout.read_to_end(&mut out), stderr.read_to_end(&mut err))?;
        if out.len() > CAP || err.len() > CAP {
            return Err(std::io::Error::other("preflight output limit"));
        }
        let status = child.wait().await?;
        Ok::<_, std::io::Error>((status, out, err))
    };
    let captured = timeout_at(deadline, capture).await;
    // Cleanup also runs for framing/I/O/overflow/timeout, before any assertion can panic.
    // Cleanup chạy cả khi lỗi I/O/overflow/timeout, trước mọi assertion có thể panic.
    if !matches!(&captured, Ok(Ok(_))) {
        let _ = child.kill().await;
        let _ = child.wait().await;
    }
    let (status, stdout, stderr) = captured.expect("preflight deadline").unwrap();
    assert!(!status.success());
    assert!(stdout.is_empty());
    let text = String::from_utf8_lossy(&stderr);
    assert!(text.contains(diagnostic), "{text}");
    for forbidden in [
        "PROMPT_SENTINEL",
        "KEY_SENTINEL",
        "must-not-execute",
        "proxy.invalid",
    ] {
        assert!(!text.contains(forbidden), "diagnostic leaked a sentinel");
    }
}

/// Parser accepts the new backend and retains both explicit ACP selections.
/// Parser nhận backend mới và giữ cả hai lựa chọn ACP tường minh.
#[tokio::test]
async fn native_n5_parser_help() {
    let output = Command::new(env!("CARGO_BIN_EXE_forgerust"))
        .args(["agent", "run", "--help"])
        .output()
        .await
        .unwrap();
    assert!(output.status.success());
    let help = String::from_utf8_lossy(&output.stdout);
    for backend in ["native-anthropic", "claude", "codex"] {
        assert!(help.contains(backend));
    }
}

/// All native config failures precede ACP, binding and any provider request.
/// Mọi lỗi config native xảy ra trước ACP, binding và mọi request provider.
#[tokio::test]
async fn native_n5_preflight_no_fallback_or_leaks() {
    rejected(command(), "native_credential_unavailable").await;
    let mut invalid = command();
    invalid.env("ANTHROPIC_API_KEY", "KEY_SENTINEL\nINVALID");
    rejected(invalid, "native_credential_unavailable").await;
    let mut model = command();
    model
        .env("ANTHROPIC_API_KEY", "KEY_SENTINEL")
        .env("FORGERUST_CLAUDE_MODEL", "unapproved-model");
    rejected(model, "native_config_invalid").await;
    let mut endpoint = command();
    endpoint.env("ANTHROPIC_API_KEY", "KEY_SENTINEL").env(
        "FORGERUST_CLAUDE_BASE_URL",
        "https://proxy.invalid/v1/messages",
    );
    rejected(endpoint, "native_config_invalid").await;
    let mut missing = command();
    missing.env("ANTHROPIC_API_KEY", "KEY_SENTINEL");
    rejected(missing, "native_permission_denied").await;
    let mut zero = command();
    zero.args(["--timeout-secs", "0"])
        .env("ANTHROPIC_API_KEY", "KEY_SENTINEL");
    rejected(zero, "native_config_invalid").await;
    let mut unset = command();
    unset
        .env_remove("FORGERUST_CLAUDE_ACP")
        .env_remove("FORGERUST_CODEX_ACP")
        .env_remove("FORGERUST_CLAUDE_CODE");
    rejected(unset, "native_credential_unavailable").await;
}

/// Load the explicit host env using the real CLI and stop at missing binding before HTTP.
/// Nạp env host tường minh bằng CLI thật và dừng ở binding thiếu trước HTTP.
#[tokio::test]
async fn native_n6_cli_config_file() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/native-agent-config.env");
    let mut from_file = command();
    from_file
        .env_remove("FORGERUST_CLAUDE_MODEL")
        .env("FORGERUST_NATIVE_CONFIG_FILE", path);
    rejected(from_file, "native_permission_denied").await;
    let mut invalid = command();
    invalid.env("FORGERUST_NATIVE_CONFIG_FILE", "relative.env");
    rejected(invalid, "native_config_invalid").await;
}

/// Observer is opt-in and cannot convert failed preflight into successful live evidence.
/// Observer là opt-in và không biến preflight lỗi thành evidence live thành công.
#[tokio::test]
async fn native_n6_observer_preflight_is_not_success() {
    let mut enabled = command();
    enabled.env("FORGERUST_NATIVE_OBSERVER", "1");
    let output = timeout(Duration::from_secs(20), enabled.output())
        .await
        .unwrap()
        .unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let diagnostic = String::from_utf8_lossy(&output.stderr);
    assert!(diagnostic.contains("native_credential_unavailable"));
    assert!(!diagnostic.contains("session_closed"));
    assert!(!diagnostic.contains("KEY_SENTINEL"));
}

/// Reject missing or malformed host prerequisites on the real production binary before TCP/DB.
/// Chặn prerequisite host thiếu hoặc sai trên binary production thật trước TCP/DB.
/// Loopback listeners record connection attempts only; no HTTP server or database is started.
/// Listener loopback chỉ phát hiện kết nối; không khởi động HTTP server hoặc database.
#[tokio::test]
async fn native_n9_production_preflight_no_connections() {
    let provider = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let database = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    provider.set_nonblocking(true).unwrap();
    database.set_nonblocking(true).unwrap();
    let endpoint = format!("https://{}/v1/messages", provider.local_addr().unwrap());
    let db_url = format!(
        "mysql://synthetic:fake@{}/native_n9_never_opened",
        database.local_addr().unwrap()
    );
    // Each row changes exactly one prerequisite of a valid synthetic config/binding.
    // Mỗi dòng thay đúng một prerequisite của config/binding tổng hợp hợp lệ.
    for (name, value, diagnostic) in [
        ("ANTHROPIC_API_KEY", None, "native_credential_unavailable"),
        ("FORGERUST_CLAUDE_MODEL", None, "native_config_invalid"),
        (
            "FORGERUST_NATIVE_PROTOCOL",
            Some("openai-responses"),
            "native_config_invalid",
        ),
        (
            "FORGERUST_NATIVE_ALLOWED_MODELS",
            Some(""),
            "native_config_invalid",
        ),
        (
            "FORGERUST_NATIVE_ACTOR_ID",
            None,
            "native_permission_denied",
        ),
        (
            "FORGERUST_NATIVE_ACTOR_ID",
            Some("0"),
            "native_permission_denied",
        ),
        (
            "FORGERUST_NATIVE_ACTOR_ID",
            Some("-1"),
            "native_permission_denied",
        ),
        (
            "FORGERUST_NATIVE_ACTOR_ID",
            Some("actor"),
            "native_permission_denied",
        ),
        (
            "FORGERUST_NATIVE_PROJECT_ID",
            None,
            "native_permission_denied",
        ),
        (
            "FORGERUST_NATIVE_PROJECT_ID",
            Some("0"),
            "native_permission_denied",
        ),
        (
            "FORGERUST_NATIVE_PROJECT_ID",
            Some("18446744073709551616"),
            "native_permission_denied",
        ),
        (
            "FORGERUST_NATIVE_PROFILE",
            Some("commit"),
            "native_config_invalid",
        ),
        (
            "FORGERUST_NATIVE_CONFIG_FILE",
            Some("relative.env"),
            "native_config_invalid",
        ),
    ] {
        let mut candidate = command();
        candidate
            .env_clear()
            .env("RUST_LOG", "off")
            .env("ANTHROPIC_API_KEY", "KEY_SENTINEL")
            .env("FORGERUST_CLAUDE_MODEL", "synthetic-model")
            .env("FORGERUST_NATIVE_PROTOCOL", "anthropic-messages")
            .env("FORGERUST_NATIVE_ALLOWED_MODELS", "synthetic-model")
            .env("FORGERUST_CLAUDE_BASE_URL", &endpoint)
            .env("FORGERUST_NATIVE_ACTOR_ID", "1")
            .env("FORGERUST_NATIVE_PROJECT_ID", "1")
            .env("FORGERUST_NATIVE_PROFILE", "read_only")
            .env("FORGERUST_DATABASE_URL", &db_url);
        match value {
            Some(value) => {
                candidate.env(name, value);
            }
            None => {
                candidate.env_remove(name);
            }
        }
        rejected(candidate, diagnostic).await;
        for listener in [&provider, &database] {
            assert!(
                matches!(listener.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock),
                "preflight unexpectedly connected: {name}"
            );
        }
    }
}

/// Native variables cannot reroute the unchanged ACP admission path.
/// Biến native không thể đổi route admission ACP đang có.
#[tokio::test]
async fn native_n5_acp_keeps_old_route() {
    for backend in ["claude", "codex"] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_forgerust"));
        command
            .args([
                "agent",
                "run",
                "--backend",
                backend,
                "--prompt",
                "PROMPT_SENTINEL",
            ])
            .env_remove("FORGERUST_CLAUDE_CODE")
            .env_remove("FORGERUST_CLAUDE_ACP")
            .env_remove("FORGERUST_CODEX_ACP")
            .env("ANTHROPIC_API_KEY", "KEY_SENTINEL")
            .env("FORGERUST_CLAUDE_MODEL", "invalid-native-model")
            .stdin(Stdio::null())
            .kill_on_drop(true);
        rejected(command, "ACP adapter is not configured").await;
    }
}

/// The dedicated acceptance command exposes required pins and rejects noninteractive live before config or DB.
/// Command nghiệm thu riêng có các pin bắt buộc và chặn live không tương tác trước config hoặc DB.
#[tokio::test]
async fn native_r12_acceptance_cli_guards() {
    let help = Command::new(env!("CARGO_BIN_EXE_forgerust"))
        .args(["agent", "native-acceptance", "--help"])
        .output()
        .await
        .unwrap();
    assert!(help.status.success());
    let text = String::from_utf8_lossy(&help.stdout);
    for flag in [
        "--binary-sha256",
        "--source-manifest-sha256",
        "--source-manifest",
        "--provider-config",
        "--live",
        "--max-cost-microusd",
        "--provider-budget-reference",
    ] {
        assert!(text.contains(flag));
    }
    let mut command = Command::new(env!("CARGO_BIN_EXE_forgerust"));
    command
        .args([
            "agent",
            "native-acceptance",
            "--binary-sha256",
            "sha256:unused",
            "--source-manifest-sha256",
            "sha256:unused",
            "--source-manifest",
            "/not-read-inventory.json",
            "--provider-config",
            "/not-read.env",
            "--max-cost-microusd",
            "1",
            "--provider-budget-reference",
            "synthetic-quota",
            "--live",
        ])
        .stdin(Stdio::null());
    rejected(command, "native_acceptance_interactive_consent_required").await;
}
