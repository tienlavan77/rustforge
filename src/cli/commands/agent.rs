//! Explicit native/ACP routing, bounded ACP transport and supervised cleanup.
//! Routing native/ACP tường minh, transport ACP bounded và cleanup được giám sát.

use crate::{cli::command::AgentCommand, modules::files::service::FileService};
use serde_json::{Value, json};
use std::{io, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader},
    process::{Child, Command},
    time::timeout,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const MAX_FRAME: usize = 1024 * 1024;
const MAX_PROMPT: usize = 32 * 1024;
const INIT_TIMEOUT: Duration = Duration::from_secs(15);
const CANCEL_TIMEOUT: Duration = Duration::from_secs(2);

/// Route native explicitly while retaining admission for pinned ACP profiles.
/// Route native tường minh và giữ admission cho profile ACP đã pin.
pub async fn execute(command: AgentCommand) -> Result<()> {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .try_init();
    if let AgentCommand::Profile { command } = command {
        return super::agent_profile::execute(command).await;
    }
    if let AgentCommand::Invoke {
        profile_id,
        project_id,
        message,
        token_env,
    } = command
    {
        return super::agent_invoke::execute(profile_id, project_id, message, token_env).await;
    }
    dispatch(command, super::agent_native::execute).await
}

/// Select native before any ACP-specific configuration; injection remains crate-private.
/// Chọn native trước mọi cấu hình riêng ACP; injection chỉ dùng trong crate.
pub(crate) async fn dispatch<F, Fut>(command: AgentCommand, native: F) -> Result<()>
where
    F: FnOnce(String, u64) -> Fut,
    Fut: std::future::Future<Output = Result<()>>,
{
    let (backend, prompt, timeout_secs) = match command {
        AgentCommand::Profile { .. } => {
            unreachable!("profile command is handled before native dispatch")
        }
        AgentCommand::Invoke { .. } => {
            unreachable!("invoke command is handled before native dispatch")
        }
        AgentCommand::Run {
            backend,
            prompt,
            timeout_secs,
        } => (backend, prompt, timeout_secs),
        AgentCommand::NativeAcceptance {
            binary_sha256,
            source_manifest_sha256,
            source_manifest,
            provider_config,
            max_cost_microusd,
            provider_budget_reference,
            live,
        } => {
            return super::native_acceptance::execute(
                binary_sha256,
                source_manifest_sha256,
                source_manifest,
                provider_config,
                max_cost_microusd,
                provider_budget_reference,
                live,
            )
            .await;
        }
    };
    validate_prompt(&prompt)?;
    if backend == "native-anthropic" {
        return native(prompt, timeout_secs).await;
    }
    if backend == "claude"
        && let Some(code) = std::env::var_os("FORGERUST_CLAUDE_CODE")
    {
        super::agent_contract::validate_claude_code(Path::new(&code)).await?;
        // A valid version alone never admits the unimplemented Claude discovery/runner profile.
        // Version hợp lệ không tự cấp profile discovery/runner Claude chưa triển khai.
        super::agent_contract::ClaudeDiscoveryPolicy::forge_rust()
            .require_adapter_evidence(false)?;
        return Err(
            "profile_unavailable[claude]: discovery and runner contract not verified".into(),
        );
    }
    let profile = DirectProfile::from_environment(&backend)?;
    let executable = adapter_executable(&backend)?;
    if backend == "codex"
        && let (Some(runtime), Some(node), Some(host_profile)) = (
            std::env::var_os("FORGERUST_AGENT_RUNTIME"),
            std::env::var_os("FORGERUST_AGENT_NODE"),
            std::env::var_os("FORGERUST_AGENT_PROFILE"),
        )
    {
        let expected = Path::new(&runtime).join("@agentclientprotocol/codex-acp/dist/index.js");
        if FileService::agent_runtime_executable(&executable)?
            != FileService::agent_runtime_executable(&expected)?
        {
            return Err("unsupported_version: adapter does not match pinned runtime".into());
        }
        let runner = super::agent_runner::AgentRunner::prepare_codex_from_profile(
            Path::new(&runtime),
            Path::new(&node),
            Path::new(&host_profile),
            None,
            Duration::from_secs(600),
        )
        .await?;
        let admitted = DirectProfile::from_runner(&runner)?;
        if !admitted.available {
            return Err("runner_unavailable".into());
        }
        let cancel = async {
            if tokio::signal::ctrl_c().await.is_ok() {
                tracing::info!(target:"forgerust::agent",ctrl_c_received=true,"acp_terminal_interrupt");
            }
        };
        return supervised_isolated(
            runner,
            &prompt,
            Duration::from_secs(timeout_secs.min(540)),
            &mut tokio::io::stdout(),
            cancel,
            None,
            &executable,
        )
        .await;
    }
    if !profile.available {
        return Err(format!("profile_unavailable[{}]: {}", profile.name, profile.reason).into());
    }
    Err(format!(
        "profile_unavailable[{}]: direct ACP runner is not enabled",
        profile.name
    )
    .into())
}

