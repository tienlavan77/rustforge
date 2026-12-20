//! Deterministic N4 output and terminal race tests using host-correlated fake streams.
//! Test race output và terminal N4 xác định bằng stream giả có correlation host.

use super::super::contract::{Correlation, NativeRequest, StopReason};
use super::*;
use std::collections::VecDeque;
use tokio::sync::{mpsc, oneshot};

/// Fake provider keeps host request identity and never dispatches a tool.
/// Provider giả giữ identity request host và không dispatch tool.
struct Provider {
    complete_cancel: Option<Cancellation>,
    second: Option<oneshot::Sender<()>>,
    corrupt: bool,
    incomplete: bool,
}
/// Finite source emits two deltas, then one terminal; projection can simulate malformed completion.
/// Nguồn hữu hạn phát hai delta rồi một terminal; projection có thể giả lập completion lỗi.
struct Stream {
    request: Correlation,
    events: VecDeque<ProviderEvent>,
    complete_cancel: Option<Cancellation>,
    second: Option<oneshot::Sender<()>>,
    seen: usize,
    incomplete: bool,
}
impl NativeProvider for Provider {
    type Stream = Stream;
    type Input = MessagesRequest;
    /// Construct events only with the host-issued request correlation, unless testing rejection.
    /// Chỉ dựng event bằng correlation request host trừ khi test từ chối.
    async fn open(
        &mut self,
        request: NativeRequest,
        _input: MessagesRequest,
        _cancel: Cancellation,
    ) -> Result<Stream, NativeError> {
        let correlation = if self.corrupt {
            NativeSession::new(ToolBoundary::DirectTextOnly, Limits::default())?
                .begin_turn()?
                .correlation
        } else {
            request.correlation
        };
        Ok(Stream {
            request: correlation,
            events: VecDeque::from([
                ProviderEvent::TextDelta("one".into()),
                ProviderEvent::TextDelta("two".into()),
                ProviderEvent::Stop(StopReason::EndTurn),
            ]),
            complete_cancel: self.complete_cancel.take(),
            second: self.second.take(),
            seen: 0,
            incomplete: self.incomplete,
        })
    }
}
impl NativeEventStream for Stream {
    /// Signal the second delta as it is polled, avoiding timing guesses around backpressure.
    /// Báo delta thứ hai khi được poll, không đoán timing quanh backpressure.
    async fn next(&mut self) -> Result<Option<Envelope>, NativeError> {
        self.seen += 1;
        if self.seen == 2 {
            if let Some(signal) = self.second.take() {
                let _ = signal.send(());
            }
        }
        Ok(self.events.pop_front().map(|event| Envelope {
            correlation: self.request,
            event,
        }))
    }
}
impl TurnStream for Stream {
    /// Trigger late cancel only after the terminal event was admitted by the runtime.
    /// Chỉ kích cancel muộn sau khi event terminal đã được runtime nhận.
    fn completed_projection(&self) -> Result<&[ContentBlock], NativeError> {
        if self.incomplete {
            return Err(NativeError::Protocol);
        }
        if let Some(cancel) = &self.complete_cancel {
            cancel.cancel();
        }
        Ok(&[])
    }
}
/// Completed terminal remains immutable when cancellation arrives during final projection.
/// Terminal completed bất biến khi cancel đến trong projection cuối.
#[tokio::test]
async fn native_n4_text_completion_wins_late_cancel() {
    let cancel = Cancellation::default();
    let mut provider = Provider {
        complete_cancel: Some(cancel.clone()),
        second: None,
        corrupt: false,
        incomplete: false,
    };
    let (tx, mut rx) = mpsc::channel(2);
    let mut runner = TurnRunner::text_only().unwrap();
    let report = runner
        .run(
            &mut provider,
            "host prompt",
            tx,
            cancel.clone(),
            TurnBudget::default(),
        )
        .await;
    assert!(cancel.is_cancelled());
    assert_eq!(report.outcome, Outcome::Completed);
    assert_eq!(rx.recv().await.unwrap(), "one");
    assert_eq!(rx.recv().await.unwrap(), "two");
}
/// Cancel or disconnect while the second delta waits behind a full capacity-one output sink.
/// Cancel hoặc disconnect khi delta thứ hai chờ sau sink output capacity một đang đầy.
#[tokio::test]
async fn native_n4_cancel_backpressure_barrier() {
    for disconnect in [false, true] {
        let (signal, entered) = oneshot::channel();
        let cancel = Cancellation::default();
        let control = cancel.clone();
        let mut provider = Provider {
            complete_cancel: None,
            second: Some(signal),
            corrupt: false,
            incomplete: false,
        };
        let (tx, rx) = mpsc::channel(1);
        let mut runner = TurnRunner::text_only().unwrap();
        let controller = tokio::spawn(async move {
            entered.await.unwrap();
            assert_eq!(rx.len(), 1);
            if disconnect {
                drop(rx);
                None
            } else {
                control.cancel();
                Some(rx)
            }
        });
        let report = runner
            .run(
                &mut provider,
                "host prompt",
                tx,
                cancel,
                TurnBudget::default(),
            )
            .await;
        assert_eq!(
            report.outcome,
            if disconnect {
                Outcome::OutputDisconnected
            } else {
                Outcome::Cancelled
            }
        );
        assert_eq!(report.cleanup, Cleanup::Closed);
        let _ = controller.await.unwrap();
    }
}
/// Correlation failure emits no text; malformed terminal remains failure after partial output.
/// Sai correlation không xuất text; terminal lỗi vẫn failure sau partial output.
#[tokio::test]
async fn native_n4_text_rejects_correlation_and_incomplete_terminal() {
    for corrupt in [false, true] {
        let mut provider = Provider {
            complete_cancel: None,
            second: None,
            corrupt,
            incomplete: !corrupt,
        };
        let (tx, mut rx) = mpsc::channel(2);
        let mut runner = TurnRunner::text_only().unwrap();
        let report = runner
            .run(
                &mut provider,
                "prompt",
                tx,
                Cancellation::default(),
                TurnBudget::default(),
            )
            .await;
        assert_eq!(
            report.outcome,
            Outcome::Failed(if corrupt {
                NativeError::Correlation
            } else {
                NativeError::Protocol
            })
        );
        if corrupt {
            assert!(rx.recv().await.is_none());
        } else {
            assert_eq!(rx.recv().await.unwrap(), "one");
        }
    }
}
