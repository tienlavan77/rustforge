//! Opt-in bounded native runtime metadata; no payloads, credentials or dispatch authority.
//! Metadata runtime native bounded opt-in; không payload, credential hoặc quyền dispatch.

use super::contract::ReadTool;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use std::time::Duration;
use tokio::{
    io::{AsyncWrite, AsyncWriteExt},
    sync::mpsc,
};

const MAX_EVENTS: usize = 512;

/// Finite vocabulary only; callers cannot insert prompt, path, raw IDs or upstream diagnostics.
/// Chỉ từ vựng hữu hạn; caller không thể chèn prompt, path, ID thô hoặc diagnostic upstream.
#[derive(Debug, Clone)]
pub(crate) enum Event {
    Request,
    TextDelta,
    ToolStart(ReadTool),
    ToolResult(ReadTool, bool),
    Continuation,
    Completed,
    CancelSignal,
    CleanupClosed,
    CleanupUnconfirmed,
    PoolClosed,
    PoolUnconfirmed,
    TurnFailed,
    Invocation(u64, &'static str),
    ReadSnapshot(u64, bool, u32, u32, String),
}
/// Task-local channel owns no model context and never propagates into unrelated spawned work.
/// Channel task-local không giữ context model và không lan sang task spawn không liên quan.
#[derive(Clone)]
pub(crate) struct State {
    sender: mpsc::Sender<Event>,
    count: Arc<AtomicUsize>,
    incomplete: Arc<AtomicBool>,
    monitor: Option<Arc<dyn Fn(&Event) + Send + Sync>>,
}
tokio::task_local! { static ACTIVE: State; }

/// Emit metadata without blocking dispatch; overflow invalidates evidence rather than dropping silently.
/// Phát metadata không block dispatch; overflow làm evidence không đủ thay vì âm thầm bỏ.
pub(crate) fn emit(event: Event) {
    let _ = ACTIVE.try_with(|state| state.emit(event));
}
impl State {
    /// Share bounded metadata delivery with a specifically registered native invocation only.
    /// Chia sẻ delivery metadata bounded chỉ với invocation native đã đăng ký cụ thể.
    pub(crate) fn emit(&self, event: Event) {
        if let Some(monitor) = &self.monitor {
            monitor(&event);
        }
        if self.count.fetch_add(1, Ordering::Relaxed) >= MAX_EVENTS
            || self.sender.try_send(event).is_err()
        {
            self.incomplete.store(true, Ordering::Relaxed);
        }
    }
}
/// Capture this host observer for native server tasks without inheriting other task-local data.
/// Chụp observer host này cho task server native, không kế thừa task-local data khác.
pub(crate) fn capture() -> Option<State> {
    ACTIVE.try_with(Clone::clone).ok()
}

/// Encode only compiled labels and local sequence numbers, never real provider/tool IDs.
/// Encode riêng nhãn compile và số thứ tự cục bộ, không ID provider/tool thật.
fn frame(sequence: usize, event: Event) -> String {
    if let Event::Invocation(id, phase) = &event {
        return format!(
            "native_observer {}\n",
            serde_json::json!({
                "sequence":sequence,"event":phase,"tool":null,"ok":null,"invocation":id
            })
        );
    }
    if let Event::ReadSnapshot(id, staged, start, end, sha256) = &event {
        return format!(
            "native_observer {}\n",
            serde_json::json!({
                "sequence":sequence,"event":"read_snapshot","tool":"file_read","ok":true,
                "invocation":id,"staged":staged,"start_line":start,"end_line":end,"sha256":sha256
            })
        );
    }
    let (kind, tool, ok) = match event {
        Event::Request => ("request", None, None),
        Event::TextDelta => ("text_delta", None, None),
        Event::ToolStart(t) => ("bridge_call_authorized", Some(t.name()), None),
        Event::ToolResult(t, ok) => ("bridge_result_correlated", Some(t.name()), Some(ok)),
        Event::Continuation => ("continuation_validated", None, None),
        Event::Completed => ("end_turn_validated", None, None),
        Event::CancelSignal => ("cancel_signal", None, None),
        Event::CleanupClosed => ("session_closed", None, None),
        Event::CleanupUnconfirmed => ("session_unconfirmed", None, None),
        Event::PoolClosed => ("pool_closed", None, None),
        Event::PoolUnconfirmed => ("pool_unconfirmed", None, None),
        Event::TurnFailed => ("turn_failed", None, None),
        Event::Invocation(..) | Event::ReadSnapshot(..) => {
            unreachable!("handled metadata variants")
        }
    };
    format!(
        "native_observer {}\n",
        serde_json::json!({
            "sequence":sequence,"event":kind,"tool":tool,"ok":ok
        })
    )
}
/// Run the existing future with a bounded async side channel; writer failure never grants success evidence.
/// Chạy future hiện có với side channel async bounded; lỗi writer không cấp evidence thành công.
pub(crate) async fn observe<F, W>(future: F, writer: &mut W) -> (F::Output, bool)
where
    F: std::future::Future,
    W: AsyncWrite + Unpin,
{
    let (sender, mut receiver) = mpsc::channel(MAX_EVENTS);
    let incomplete = Arc::new(AtomicBool::new(false));
    let failed = incomplete.clone();
    let state = State {
        sender,
        count: Arc::new(AtomicUsize::new(0)),
        incomplete: incomplete.clone(),
        monitor: None,
    };
    let (done, mut finished) = tokio::sync::oneshot::channel();
    let run = async {
        let result = ACTIVE.scope(state, future).await;
        let _ = done.send(());
        result
    };
    let drain = async {
        let mut sequence = 0;
        let mut ended = false;
        loop {
            let event = if ended {
                receiver.try_recv().ok()
            } else {
                tokio::select! { biased;
                    event=receiver.recv()=>event,
                    _=&mut finished=>{ended=true;receiver.try_recv().ok()}
                }
            };
            let Some(event) = event else { break };
            sequence += 1;
            if failed.load(Ordering::Relaxed) {
                continue;
            }
            let line = frame(sequence, event);
            let write = async {
                writer.write_all(line.as_bytes()).await?;
                writer.flush().await
            };
            if !matches!(
                tokio::time::timeout(Duration::from_secs(1), write).await,
                Ok(Ok(()))
            ) {
                failed.store(true, Ordering::Relaxed);
            }
        }
    };
    let (output, ()) = tokio::join!(run, drain);
    (output, !incomplete.load(Ordering::Relaxed))
}

/// Observe trusted native events without serializing payloads or using model output as evidence.
/// Quan sát event native tin cậy, không serialize payload hoặc dùng output model làm evidence.
pub(crate) async fn monitor<F: std::future::Future>(
    future: F,
    monitor: Arc<dyn Fn(&Event) + Send + Sync>,
) -> (F::Output, bool) {
    let parent = capture();
    let monitor = Arc::new(move |e: &Event| {
        if let Some(parent) = &parent {
            parent.emit(e.clone());
        }
        monitor(e);
    });
    let (sender, mut receiver) = mpsc::channel(MAX_EVENTS);
    let incomplete = Arc::new(AtomicBool::new(false));
    let state = State {
        sender,
        count: Arc::new(AtomicUsize::new(0)),
        incomplete: incomplete.clone(),
        monitor: Some(monitor),
    };
    let (done, mut finished) = tokio::sync::oneshot::channel();
    let run = async {
        let output = ACTIVE.scope(state, future).await;
        let _ = done.send(());
        output
    };
    let drain = async {
        loop {
            tokio::select! {
                _ = &mut finished => break,
                event = receiver.recv() => if event.is_none() { break; }
            }
        }
    };
    let (output, ()) = tokio::join!(run, drain);
    (output, !incomplete.load(Ordering::Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A retained invocation sender must not hang the observer after owner cleanup.
    /// Sender invocation còn giữ không được treo observer sau cleanup owner.
    #[tokio::test]
    async fn native_n6_observer_retained_sender() {
        let mut output = Vec::new();
        let (sender, complete) = tokio::time::timeout(
            Duration::from_secs(2),
            observe(
                async {
                    let state = capture().unwrap();
                    let cloned = state.clone();
                    tokio::spawn(async move {
                        cloned.emit(Event::Invocation(1, "receipt_returned"));
                    })
                    .await
                    .unwrap();
                    state
                },
                &mut output,
            ),
        )
        .await
        .unwrap();
        assert!(complete);
        assert!(
            String::from_utf8(output)
                .unwrap()
                .contains("receipt_returned")
        );
        drop(sender);
    }

    /// An unobserved task emits nothing and overflow is explicitly incomplete.
    /// Task không observe không phát gì và overflow được báo thiếu evidence tường minh.
    #[tokio::test]
    async fn native_n6_observer_bounds_and_redaction() {
        emit(Event::TextDelta);
        let mut output = Vec::new();
        let (_, complete) = observe(
            async {
                emit(Event::Request);
                emit(Event::ToolStart(ReadTool::FileRead));
                emit(Event::ToolResult(ReadTool::FileRead, true));
                emit(Event::Continuation);
                emit(Event::TextDelta);
                emit(Event::Completed);
                emit(Event::CleanupClosed);
            },
            &mut output,
        )
        .await;
        assert!(complete);
        let text = String::from_utf8(output).unwrap();
        assert_eq!(text.lines().count(), 7);
        for (i, line) in text.lines().enumerate() {
            let value: serde_json::Value =
                serde_json::from_str(line.strip_prefix("native_observer ").unwrap()).unwrap();
            assert_eq!(value["sequence"], i + 1);
            assert!(value.get("payload").is_none());
        }
        assert!(
            text.find("bridge_call_authorized").unwrap()
                < text.find("bridge_result_correlated").unwrap()
        );
        assert!(!text.contains("KEY_SENTINEL"));
        let (_, complete) = observe(
            async {
                for _ in 0..MAX_EVENTS + 1 {
                    emit(Event::TextDelta);
                }
            },
            &mut Vec::new(),
        )
        .await;
        assert!(!complete);
        let (mut writer, reader) = tokio::io::duplex(64);
        drop(reader);
        let (primary, complete) = observe(
            async {
                emit(Event::CleanupUnconfirmed);
                "primary_preserved"
            },
            &mut writer,
        )
        .await;
        assert_eq!(primary, "primary_preserved");
        assert!(!complete, "sink failure must not certify complete evidence");
    }
}
