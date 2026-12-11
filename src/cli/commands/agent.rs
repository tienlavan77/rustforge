//! Bounded ACP v1 transport, session filtering, safe text output and supervised cleanup.
//! Transport ACP v1 bounded, lọc session, xuất text an toàn và cleanup được giám sát.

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

/// Resolve live backend configuration but refuse launch until an enforced direct profile exists.
/// Resolve cấu hình backend live nhưng chặn launch tới khi có profile direct cưỡng chế.
pub async fn execute(command: AgentCommand) -> Result<()> {
    let AgentCommand::Run {
        backend,
        prompt,
        timeout_secs: _,
    } = command;
    validate_prompt(&prompt)?;
    let profile = DirectProfile::from_environment(&backend)?;
    adapter_executable(&backend)?;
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
    mut command: Command,
    prompt: &str,
    budget: Duration,
    output: &mut W,
    cancel: C,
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
    let result = session(&mut child, workspace.path(), prompt, budget, output, cancel).await;
    let cleanup = cleanup_child(&mut child, pid).await;
    cleanup?;
    workspace.close()?;
    result
}

/// Perform ACP v1 initialization under a separate timeout and start exactly one session.
/// Thực hiện initialize ACP v1 với timeout riêng và mở đúng một session.
async fn setup<R, W>(reader: &mut R, writer: &mut W, cwd: &Path) -> Result<String>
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
            "cwd":cwd,"mcpServers":[]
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
) -> Result<()>
where
    W: AsyncWrite + Unpin,
    C: std::future::Future<Output = ()>,
{
    let mut writer = child.stdin.take().ok_or("ACP stdin unavailable")?;
    let mut reader = BufReader::new(child.stdout.take().ok_or("ACP stdout unavailable")?);
    let id = timeout(INIT_TIMEOUT, setup(&mut reader, &mut writer, cwd))
        .await
        .map_err(|_| "ACP initialization timed out")??;
    send(
        &mut writer,
        json!({"jsonrpc":"2.0","id":3,"method":"session/prompt","params":{
            "sessionId":id,"prompt":[{"type":"text","text":prompt}]
        }}),
    )
    .await?;
    let interrupted = tokio::select! {
        result = prompt_updates(&mut reader, &mut writer, &id, output) => return result,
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
    loop {
        let frame = next_frame(reader).await?;
        if frame.get("method").is_some() && frame.get("id").is_some() {
            deny_request(writer, &frame).await?;
            return Err("ACP client capability denied in text-only profile".into());
        }
        if frame.get("method").and_then(Value::as_str) == Some("session/update") {
            if frame.pointer("/params/sessionId").and_then(Value::as_str) != Some(id) {
                continue;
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

/// Kill only the owned Linux process group and reap its leader within a bounded deadline.
/// Chỉ kill process group Linux do run sở hữu và reap leader trong deadline bounded.
async fn cleanup_child(child: &mut Child, pid: u32) -> Result<()> {
    // SAFETY: group ID comes only from a child spawned with process_group(0); never caller input.
    // AN TOÀN: group ID chỉ từ child spawn với process_group(0), không lấy từ caller.
    let result = unsafe { libc::kill(-(pid as i32), libc::SIGKILL) };
    if result != 0 && io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH) {
        return Err("ACP process group cleanup failed".into());
    }
    timeout(CANCEL_TIMEOUT, child.wait())
        .await
        .map_err(|_| "ACP child cleanup timed out")?
        .map_err(|_| "ACP child reap failed")?;
    Ok(())
}

#[cfg(test)]
#[path = "agent_tests.rs"]
mod tests;