/// Reject empty and oversized prompt input without echoing caller content.
/// Từ chối prompt rỗng hoặc quá lớn mà không echo nội dung caller.
fn validate_prompt(prompt: &str) -> Result<()> {
    if prompt.trim().is_empty() || prompt.len() > MAX_PROMPT {
        return Err("ACP prompt must be non-empty and at most 32 KiB".into());
    }
    Ok(())
}

/// Immutable prerequisites for one direct backend profile.
/// Prerequisite bất biến cho profile direct của một backend.
#[derive(Debug)]
struct DirectProfile {
    name: &'static str,
    available: bool,
    reason: &'static str,
}

impl DirectProfile {
    /// Admit a direct profile only from live expiring runner capabilities.
    /// Chỉ cấp profile direct từ capability runner thực tế còn hạn.
    fn from_runner(runner: &super::agent_runner::AgentRunner) -> Result<Self> {
        runner.capabilities().verify()?;
        Ok(Self {
            name: "direct_text_only",
            available: true,
            reason: "namespace runner admitted",
        })
    }

    /// Refuse live execution unless a verified runner and auth reference are present.
    /// Từ chối chạy live nếu chưa có runner và auth reference được xác minh.
    fn from_environment(backend: &str) -> Result<Self> {
        let isolation = std::env::var("FORGERUST_AGENT_ISOLATION").ok();
        let auth = std::env::var("FORGERUST_AGENT_AUTH_REF").ok();
        if backend == "claude" {
            if let Ok(version) = std::env::var("FORGERUST_CLAUDE_CODE_VERSION") {
                if !version_at_least(&version, 2, 1, 328) {
                    return Err(format!(
                        "unsupported_version: Claude Code {version} is below 2.1.328"
                    )
                    .into());
                }
            }
        }
        if isolation.as_deref() != Some("verified") || auth.as_deref() != Some("verified") {
            return Ok(Self {
                name: "direct_text_only",
                available: false,
                reason: "verified isolation/auth profile is missing",
            });
        }
        Ok(Self {
            name: "direct_text_only",
            available: false,
            reason: "text-only capability runner is not enabled",
        })
    }
}

/// Compare a dotted version without exposing paths or credentials.
/// So sánh version dotted mà không lộ path hoặc credential.
fn version_at_least(value: &str, major: u64, minor: u64, patch: u64) -> bool {
    let mut parts = value
        .split('.')
        .map(|part| part.parse::<u64>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    ) >= (major, minor, patch)
}

/// Require an absolute operator-selected executable; never resolve it relative to project cwd.
/// Yêu cầu executable tuyệt đối do operator chọn; không resolve tương đối theo cwd project.
fn adapter_executable(backend: &str) -> Result<std::path::PathBuf> {
    let variable = match backend {
        "codex" => "FORGERUST_CODEX_ACP",
        "claude" => "FORGERUST_CLAUDE_ACP",
        _ => return Err("unsupported ACP backend".into()),
    };
    let path = std::env::var_os(variable)
        .ok_or_else(|| format!("{variable} is required; ACP adapter is not configured"))?;
    let path = std::path::PathBuf::from(path);
    if !path.is_absolute() {
        return Err("ACP adapter executable must be an absolute path".into());
    }
    // Filesystem metadata validation belongs to the FileService boundary.
    // Kiểm tra metadata filesystem thuộc boundary FileService.
    Ok(path)
}

