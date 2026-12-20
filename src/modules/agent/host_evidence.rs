//! Bounded host evidence wire validation; framing never authenticates an operator or grants execution.
//! Kiểm tra wire evidence host bounded; framing không xác thực operator hoặc cấp quyền thực thi.
//! No CLI entrypoint consumes this module until an authorized supervisor boundary is integrated.
//! Chưa có entrypoint CLI dùng module này trước khi tích hợp boundary supervisor được ủy quyền.

use serde::Deserialize;
use std::{io, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    process::Child,
    time::{Instant, timeout_at},
};
use uuid::Uuid;

const FRAME_CAP: usize = 1024;
const FRAME_COUNT: usize = 8;
const PIPE_CAP: u64 = 65536;

/// One finite evidence mode; preflight cannot contain a live verdict or receipt.
/// Một mode evidence hữu hạn; preflight không được chứa verdict hoặc receipt live.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Preflight,
    Read,
    Staged,
    CancelSse,
    CancelRpc,
}

/// Expected correlation from the supervisor, never deserialized as an authorization grant.
/// Correlation dự kiến từ supervisor, không deserialize để cấp quyền.
#[derive(Debug, Clone, Copy)]
pub struct Expected {
    pub run: Uuid,
    pub session: Uuid,
    pub mode: Mode,
}

/// Finite wire vocabulary; no source, statement, path, credentials or arbitrary diagnostics.
/// Từ vựng wire hữu hạn; không source, statement, path, credential hoặc diagnostic tùy ý.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Event {
    Bound,
    Prepared,
    StagedReadback,
    EntryPresent,
    EndTurn,
    ReadPass,
    EntryAbsent,
    SessionClosed,
    PoolClosed,
    Done,
    CancelSse,
    CancelRpc,
    CancelConfirmed,
}

/// Strict versioned frame; scope fields correlate evidence but confer no authority.
/// Frame versioned strict; trường scope đối chiếu evidence nhưng không cấp quyền.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Frame {
    version: u8,
    run: Uuid,
    session: Uuid,
    mode: Mode,
    sequence: usize,
    event: Event,
    #[serde(default)]
    requests: Option<u32>,
}

/// Wire-only completion, deliberately distinct from an authenticated acceptance verdict.
/// Completion chỉ về wire, cố ý tách khỏi verdict nghiệm thu đã xác thực.
#[derive(Debug, PartialEq, Eq)]
pub struct WireCompletion {
    pub mode: Mode,
    pub frames: usize,
    pub requests: Option<u32>,
}

/// Produce fixed diagnostics without reflecting untrusted bytes.
/// Tạo diagnostic cố định không phản chiếu bytes không tin cậy.
fn invalid() -> io::Error {
    io::Error::other("native_host_evidence_invalid")
}

