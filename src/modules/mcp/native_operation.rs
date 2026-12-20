//! Host-only native invocation cancellation and quiescence receipts; never model arguments.
//! Cancellation invocation native và receipt quiescence chỉ host; không là argument model.

use std::sync::{Arc, Mutex};
use tokio::sync::Notify;

/// Receipts describe completion, never rollback or network state.
/// Receipt mô tả completion, không rollback hoặc trạng thái network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Receipt {
    NotAdmitted,
    Returned,
    CooperativelyStopped,
}
/// One endpoint has at most one registered invocation; identity is its host RPC counter.
/// Một endpoint có tối đa một invocation đăng ký; identity là counter RPC host.
#[derive(Default)]
pub(crate) struct Operations {
    current: Mutex<Option<Arc<Invocation>>>,
}
/// Cancellation and publication share a short synchronous gate, never held over await.
/// Cancellation và publication dùng gate đồng bộ ngắn, không giữ qua await.
pub(crate) struct Invocation {
    id: u64,
    state: Mutex<State>,
    changed: Notify,
    observer: Option<crate::modules::agent::observer::State>,
    #[cfg(test)]
    hold_until_cancel: bool,
    #[cfg(test)]
    pub(crate) publication: Mutex<
        Option<(
            tokio::sync::oneshot::Sender<()>,
            tokio::sync::oneshot::Receiver<()>,
        )>,
    >,
}
#[derive(Default)]
struct State {
    cancelled: bool,
    admitted: bool,
    stopped: bool,
    receipt: Option<Receipt>,
}
tokio::task_local! { static CURRENT: Arc<Invocation>; }
#[cfg(test)]
tokio::task_local! { pub(crate) static TEST_HOLD_ON_CANCEL: bool; }
impl Operations {
    /// Register before writing the request; an unfinished invocation cannot be replaced.
    /// Đăng ký trước ghi request; không thay thế invocation chưa kết thúc.
    pub(crate) fn register(&self, id: u64) -> Result<Arc<Invocation>, ()> {
        let mut current = self.current.lock().map_err(|_| ())?;
        if current.as_ref().is_some_and(|op| op.receipt().is_none()) {
            return Err(());
        }
        let op = Arc::new(Invocation {
            id,
            state: Mutex::new(State::default()),
            changed: Notify::new(),
            observer: crate::modules::agent::observer::capture(),
            #[cfg(test)]
            hold_until_cancel: TEST_HOLD_ON_CANCEL.try_with(|v| *v).unwrap_or(false),
            #[cfg(test)]
            publication: Mutex::new(None),
        });
        *current = Some(op.clone());
        Ok(op)
    }
    /// Resolve only the invocation registered on this endpoint with the exact RPC ID.
    /// Chỉ resolve invocation đăng ký trên endpoint này có RPC ID chính xác.
    pub(crate) fn get(&self, id: u64) -> Option<Arc<Invocation>> {
        self.current
            .lock()
            .ok()?
            .as_ref()
            .filter(|op| op.id == id)
            .cloned()
    }
}
impl Invocation {
    /// Emit only invocation-scoped trusted phase metadata without wire IDs or payloads.
    /// Chỉ phát metadata phase tin cậy theo invocation, không wire ID hoặc payload.
    pub(crate) fn observe(&self, phase: &'static str) {
        if let Some(observer) = &self.observer {
            observer.emit(crate::modules::agent::observer::Event::Invocation(
                self.id, phase,
            ));
        }
    }
    /// Serialize cancellation with publication; revocation completes before this returns.
    /// Serialize cancel với publication; revocation hoàn thành trước khi trả.
    pub(crate) fn cancel(&self, revoke: impl FnOnce()) {
        if let Ok(mut state) = self.state.lock() {
            state.cancelled = true;
            revoke();
            self.observe("invocation_revoked");
            self.changed.notify_waiters();
        }
    }
    /// Enter production once or issue not-admitted evidence before any dispatcher execution.
    /// Vào production một lần hoặc cấp evidence chưa admit trước mọi dispatch.
    pub(crate) async fn execute<T>(
        &self,
        future: impl std::future::Future<Output = T>,
    ) -> Option<T> {
        {
            let mut s = self.state.lock().ok()?;
            if s.cancelled {
                s.receipt = Some(Receipt::NotAdmitted);
                self.observe("receipt_not_admitted");
                self.changed.notify_waiters();
                return None;
            }
            s.admitted = true;
        }
        let value = future.await;
        if let Ok(mut s) = self.state.lock() {
            s.receipt = Some(if s.stopped {
                Receipt::CooperativelyStopped
            } else {
                Receipt::Returned
            });
            self.observe(if s.stopped {
                "receipt_stopped"
            } else {
                "receipt_returned"
            });
            self.changed.notify_waiters();
        }
        Some(value)
    }
    /// Inspect exact invocation completion evidence without accepting a transport inference.
    /// Xem evidence completion đúng invocation không suy từ transport.
    pub(crate) fn receipt(&self) -> Option<Receipt> {
        self.state.lock().ok()?.receipt
    }
    /// Observe cancellation for native boundary barriers without polling or sleeping.
    /// Quan sát cancel cho barrier boundary native không polling hoặc sleep.
    #[cfg(test)]
    async fn cancelled(&self) {
        loop {
            let notified = self.changed.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.state.lock().map_or(true, |s| s.cancelled) {
                return;
            }
            notified.await;
        }
    }
    /// Await a matching completion without detached waiter tasks or missed wakeups.
    /// Chờ completion khớp không task waiter tách rời hoặc mất wakeup.
    pub(crate) async fn finished(&self) -> Receipt {
        loop {
            let notified = self.changed.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if let Some(receipt) = self.receipt() {
                return receipt;
            }
            notified.await;
        }
    }
    /// Scope cancellation to one native dispatch task; ACP/ordinary callers have no context.
    /// Giới hạn cancel vào một task dispatch native; caller ACP/thường không có context.
    pub(crate) async fn scope<T>(
        self: Arc<Self>,
        future: impl std::future::Future<Output = T>,
    ) -> T {
        CURRENT.scope(self, future).await
    }
}
/// Check the cancellation gate after production registry admission and before domain execution.
/// Kiểm tra gate cancel sau admission registry production và trước thực thi domain.
pub(crate) fn tool_admitted() -> Result<(), ()> {
    CURRENT
        .try_with(|op| {
            let mut state = op.state.lock().map_err(|_| ())?;
            if state.cancelled {
                state.stopped = true;
                return Err(());
            }
            op.observe("dispatcher_admitted");
            Ok(())
        })
        .unwrap_or(Ok(()))
}
/// Record FileService snapshot metadata only from a bound native dispatcher invocation.
/// Ghi metadata snapshot FileService chỉ từ invocation dispatcher native đã bind.
pub(crate) fn read_snapshot(staged: bool, start: u32, end: u32, sha256: String) {
    let _ = CURRENT.try_with(|op| {
        if let Some(observer) = &op.observer {
            observer.emit(crate::modules::agent::observer::Event::ReadSnapshot(
                op.id, staged, start, end, sha256,
            ));
        }
    });
}