/// Exercise the production transport only after a trusted runner has enforced its profile.
/// Chỉ chạy transport production sau khi runner tin cậy đã cưỡng chế profile.
#[allow(dead_code)] // Live entry stays closed until backend-specific isolation is verified.
async fn supervised<W, C>(
    command: Command,
    prompt: &str,
    budget: Duration,
    output: &mut W,
    cancel: C,
) -> Result<()>
where
    W: AsyncWrite + Unpin,
    C: std::future::Future<Output = ()>,
{
    supervised_config(command, prompt, budget, output, cancel, &[], None, None).await
}

/// Run an ACP adapter with an owned MCP binding after the host has enforced adapter isolation.
/// Chạy adapter ACP với MCP binding thuộc host sau khi host cưỡng chế isolation adapter.
/// This library entry does not grant CLI live admission or establish external-discovery isolation.
/// Entry library không cấp quyền CLI live hoặc chứng minh isolation discovery bên ngoài.
pub async fn supervised_bound<W, C>(
    command: Command,
    prompt: &str,
    budget: Duration,
    output: &mut W,
    cancel: C,
    mut bound: crate::modules::mcp::agent_session::BoundMcpSession,
    backend: &str,
    executable: &Path,
) -> Result<()>
where
    W: AsyncWrite + Unpin,
    C: std::future::Future<Output = ()>,
{
    let declaration = match backend {
        "codex" => bound.codex_declaration(executable),
        "claude" => bound.claude_declaration(executable),
        _ => Err(io::Error::other("unsupported ACP backend")),
    };
    let result = match declaration {
        Ok(config) => {
            bound.validate_declarations(std::slice::from_ref(&config), executable)?;
            supervised_config(
                command,
                prompt,
                budget,
                output,
                cancel,
                &[config],
                Some(&mut bound),
                None,
            )
            .await
        }
        Err(_) => Err("ACP MCP configuration unavailable".into()),
    };
    let cleanup = bound.close().await;
    cleanup?;
    result
}

/// Run the existing ACP transport with an expiring OS runner and an optional trusted MCP session.
/// Chạy transport ACP hiện có với OS runner có hạn và session MCP tin cậy tùy chọn.
pub async fn supervised_isolated<W, C>(
    runner: super::agent_runner::AgentRunner,
    prompt: &str,
    budget: Duration,
    output: &mut W,
    cancel: C,
    mut bound: Option<crate::modules::mcp::agent_session::BoundMcpSession>,
    bridge: &Path,
) -> Result<()>
where
    W: AsyncWrite + Unpin,
    C: std::future::Future<Output = ()>,
{
    runner.capabilities().verify()?;
    let servers = match bound.as_ref() {
        Some(binding) => {
            let declaration = binding.codex_declaration(bridge)?;
            binding.validate_declarations(std::slice::from_ref(&declaration), bridge)?;
            vec![declaration]
        }
        None => Vec::new(),
    };
    let result = supervised_config(
        Command::new("/usr/bin/false"),
        prompt,
        budget,
        output,
        cancel,
        &servers,
        bound.as_mut(),
        Some(&runner),
    )
    .await;
    let mcp_cleanup = match bound.as_mut() {
        Some(binding) => binding.close().await,
        None => Ok(()),
    };
    let runner_cleanup = runner.close().await;
    mcp_cleanup?;
    runner_cleanup?;
    result
}

