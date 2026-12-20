//! Bounded offline native acceptance collector; metadata cannot grant runtime authority.
//! Collector nghiệm thu native offline bounded; metadata không cấp quyền runtime.

use std::{io, time::Duration};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Child;

/// Retain compiled metadata only, never stdout/transcript or unknown diagnostic content.
/// Chỉ giữ metadata đã kiểm tra, không stdout/transcript hoặc diagnostic lạ.
#[derive(Default, Debug)]
pub struct Evidence {
    pub events: Vec<String>,
    pub stdout_bytes: usize,
    pub stdout_sha256: String,
    pub signal_sent: bool,
    pub exit_success: bool,
    pub complete: bool,
    pub invocations: std::collections::BTreeMap<u64, Vec<String>>,
    pub snapshots: Vec<(u64, bool, u32, u32, String)>,
}
impl Evidence {
    /// Require ordered native completion plus both owner cleanup confirmations.
    /// Yêu cầu completion native đúng thứ tự cùng hai xác nhận cleanup owner.
    pub fn completed(&self) -> bool {
        self.complete
            && self.exit_success
            && !self.signal_sent
            && self.ordered(&["end_turn_validated", "session_closed", "pool_closed"])
    }
    /// Cancel evidence must exclude terminal completion and contain runtime signal/cleanup order.
    /// Evidence cancel phải loại terminal completion và có thứ tự signal/cleanup runtime.
    pub fn cancelled(&self) -> bool {
        self.complete
            && self.signal_sent
            && !self.exit_success
            && !self.events.iter().any(|e| e == "end_turn_validated")
            && self.ordered(&[
                "text_delta",
                "cancel_signal",
                "session_closed",
                "pool_closed",
            ])
    }
    /// Match an ordered subsequence without inferring absent boundaries from nearby labels.
    /// Khớp subsequence có thứ tự, không suy boundary thiếu từ nhãn gần đó.
    fn ordered(&self, expected: &[&str]) -> bool {
        let mut next = 0;
        for event in &self.events {
            if next < expected.len() && event == expected[next] {
                next += 1;
            }
        }
        next == expected.len()
    }
}
/// Validate one metadata frame against bounded schema and finite vocabulary.
/// Kiểm tra một frame metadata theo schema bounded và từ vựng hữu hạn.
fn frame(line: &[u8], evidence: &mut Evidence) -> io::Result<bool> {
    let text =
        std::str::from_utf8(line).map_err(|_| io::Error::other("invalid evidence encoding"))?;
    let Some(json) = text.strip_prefix("native_observer ") else {
        if text.contains("native_observation_incomplete") {
            return Err(io::Error::other("incomplete evidence"));
        }
        return Ok(false);
    };
    if evidence.events.len() >= 512 {
        return Err(io::Error::other("evidence overflow"));
    }
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|_| io::Error::other("malformed evidence"))?;
    let object = value
        .as_object()
        .ok_or_else(|| io::Error::other("invalid evidence schema"))?;
    if let Some(id) = value.get("invocation").and_then(|v| v.as_u64()) {
        if id == 0 || value["sequence"].as_u64() != Some(evidence.events.len() as u64 + 1) {
            return Err(io::Error::other("invalid invocation evidence"));
        }
        let phase = value["event"]
            .as_str()
            .ok_or_else(|| io::Error::other("missing phase"))?;
        let history = evidence.invocations.entry(id).or_default();
        if phase == "read_snapshot" {
            if object.len() != 9
                || value["tool"] != "file_read"
                || value["ok"] != true
                || ![
                    "sequence",
                    "event",
                    "tool",
                    "ok",
                    "invocation",
                    "staged",
                    "start_line",
                    "end_line",
                    "sha256",
                ]
                .iter()
                .all(|k| object.contains_key(*k))
                || !history.iter().any(|p| p == "dispatcher_admitted")
            {
                return Err(io::Error::other("invalid snapshot evidence"));
            }
            let start = value["start_line"]
                .as_u64()
                .filter(|n| *n > 0 && *n <= u32::MAX as u64)
                .ok_or_else(|| io::Error::other("range"))? as u32;
            let end = value["end_line"]
                .as_u64()
                .filter(|n| *n >= start as u64 && *n <= u32::MAX as u64)
                .ok_or_else(|| io::Error::other("range"))? as u32;
            let sha = value["sha256"]
                .as_str()
                .ok_or_else(|| io::Error::other("checksum"))?;
            let raw = sha.strip_prefix("sha256:").unwrap_or(sha);
            if raw.len() != 64 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(io::Error::other("checksum"));
            }
            let staged = value["staged"]
                .as_bool()
                .ok_or_else(|| io::Error::other("source"))?;
            evidence
                .snapshots
                .push((id, staged, start, end, sha.to_owned()));
        } else {
            if object.len() != 5
                || !["sequence", "event", "tool", "ok", "invocation"]
                    .iter()
                    .all(|k| object.contains_key(*k))
                || !value["tool"].is_null()
                || !value["ok"].is_null()
                || ![
                    "dispatcher_admitted",
                    "invocation_revoked",
                    "invocation_drain",
                    "receipt_returned",
                    "receipt_stopped",
                    "receipt_not_admitted",
                    "wire_reply_correlated",
                ]
                .contains(&phase)
            {
                return Err(io::Error::other("invalid invocation phase"));
            }
            if phase == "dispatcher_admitted"
                && history
                    .iter()
                    .any(|p| p == "invocation_revoked" || p == "dispatcher_admitted")
            {
                return Err(io::Error::other("admission after revoke or duplicate"));
            }
            if phase == "wire_reply_correlated"
                && !history.iter().any(|p| p.starts_with("receipt_"))
            {
                return Err(io::Error::other("reply without completion receipt"));
            }
            if phase == "invocation_drain" && !history.iter().any(|p| p == "invocation_revoked") {
                return Err(io::Error::other("drain before revoke"));
            }
            history.push(phase.to_owned());
        }
        evidence.events.push(phase.to_owned());
        return Ok(false);
    }
    if object.len() != 4
        || !["sequence", "event", "tool", "ok"]
            .iter()
            .all(|key| object.contains_key(*key))
        || value["sequence"].as_u64() != Some(evidence.events.len() as u64 + 1)
    {
        return Err(io::Error::other("invalid evidence sequence/schema"));
    }
    let name = value["event"]
        .as_str()
        .ok_or_else(|| io::Error::other("missing evidence kind"))?;
    if ![
        "request",
        "text_delta",
        "bridge_call_authorized",
        "bridge_result_correlated",
        "continuation_validated",
        "end_turn_validated",
        "cancel_signal",
        "session_closed",
        "session_unconfirmed",
        "pool_closed",
        "pool_unconfirmed",
        "turn_failed",
    ]
    .contains(&name)
    {
        return Err(io::Error::other("unknown evidence kind"));
    }
    let tool_event = matches!(name, "bridge_call_authorized" | "bridge_result_correlated");
    if tool_event {
        let tool = value["tool"]
            .as_str()
            .ok_or_else(|| io::Error::other("missing tool"))?;
        if ![
            "code_search",
            "code_read",
            "code_grep",
            "file_read",
            "edit_begin",
            "edit_status",
            "edit_diff",
            "edit_file",
            "write_file",
            "delete_file",
            "apply_patch",
        ]
        .contains(&tool)
        {
            return Err(io::Error::other("unknown tool"));
        }
    } else if !value["tool"].is_null() {
        return Err(io::Error::other("unexpected tool"));
    }
    if name == "bridge_result_correlated" {
        if !value["ok"].is_boolean() {
            return Err(io::Error::other("missing result status"));
        }
    } else if !value["ok"].is_null() {
        return Err(io::Error::other("unexpected result status"));
    }
    evidence.events.push(name.to_owned());
    if matches!(name, "session_unconfirmed" | "pool_unconfirmed") {
        return Err(io::Error::other("unconfirmed cleanup"));
    }
    Ok(name == "text_delta")
}
/// Drain both pipes concurrently with total byte/line/time caps; signal hook sees only validated deltas.
/// Đọc đồng thời hai pipe với cap tổng byte/dòng/thời gian; hook signal chỉ thấy delta đã kiểm tra.
pub async fn pipes<O, E, F>(
    mut stdout: O,
    mut stderr: E,
    budget: Duration,
    mut delta: F,
) -> io::Result<Evidence>
where
    O: AsyncRead + Unpin,
    E: AsyncRead + Unpin,
    F: FnMut() -> io::Result<bool>,
{
    let collect = async {
        use sha2::{Digest, Sha256};
        let mut output_hash = Sha256::new();
        let mut evidence = Evidence::default();
        let (mut out_done, mut err_done) = (false, false);
        let mut line = Vec::new();
        let mut total = 0usize;
        let mut out = [0u8; 4096];
        let mut err = [0u8; 1024];
        while !out_done || !err_done {
            tokio::select! {
                n=stdout.read(&mut out),if !out_done=>{
                    let n=n?; out_done=n==0;
                    total+=n; evidence.stdout_bytes+=n; output_hash.update(&out[..n]);
                },
                n=stderr.read(&mut err),if !err_done=>{
                    let n=n?; err_done=n==0; total+=n;
                    for byte in &err[..n] {
                        if *byte==b'\n' {
                            if frame(&line,&mut evidence)? && !evidence.signal_sent
                                && !evidence.events.iter().any(|e|e=="end_turn_validated") {
                                evidence.signal_sent=delta()?;
                            }
                            line.clear();
                        } else {
                            if line.len()>=4096 { return Err(io::Error::other("evidence line overflow")); }
                            line.push(*byte);
                        }
                    }
                }
            }
            if total > 262144 {
                return Err(io::Error::other("pipe byte limit"));
            }
        }
        if !line.is_empty() {
            return Err(io::Error::other("truncated evidence"));
        }
        evidence.stdout_sha256 = format!("sha256:{:x}", output_hash.finalize());
        evidence.complete = true;
        Ok(evidence)
    };
    tokio::time::timeout(budget, collect)
        .await
        .map_err(|_| io::Error::other("collector timeout"))?
}
/// Own child pipes and signal only this still-owned process; always await exit or force-clean owned child.
/// Sở hữu pipe child và chỉ signal process còn thuộc owner; luôn chờ exit hoặc dọn child sở hữu.
pub async fn child(
    child: &mut Child,
    cancel_on_delta: bool,
    budget: Duration,
) -> io::Result<Evidence> {
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("missing stdout pipe"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| io::Error::other("missing stderr pipe"))?;
    let deadline = tokio::time::Instant::now() + budget;
    let result = pipes(stdout, stderr, budget, || {
        if !cancel_on_delta || child.try_wait()?.is_some() {
            return Ok(false);
        }
        let pid = child
            .id()
            .ok_or_else(|| io::Error::other("child already exited"))?;
        // SAFETY: PID belongs to the unreaped child owned by this harness, never a caller-selected process.
        // AN TOÀN: PID thuộc child chưa reap do harness sở hữu, không phải process caller chọn.
        if unsafe { libc::kill(pid as i32, libc::SIGINT) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(true)
    })
    .await;
    match result {
        Ok(mut evidence) => match tokio::time::timeout_at(deadline, child.wait()).await {
            Ok(Ok(status)) => {
                evidence.exit_success = status.success();
                Ok(evidence)
            }
            _ => {
                let _ = child.kill().await;
                Err(io::Error::other("child termination unconfirmed"))
            }
        },
        Err(error) => {
            let _ = child.kill().await;
            let _ = child.wait().await;
            Err(error)
        }
    }
}