/// Cancellation between transport admission and tool dispatch closes both domain and publication gates.
/// Cancel giữa admission transport và dispatch tool đóng cả gate domain và publication.
#[cfg(test)]
#[tokio::test]
async fn native_n6_cancel_prevents_dispatch_admission() {
    let operations = Operations::default();
    let op = operations.register(1).unwrap();
    let scoped = op.clone();
    let receipt = op.clone();
    let value = op
        .execute(scoped.scope(async {
            receipt.cancel(|| {});
            assert!(tool_admitted().is_err());
            assert!(publication(|| panic!("publication after cancel")).is_err());
            7
        }))
        .await;
    assert_eq!(value, Some(7));
    assert_eq!(op.finished().await, Receipt::CooperativelyStopped);
}

/// Hold a harmless admitted read until explicit test release, then use the real cancellation checkpoint.
/// Giữ read vô hại đã admit tới release test tường minh, rồi dùng checkpoint cancel thật.
#[cfg(test)]
pub(crate) async fn read_barrier() -> Result<(), ()> {
    if let Ok(op) = CURRENT.try_with(Arc::clone) {
        if op.hold_until_cancel {
            op.cancelled().await;
            checkpoint()?;
        }
        let barrier = op.publication.lock().map_err(|_| ())?.take();
        if let Some((entered, release)) = barrier {
            let _ = entered.send(());
            release.await.map_err(|_| ())?;
            checkpoint()?;
        }
    }
    Ok(())
}

/// Return a fixed host-owned statement budget only inside native invocation scope.
/// Trả budget statement cố định do host sở hữu chỉ trong scope native.
pub(crate) fn statement_limit_ms() -> Option<u64> {
    CURRENT.try_with(|_| Some(1500)).unwrap_or(None)
}
/// Stop at a cooperative checkpoint only; no claim that outstanding I/O was killed.
/// Dừng tại checkpoint hợp tác; không claim I/O đang chờ đã bị kill.
pub(crate) fn checkpoint() -> Result<(), ()> {
    CURRENT
        .try_with(|op| {
            let mut s = op.state.lock().map_err(|_| ())?;
            if s.cancelled {
                s.stopped = true;
                Err(())
            } else {
                Ok(())
            }
        })
        .unwrap_or(Ok(()))
}
/// Hold only a synchronous publication gate so cancellation cannot pass a check then mutate.
/// Chỉ giữ gate publication đồng bộ để cancel không lọt giữa check và mutate.
pub(crate) fn publication<T>(publish: impl FnOnce() -> T) -> Result<T, ()> {
    let op = CURRENT.try_with(Arc::clone).ok();
    if let Some(op) = op {
        let mut s = op.state.lock().map_err(|_| ())?;
        if s.cancelled {
            s.stopped = true;
            return Err(());
        }
        Ok(publish())
    } else {
        Ok(publish())
    }
}
/// Pause only native test invocation immediately before the production publication gate.
/// Chỉ pause invocation native test ngay trước gate publication production.
#[cfg(test)]
pub(crate) async fn publication_barrier() {
    let op = CURRENT.try_with(Arc::clone).ok();
    if let Some(op) = op {
        let barrier = op.publication.lock().ok().and_then(|mut b| b.take());
        if let Some((entered, release)) = barrier {
            let _ = entered.send(());
            tokio::select! {biased;_=op.cancelled()=>{},_=release=>{}}
        }
    }
}