/// Keep ACP transport and process cleanup shared between direct fixtures and bound MCP runs.
/// Chia sẻ transport ACP và cleanup process giữa fixture direct và run MCP bound.
async fn supervised_config<W, C>(
    mut command: Command,
    prompt: &str,
    budget: Duration,
    output: &mut W,
    cancel: C,
    servers: &[Value],
    bound: Option<&mut crate::modules::mcp::agent_session::BoundMcpSession>,
    runner: Option<&super::agent_runner::AgentRunner>,
) -> Result<()>
where
    W: AsyncWrite + Unpin,
    C: std::future::Future<Output = ()>,
{
    validate_prompt(prompt)?;
    if !cfg!(target_os = "linux") {
        return Err("ACP process supervision is unsupported on this platform".into());
    }
    let workspace = FileService::agent_workspace()?;
    if let Some(runner) = runner {
        command = runner.command(if servers.is_empty() {
            None
        } else {
            Some(Path::new(
                servers[0]["command"].as_str().ok_or("MCP bridge invalid")?,
            ))
        })?;
    }
    command
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", workspace.path())
        .env("TMPDIR", workspace.path())
        .current_dir(workspace.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .process_group(0);
    let mut child = command
        .spawn()
        .map_err(|_| "ACP adapter could not be started")?;
    let pid = child.id().ok_or("ACP adapter PID unavailable")?;
    let mut owned_group = OwnedProcessGroup(Some(pid));
    let result = session(
        &mut child,
        if runner.is_some() {
            Path::new("/work")
        } else {
            workspace.path()
        },
        prompt,
        budget,
        output,
        cancel,
        servers,
        bound.as_deref(),
    )
    .await;
    let cleanup = cleanup_child(&mut child, pid, bound).await;
    if cleanup.is_ok() {
        owned_group.0 = None;
    }
    let scratch_cleanup = workspace.close();
    cleanup?;
    scratch_cleanup?;
    result
}

/// Perform ACP v1 initialization under a separate timeout and start exactly one session.
/// Thực hiện initialize ACP v1 với timeout riêng và mở đúng một session.
async fn setup<R, W>(
    reader: &mut R,
    writer: &mut W,
    cwd: &Path,
    servers: &[Value],
) -> Result<String>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    send(
        writer,
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion":1,"clientCapabilities":{},
            "clientInfo":{"name":"forgerust","version":env!("CARGO_PKG_VERSION")}
        }}),
    )
    .await?;
    let init = response(reader, writer, 1).await?;
    if init.pointer("/result/protocolVersion") != Some(&json!(1)) {
        return Err("ACP protocol version is unsupported".into());
    }
    send(
        writer,
        json!({"jsonrpc":"2.0","id":2,"method":"session/new","params":{
            "cwd":cwd,"mcpServers":servers
        }}),
    )
    .await?;
    let created = response(reader, writer, 2).await?;
    let id = created
        .pointer("/result/sessionId")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty() && id.len() <= 256)
        .ok_or("ACP session identity invalid")?;
    Ok(id.to_owned())
}

/// Stream only this session and send cancel notification before bounded forced cleanup.
/// Chỉ stream session hiện tại và gửi cancel notification trước cleanup cưỡng chế bounded.
async fn session<W, C>(
    child: &mut Child,
    cwd: &Path,
    prompt: &str,
    budget: Duration,
    output: &mut W,
    cancel: C,
    servers: &[Value],
    bound: Option<&crate::modules::mcp::agent_session::BoundMcpSession>,
) -> Result<()>
where
    W: AsyncWrite + Unpin,
    C: std::future::Future<Output = ()>,
{
    let mut writer = child.stdin.take().ok_or("ACP stdin unavailable")?;
    let mut reader = BufReader::new(child.stdout.take().ok_or("ACP stdout unavailable")?);
    let id = timeout(INIT_TIMEOUT, setup(&mut reader, &mut writer, cwd, servers))
        .await
        .map_err(|_| "ACP initialization timed out")??;
    if let Some(bound) = bound {
        // Upstream starts MCP asynchronously; wait before prompt rather than weakening readiness.
        // Upstream mở MCP bất đồng bộ; chờ trước prompt thay vì nới guard readiness.
        timeout(Duration::from_secs(10), async {
            loop {
                if bound.verify_ready().is_ok() {
                    return Ok::<(), io::Error>(());
                }
                tokio::select! {
                    () = bound.wait_closed() => return Err(io::Error::other("mcp_unavailable")),
                    () = tokio::time::sleep(Duration::from_millis(25)) => {}
                }
            }
        })
        .await
        .map_err(|_| "ACP MCP session not verified")??;
    }
    send(
        &mut writer,
        json!({"jsonrpc":"2.0","id":3,"method":"session/prompt","params":{
            "sessionId":id,"prompt":[{"type":"text","text":prompt}]
        }}),
    )
    .await?;
    let interrupted = tokio::select! {
        biased;
        result = prompt_updates_profile(&mut reader, &mut writer, &id, output, bound.is_some()) => return result,
        () = async {
            match bound {
                Some(bound) => bound.wait_closed().await,
                None => std::future::pending::<()>().await,
            }
        } => "mcp_unavailable: MCP closed during prompt",
        () = cancel => "ACP session cancelled",
        () = tokio::time::sleep(budget) => "ACP turn timed out",
    };
    // ACP v1 cancel is a notification, not a request with a separate acknowledgement.
    // Cancel ACP v1 là notification, không phải request có acknowledgement riêng.
    let _ = timeout(CANCEL_TIMEOUT, async {
        send(
            &mut writer,
            json!({"jsonrpc":"2.0","method":"session/cancel","params":{"sessionId":id}}),
        )
        .await?;
        loop {
            let frame = next_frame(&mut reader).await?;
            if frame.get("id") == Some(&json!(3)) {
                let acknowledged = frame
                    .pointer("/result/stopReason")
                    .and_then(serde_json::Value::as_str)
                    == Some("cancelled");
                tracing::info!(target:"forgerust::agent",
                    cancel_requested=true, adapter_cancel_acknowledged=acknowledged,
                    "acp_cancel_response");
                break;
            }
        }
        Ok::<(), Box<dyn std::error::Error>>(())
    })
    .await;
    Err(interrupted.into())
}