/// Require exact lifecycle/cardinality with one absolute deadline and EOF after done.
/// Yêu cầu lifecycle/cardinality chính xác với deadline tuyệt đối và EOF sau done.
/// The caller must separately authenticate the supervisor and establish IPC provenance.
/// Caller phải xác thực supervisor và thiết lập provenance IPC riêng.
pub async fn validate_stream<R: AsyncRead + Unpin>(
    input: &mut R,
    expected: Expected,
    deadline: Instant,
) -> io::Result<WireCompletion> {
    if expected.run.is_nil() || expected.session.is_nil() {
        return Err(invalid());
    }
    let events: &[Event] = match expected.mode {
        Mode::Preflight => &[
            Event::Bound,
            Event::Prepared,
            Event::SessionClosed,
            Event::PoolClosed,
            Event::Done,
        ],
        Mode::Read => &[
            Event::Bound,
            Event::EndTurn,
            Event::SessionClosed,
            Event::PoolClosed,
            Event::ReadPass,
            Event::Done,
        ],
        Mode::CancelSse => &[
            Event::Bound,
            Event::CancelSse,
            Event::SessionClosed,
            Event::PoolClosed,
            Event::CancelConfirmed,
            Event::Done,
        ],
        Mode::CancelRpc => &[
            Event::Bound,
            Event::CancelRpc,
            Event::SessionClosed,
            Event::PoolClosed,
            Event::CancelConfirmed,
            Event::Done,
        ],
        Mode::Staged => &[
            Event::Bound,
            Event::StagedReadback,
            Event::EntryPresent,
            Event::EndTurn,
            Event::SessionClosed,
            Event::PoolClosed,
            Event::EntryAbsent,
            Event::Done,
        ],
    };
    let read = async {
        let mut line = Vec::with_capacity(FRAME_CAP);
        let mut count = 0;
        let mut requests = None;
        loop {
            let byte = match input.read_u8().await {
                Ok(byte) => byte,
                Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => {
                    if line.is_empty() && count == events.len() {
                        return Ok(WireCompletion {
                            mode: expected.mode,
                            frames: count,
                            requests,
                        });
                    }
                    return Err(invalid());
                }
                Err(_) => return Err(invalid()),
            };
            if count >= events.len() || count >= FRAME_COUNT || line.len() >= FRAME_CAP {
                return Err(invalid());
            }
            if byte != b'\n' {
                line.push(byte);
                continue;
            }
            let frame: Frame = serde_json::from_slice(&line).map_err(|_| invalid())?;
            if frame.version != 1
                || frame.run != expected.run
                || frame.session != expected.session
                || frame.mode != expected.mode
                || frame.sequence != count + 1
                || frame.event != events[count]
            {
                return Err(invalid());
            }
            if let Some(n) = frame.requests {
                if frame.event != Event::Done
                    || n > 8
                    || (expected.mode == Mode::Preflight && n != 0)
                {
                    return Err(invalid());
                }
                requests = Some(n);
            }
            count += 1;
            line.clear();
        }
    };
    timeout_at(deadline, read)
        .await
        .map_err(|_| io::Error::other("native_host_evidence_timeout"))?
}

/// Drain an untrusted output channel without parsing model text as host evidence.
/// Đọc bỏ kênh output không tin cậy mà không parse text model thành evidence host.
async fn discard<R: AsyncRead + Unpin>(input: R) -> io::Result<()> {
    let mut limited = input.take(PIPE_CAP + 1);
    let count = tokio::io::copy(&mut limited, &mut tokio::io::sink()).await?;
    if count > PIPE_CAP {
        return Err(io::Error::other("native_host_output_limit"));
    }
    Ok(())
}

/// Collect a dedicated IPC reader concurrently with output; reap only the supplied owned child.
/// Thu reader IPC riêng đồng thời với output; chỉ reap child được chuyển quyền sở hữu.
/// A successful return validates framing/exit only, never operator authentication or actual A/B facts.
/// Trả thành công chỉ xác minh framing/exit, không xác thực operator hoặc facts A/B thực tế.
pub async fn collect_owned_child<R: AsyncRead + Unpin>(
    mut child: Child,
    mut evidence: R,
    expected: Expected,
    budget: Duration,
) -> io::Result<WireCompletion> {
    let deadline = Instant::now() + budget.min(Duration::from_secs(60));
    let collected = async {
        let stdout = child.stdout.take().ok_or_else(invalid)?;
        let stderr = child.stderr.take().ok_or_else(invalid)?;
        let (wire, (), ()) = tokio::try_join!(
            validate_stream(&mut evidence, expected, deadline),
            discard(stdout),
            discard(stderr),
        )?;
        if !child.wait().await?.success() {
            return Err(io::Error::other("native_host_child_failed"));
        }
        Ok(wire)
    };
    let result = match timeout_at(deadline, collected).await {
        Ok(result) => result,
        Err(_) => Err(io::Error::other("native_host_evidence_timeout")),
    };
    if result.is_err() {
        let _ = child.kill().await;
        // Wait even when kill reports already exited; never leave an owned zombie.
        // Vẫn wait khi kill báo đã exit; không để zombie thuộc owner.
        child.wait().await?;
    }
    result
}

#[cfg(test)]
#[path = "host_evidence/tests.rs"]
mod tests;