/// Filter session updates, deny client capabilities and accept only end_turn completion.
/// Lọc update session, từ chối capability client và chỉ chấp nhận completion end_turn.
#[cfg(test)]
async fn prompt_updates<R, W, O>(
    reader: &mut R,
    writer: &mut W,
    id: &str,
    output: &mut O,
) -> Result<()>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
    O: AsyncWrite + Unpin,
{
    prompt_updates_profile(reader, writer, id, output, false).await
}

/// Correlate single-use read-only MCP permissions with previously announced bound tool calls.
/// Đối chiếu permission MCP chỉ đọc dùng một lần với tool call bound đã được thông báo.
async fn prompt_updates_profile<R, W, O>(
    reader: &mut R,
    writer: &mut W,
    id: &str,
    output: &mut O,
    bound_readers: bool,
) -> Result<()>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
    O: AsyncWrite + Unpin,
{
    let mut announced_readers = std::collections::HashSet::new();
    loop {
        let frame = next_frame(reader).await?;
        if frame.get("method").is_some() && frame.get("id").is_some() {
            if bound_readers && approve_bound_reader(&frame, id, &mut announced_readers) {
                send(writer,json!({"jsonrpc":"2.0","id":frame["id"],"result":{"outcome":{"outcome":"selected","optionId":"allow_once"}}})).await?;
                continue;
            }
            deny_request(writer, &frame).await?;
            return Err("ACP client capability denied in text-only profile".into());
        }
        if frame.get("method").and_then(Value::as_str) == Some("session/update") {
            if frame.pointer("/params/sessionId").and_then(Value::as_str) != Some(id) {
                continue;
            }
            let update = &frame["params"]["update"];
            if bound_readers
                && update["sessionUpdate"] == "tool_call"
                && update["rawInput"]["server"] == "forgerust"
                && matches!(
                    update["rawInput"]["tool"].as_str(),
                    Some("file_read" | "code_read" | "code_search" | "code_grep")
                )
                && let Some(call_id) = update["toolCallId"].as_str().filter(|v| v.len() <= 256)
                && announced_readers.len() < 64
            {
                announced_readers.insert(call_id.to_owned());
            }
            if frame
                .pointer("/params/update/sessionUpdate")
                .and_then(Value::as_str)
                == Some("agent_message_chunk")
                && frame
                    .pointer("/params/update/content/type")
                    .and_then(Value::as_str)
                    == Some("text")
                && let Some(text) = frame
                    .pointer("/params/update/content/text")
                    .and_then(Value::as_str)
            {
                output
                    .write_all(sanitize(text).as_bytes())
                    .await
                    .map_err(|_| "ACP terminal output failed")?;
                output
                    .flush()
                    .await
                    .map_err(|_| "ACP terminal flush failed")?;
            }
            continue;
        }
        if frame.get("id").is_some() {
            if frame.get("id") != Some(&json!(3)) {
                return Err("ACP unexpected response identity".into());
            }
            if frame.get("error").is_some() {
                return Err(
                    "ACP prompt rejected (authentication or backend error; details withheld)"
                        .into(),
                );
            }
            return match frame.pointer("/result/stopReason").and_then(Value::as_str) {
                Some("end_turn") => Ok(()),
                Some("cancelled") => Err("ACP backend cancelled the turn".into()),
                _ => Err("ACP prompt did not complete successfully".into()),
            };
        }
    }
}

/// Reject forged, replayed, cross-session and non-MCP permission grants.
/// Chặn grant permission giả, replay, sai session và ngoài MCP.
#[cfg(test)]
#[test]
fn agent_reader_permission_is_single_use() {
    let request = json!({"method":"session/request_permission","params":{
        "sessionId":"owned","_meta":{"is_mcp_tool_approval":true},
        "toolCall":{"toolCallId":"read-1"},
        "options":[{"kind":"allow_once","optionId":"allow_once"}]}});
    for pointer in [
        "/params/sessionId",
        "/params/_meta/is_mcp_tool_approval",
        "/params/toolCall/toolCallId",
        "/method",
        "/params/options/0/kind",
    ] {
        let mut bad = request.clone();
        *bad.pointer_mut(pointer).unwrap() = json!("wrong");
        let mut calls = std::collections::HashSet::from(["read-1".into()]);
        assert!(!approve_bound_reader(&bad, "owned", &mut calls));
    }
    let mut calls = std::collections::HashSet::from(["read-1".into()]);
    assert!(approve_bound_reader(&request, "owned", &mut calls));
    assert!(!approve_bound_reader(&request, "owned", &mut calls));
}

/// Accept only one reader permission for this session; never accept shell, file mutation or host commit.
/// Chỉ chấp nhận permission reader một lần cho session này; không cấp shell, sửa file hoặc commit host.
fn approve_bound_reader(
    frame: &Value,
    id: &str,
    announced: &mut std::collections::HashSet<String>,
) -> bool {
    if frame["method"] != "session/request_permission"
        || frame["params"]["sessionId"] != id
        || frame["params"]["_meta"]["is_mcp_tool_approval"] != true
        || !frame["params"]["options"]
            .as_array()
            .is_some_and(|options| {
                options.iter().any(|option| {
                    option["optionId"] == "allow_once" && option["kind"] == "allow_once"
                })
            })
    {
        return false;
    }
    frame["params"]["toolCall"]["toolCallId"]
        .as_str()
        .is_some_and(|call| announced.remove(call))
}

/// Remove terminal controls and bidi formatting while preserving plain text and newlines.
/// Loại control terminal và bidi formatting, giữ text thuần và newline.
fn sanitize(text: &str) -> String {
    text.chars().filter(|c| (!c.is_control() || matches!(c, '\n' | '\t'))
        && !matches!(*c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).collect()
}

/// Serialize bounded outgoing protocol without logging payload or credentials.
/// Serialize protocol gửi đi bounded, không log payload hoặc credential.
async fn send<W: AsyncWrite + Unpin>(writer: &mut W, frame: Value) -> Result<()> {
    let bytes = serde_json::to_vec(&frame)?;
    if bytes.len() > MAX_FRAME {
        return Err("ACP request exceeds frame limit".into());
    }
    writer
        .write_all(&bytes)
        .await
        .map_err(|_| "ACP transport write failed")?;
    writer
        .write_all(b"\n")
        .await
        .map_err(|_| "ACP transport write failed")?;
    writer
        .flush()
        .await
        .map_err(|_| "ACP transport flush failed")?;
    Ok(())
}

/// Bound allocation before reading an entire frame, including lines without newlines.
/// Giới hạn cấp phát trước khi đọc hết frame, kể cả dòng không có newline.
async fn next_frame<R: AsyncBufRead + Unpin>(reader: &mut R) -> Result<Value> {
    let mut bytes = Vec::new();
    loop {
        let buffer = reader
            .fill_buf()
            .await
            .map_err(|_| "ACP transport read failed")?;
        if buffer.is_empty() {
            return Err("ACP adapter closed before completion".into());
        }
        let count = buffer
            .iter()
            .position(|b| *b == b'\n')
            .map_or(buffer.len(), |i| i + 1);
        if bytes.len() + count > MAX_FRAME {
            return Err("ACP response exceeds frame limit".into());
        }
        let done = buffer[count - 1] == b'\n';
        bytes.extend_from_slice(&buffer[..count]);
        reader.consume(count);
        if done {
            break;
        }
    }
    let frame: Value =
        serde_json::from_slice(&bytes).map_err(|_| "ACP response is invalid JSON")?;
    if frame.get("jsonrpc") != Some(&json!("2.0")) || !frame.is_object() {
        return Err("ACP response is not JSON-RPC 2.0".into());
    }
    Ok(frame)
}

/// Match setup responses exactly and deny all inbound client requests without approval.
/// Ghép response setup chính xác và từ chối mọi request client, không tự duyệt.
async fn response<R, W>(reader: &mut R, writer: &mut W, id: u64) -> Result<Value>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    loop {
        let frame = next_frame(reader).await?;
        if frame.get("method").is_some() {
            if frame.get("id").is_some() {
                deny_request(writer, &frame).await?;
                return Err("ACP client capability denied in text-only profile".into());
            }
            continue;
        }
        if frame.get("id") != Some(&json!(id)) {
            return Err("ACP unexpected response identity".into());
        }
        if frame.get("error").is_some() {
            return Err("ACP initialization/session rejected (details withheld)".into());
        }
        return Ok(frame);
    }
}

/// Refuse permission requests and unsupported filesystem/terminal capabilities.
/// Từ chối permission request và capability filesystem/terminal không hỗ trợ.
async fn deny_request<W: AsyncWrite + Unpin>(writer: &mut W, frame: &Value) -> Result<()> {
    let reply = if frame.get("method").and_then(Value::as_str) == Some("session/request_permission")
    {
        json!({"jsonrpc":"2.0","id":frame["id"],"result":{"outcome":{"outcome":"cancelled"}}})
    } else {
        json!({"jsonrpc":"2.0","id":frame["id"],"error":{"code":-32601,"message":"Capability unavailable in text-only profile"}})
    };
    send(writer, reply).await
}

/// Signal only the owned process group if its supervising future is dropped.
/// Chỉ signal process group sở hữu nếu future giám sát bị drop.
struct OwnedProcessGroup(Option<u32>);

impl Drop for OwnedProcessGroup {
    /// Stop in-group adapter descendants on cancellation without blocking or claiming synchronous reap.
    /// Dừng descendant adapter trong group khi hủy, không block hoặc claim reap đồng bộ.
    fn drop(&mut self) {
        if let Some(pid) = self.0.take() {
            // SAFETY: this PID belongs only to our child spawned in process_group(0).
            // AN TOÀN: PID này chỉ thuộc child do ta spawn bằng process_group(0).
            unsafe {
                libc::kill(-(pid as i32), libc::SIGKILL);
            }
        }
    }
}

/// Stop the owned group, close MCP, reap the leader, then allow scratch disposal.
/// Dừng group sở hữu, đóng MCP, reap leader rồi mới cho phép dọn scratch.
async fn cleanup_child(
    child: &mut Child,
    pid: u32,
    bound: Option<&mut crate::modules::mcp::agent_session::BoundMcpSession>,
) -> Result<()> {
    // SAFETY: group ID comes only from a child spawned with process_group(0); never caller input.
    // AN TOÀN: group ID chỉ từ child spawn với process_group(0), không lấy từ caller.
    let result = unsafe { libc::kill(-(pid as i32), libc::SIGKILL) };
    if result != 0 && io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH) {
        return Err("ACP process group cleanup failed".into());
    }
    let mcp_cleanup = match bound {
        Some(bound) => bound.close().await,
        None => Ok(()),
    };
    timeout(CANCEL_TIMEOUT, child.wait())
        .await
        .map_err(|_| "ACP child cleanup timed out")?
        .map_err(|_| "ACP child reap failed")?;
    mcp_cleanup?;
    tracing::info!(
        server = "forgerust",
        status = "cleanup_completed",
        "acp_cleanup"
    );
    Ok(())
}

#[cfg(test)]
#[path = "agent_tests.rs"]
mod tests;
