//! Bounded native Anthropic turn orchestration, output backpressure and owned cleanup.
//! Điều phối turn Anthropic native bounded, backpressure output và cleanup tài nguyên sở hữu.

use super::{
    anthropic::{AnthropicStream, ContentBlock, MessagesRequest},
    bridge::NativeBridge,
    contract::{
        Cancellation, Effect, Envelope, Limits, NativeError, NativeEventStream, NativeProvider,
        NativeSession, ProviderEvent, ToolBoundary,
    },
};
use std::time::Duration;
use tokio::{
    sync::mpsc::Sender,
    time::{Instant, sleep_until},
};

/// Only a complete provider message may supply assistant projection for continuation.
/// Chỉ message provider hoàn chỉnh được cấp projection assistant cho continuation.
pub(crate) trait TurnStream: NativeEventStream {
    /// Validate message completion and return original block order without dispatch authority.
    /// Kiểm tra message hoàn chỉnh và trả thứ tự block gốc không cấp quyền dispatch.
    fn completed_projection(&self) -> Result<&[ContentBlock], NativeError>;
}
impl TurnStream for AnthropicStream {
    /// Reuse the production decoder terminal-frame guard.
    /// Tái sử dụng guard frame terminal của decoder production.
    fn completed_projection(&self) -> Result<&[ContentBlock], NativeError> {
        self.projection()
    }
}
/// Host quotas apply across all continuations, independently from per-request limits.
/// Quota host áp dụng qua mọi continuation, độc lập giới hạn từng request.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TurnBudget {
    pub requests: usize,
    pub invocations: usize,
    pub history_bytes: usize,
    pub result_bytes: usize,
    pub events: usize,
    pub event_bytes: usize,
    pub output_bytes: usize,
    pub timeout: Duration,
    pub cleanup_timeout: Duration,
}
impl Default for TurnBudget {
    /// Keep total history, tool results and output finite even across many requests.
    /// Giữ lịch sử tổng, result tool và output hữu hạn qua nhiều request.
    fn default() -> Self {
        Self {
            requests: 8,
            invocations: 32,
            history_bytes: 8 * 1_048_576,
            result_bytes: 1_048_576,
            events: 256,
            event_bytes: 1_048_576,
            output_bytes: 65536,
            timeout: Duration::from_secs(120),
            cleanup_timeout: Duration::from_secs(10),
        }
    }
}
/// Safe counters contain no prompt, tool payload or host/project identity.
/// Counter an toàn không chứa prompt, payload tool hoặc identity host/project.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Counters {
    pub requests: usize,
    pub invocations: usize,
    pub history_bytes: usize,
    pub result_bytes: usize,
    pub events: usize,
    pub event_bytes: usize,
    pub output_bytes: usize,
}
/// Terminal outcome is independent from whether session cleanup was confirmed.
/// Outcome terminal độc lập với việc cleanup phiên đã được xác nhận.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    Completed,
    Cancelled,
    TimedOut,
    OutputDisconnected,
    Failed(NativeError),
}
/// Session/task cleanup does not imply cancellation or rollback of detached domain I/O.
/// Cleanup phiên/task không có nghĩa cancel hoặc rollback I/O domain đã tách.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cleanup {
    RetainedForHost,
    Closed,
    Unconfirmed,
}
/// Terminal result preserves primary outcome and reports cleanup independently.
/// Kết quả terminal giữ outcome chính và báo cleanup độc lập.
#[derive(Debug)]
pub(crate) struct TurnReport {
    pub outcome: Outcome,
    pub cleanup: Cleanup,
    pub counters: Counters,
}
/// Exclusive turn owner: integrated staging survives success for the trusted host.
/// Owner turn độc quyền: staging integrated tồn tại sau success cho trusted host.
enum Owner {
    Text(NativeSession),
    Integrated(NativeBridge),
}
/// One runner owns its session and never spawns detached readers or tool tasks.
/// Một runner sở hữu phiên và không spawn reader hoặc task tool tách rời.
pub(crate) struct TurnRunner {
    owner: Owner,
    closed: bool,
}
/// Fail closed on host future drop while retaining join ownership in the runner.
/// Fail closed khi host drop future và giữ quyền sở hữu join trong runner.
struct ActiveTurn<'a> {
    runner: &'a mut TurnRunner,
    armed: bool,
}
impl Drop for ActiveTurn<'_> {
    /// Revoke staging synchronously; do not spawn an unowned cleanup task.
    /// Thu hồi staging đồng bộ; không spawn task cleanup vô chủ.
    fn drop(&mut self) {
        if self.armed {
            self.runner.closed = true;
            match &mut self.runner.owner {
                Owner::Text(s) => s.cancel(),
                Owner::Integrated(b) => b.revoke(),
            }
        }
    }
}
impl TurnRunner {
    /// Create a text-only session without project context or MCP discovery.
    /// Tạo phiên text-only không context project hoặc discovery MCP.
    pub(crate) fn text_only() -> Result<Self, NativeError> {
        Ok(Self {
            owner: Owner::Text(NativeSession::new(
                ToolBoundary::DirectTextOnly,
                Limits::default(),
            )?),
            closed: false,
        })
    }
    /// Transfer the already-authorized N3 bridge into exclusive runtime ownership.
    /// Chuyển bridge N3 đã cấp quyền vào quyền sở hữu runtime độc quyền.
    pub(crate) fn integrated(bridge: NativeBridge) -> Self {
        Self {
            owner: Owner::Integrated(bridge),
            closed: false,
        }
    }
    /// Close owned resources explicitly; never grant or invoke host commit authority.
    /// Đóng tài nguyên sở hữu tường minh; không cấp hoặc gọi quyền commit host.
    pub(crate) async fn close(&mut self) -> Result<(), NativeError> {
        self.closed = true;
        match &mut self.owner {
            Owner::Text(s) => {
                s.cancel();
                Ok(())
            }
            Owner::Integrated(b) => b.close().await,
        }
    }
    /// Run one turn with absolute deadlines and bounded output; retain staging only on success.
    /// Chạy một turn với deadline tuyệt đối và output bounded; chỉ giữ staging khi thành công.
    pub(crate) async fn run<P>(
        &mut self,
        provider: &mut P,
        prompt: &str,
        output: Sender<String>,
        cancel: Cancellation,
        budget: TurnBudget,
    ) -> TurnReport
    where
        P: NativeProvider<Input = MessagesRequest>,
        P::Stream: TurnStream,
    {
        let mut active = ActiveTurn {
            runner: self,
            armed: true,
        };
        let mut counters = Counters::default();
        let outcome = match active
            .runner
            .run_inner(provider, prompt, &output, &cancel, budget, &mut counters)
            .await
        {
            Ok(()) => Outcome::Completed,
            Err(outcome) => outcome,
        };
        let cleanup = if outcome == Outcome::Completed {
            Cleanup::RetainedForHost
        } else {
            match tokio::time::timeout(budget.cleanup_timeout, active.runner.close()).await {
                Ok(Ok(())) => Cleanup::Closed,
                _ => Cleanup::Unconfirmed,
            }
        };
        // A timed-out cleanup still revokes synchronously through ActiveTurn::drop.
        // Cleanup timeout vẫn thu hồi đồng bộ qua ActiveTurn::drop.
        active.armed = cleanup == Cleanup::Unconfirmed;
        TurnReport {
            outcome,
            cleanup,
            counters,
        }
    }
    /// Drive validated messages, reserve budgets before side effects and never retry operations.
    /// Điều khiển message hợp lệ, dành budget trước side effect và không retry operation.
    async fn run_inner<P>(
        &mut self,
        provider: &mut P,
        prompt: &str,
        output: &Sender<String>,
        cancel: &Cancellation,
        budget: TurnBudget,
        counters: &mut Counters,
    ) -> Result<(), Outcome>
    where
        P: NativeProvider<Input = MessagesRequest>,
        P::Stream: TurnStream,
    {
        if self.closed {
            return Err(Outcome::Failed(NativeError::Permission));
        }
        if budget.timeout.is_zero() || budget.cleanup_timeout.is_zero() {
            return Err(Outcome::Failed(NativeError::Config));
        }
        let deadline = Instant::now()
            .checked_add(budget.timeout)
            .ok_or(Outcome::Failed(NativeError::Config))?;
        ready(cancel, deadline, output)?;
        let (mut request, mut input) = match &mut self.owner {
            Owner::Text(s) => (
                s.begin_turn().map_err(failure)?,
                MessagesRequest::prompt(prompt, vec![]).map_err(failure)?,
            ),
            Owner::Integrated(b) => (
                b.begin_turn().map_err(failure)?,
                b.prompt(prompt).map_err(failure)?,
            ),
        };
        loop {
            ready(cancel, deadline, output)?;
            charge(&mut counters.requests, 1, budget.requests)?;
            let wire = input.wire_bytes(&request.boundary).map_err(failure)?;
            charge(&mut counters.history_bytes, wire, budget.history_bytes)?;
            super::observer::emit(super::observer::Event::Request);
            let mut stream = guard(
                provider.open(request.clone(), input.clone(), cancel.clone()),
                cancel,
                deadline,
                output,
            )
            .await?;
            let mut terminal = None;
            loop {
                let event = guard(stream.next(), cancel, deadline, output).await?;
                let Some(envelope) = event else {
                    break;
                };
                if terminal.is_some() {
                    return Err(failure(NativeError::Protocol));
                }
                charge(&mut counters.events, 1, budget.events)?;
                let (size, text) = match &envelope.event {
                    ProviderEvent::TextDelta(text) => (text.len(), Some(text.clone())),
                    ProviderEvent::ToolCall {
                        provider_id,
                        arguments,
                        ..
                    } => (
                        provider_id
                            .len()
                            .checked_add(
                                serde_json::to_vec(&arguments.value().map_err(failure)?)
                                    .map_err(|_| failure(NativeError::Protocol))?
                                    .len(),
                            )
                            .ok_or(failure(NativeError::Limit))?,
                        None,
                    ),
                    ProviderEvent::Failure(error) => return Err(failure(*error)),
                    _ => (0, None),
                };
                charge(&mut counters.event_bytes, size, budget.event_bytes)?;
                let effect = self.receive(envelope).map_err(failure)?;
                if let Some(text) = text {
                    if effect != Effect::TextAccepted {
                        return Err(failure(NativeError::Protocol));
                    }
                    super::acceptance::text(&text);
                    super::observer::emit(super::observer::Event::TextDelta);
                    charge(&mut counters.output_bytes, text.len(), budget.output_bytes)?;
                    guard(
                        async { output.send(text).await.map_err(|_| NativeError::Transport) },
                        cancel,
                        deadline,
                        output,
                    )
                    .await?;
                }
                match effect {
                    Effect::Completed => {
                        stream.completed_projection().map_err(failure)?;
                        super::acceptance::terminal();
                        super::observer::emit(super::observer::Event::Completed);
                        return Ok(());
                    }
                    Effect::Waiting => terminal = Some(effect),
                    Effect::Failed | Effect::Ignored => return Err(failure(NativeError::Protocol)),
                    _ => {}
                }
            }
            // Projection checks message_stop rather than trusting a stop label alone.
            // Projection kiểm tra message_stop thay vì chỉ tin nhãn stop.
            let projection = stream.completed_projection().map_err(failure)?.to_vec();
            drop(stream);
            if terminal == Some(Effect::Completed) {
                return Ok(());
            }
            if terminal != Some(Effect::Waiting) {
                return Err(failure(NativeError::Protocol));
            }
            ready(cancel, deadline, output)?;
            let Owner::Integrated(bridge) = &mut self.owner else {
                return Err(failure(NativeError::Permission));
            };
            let count = bridge.pending_count();
            if count == 0 || counters.requests >= budget.requests {
                return Err(failure(NativeError::Limit));
            }
            charge(&mut counters.invocations, count, budget.invocations)?;
            // Reserve worst-case escaped result bytes and projection overhead BEFORE any invocation.
            // Dành byte result escape xấu nhất và overhead projection TRƯỚC mọi invocation.
            let result_reserve = count
                .checked_mul(Limits::default().event_bytes)
                .ok_or(failure(NativeError::Limit))?;
            if counters
                .result_bytes
                .checked_add(result_reserve)
                .is_none_or(|n| n > budget.result_bytes)
            {
                return Err(failure(NativeError::Limit));
            }
            let projected = serde_json::to_vec(&projection)
                .map_err(|_| failure(NativeError::Protocol))?
                .len();
            let reserve = wire
                .checked_add(projected)
                .and_then(|n| result_reserve.checked_mul(6).and_then(|r| n.checked_add(r)))
                .and_then(|n| n.checked_add(4096))
                .ok_or(failure(NativeError::Limit))?;
            if reserve > 1_048_576
                || counters
                    .history_bytes
                    .checked_add(reserve)
                    .is_none_or(|n| n > budget.history_bytes)
            {
                return Err(failure(NativeError::Limit));
            }
            // Bridge owns cancellation-aware dispatch and connection cleanup.
            // Bridge sở hữu dispatch nhận cancel và cleanup connection.
            let results = tokio::select! { biased;
                _=output.closed()=>return Err(Outcome::OutputDisconnected),
                result=bridge.dispatch(cancel,deadline)=>result.map_err(failure)?,
            };
            let blocks = results
                .into_iter()
                .map(|r| r.into_block(&request))
                .collect::<Result<Vec<_>, _>>()
                .map_err(failure)?;
            for block in &blocks {
                let ContentBlock::ToolResult { content, .. } = block else {
                    return Err(failure(NativeError::Protocol));
                };
                charge(
                    &mut counters.result_bytes,
                    content.len(),
                    budget.result_bytes,
                )?;
            }
            ready(cancel, deadline, output)?;
            input = input.continuation(&projection, blocks).map_err(failure)?;
            super::observer::emit(super::observer::Event::Continuation);
            request = bridge.continue_turn().map_err(failure)?;
        }
    }
    /// Route every event through the same host state machine before exposing text.
    /// Đưa mọi event qua cùng state machine host trước xuất text.
    fn receive(&mut self, event: Envelope) -> Result<Effect, NativeError> {
        match &mut self.owner {
            Owner::Text(s) => s.accept(event),
            Owner::Integrated(b) => b.receive(event),
        }
    }
}
#[cfg(test)]
mod tests;

/// Checked counters reject quota overflow before changing state or starting side effects.
/// Counter checked từ chối vượt quota trước đổi state hoặc bắt đầu side effect.
fn charge(value: &mut usize, amount: usize, limit: usize) -> Result<(), Outcome> {
    let next = value
        .checked_add(amount)
        .ok_or(failure(NativeError::Limit))?;
    if next > limit {
        return Err(failure(NativeError::Limit));
    }
    *value = next;
    Ok(())
}
/// Prefer already-observed cancellation/deadline/disconnect before starting new work.
/// Ưu tiên cancel/deadline/disconnect đã quan sát trước bắt đầu việc mới.
fn ready(cancel: &Cancellation, deadline: Instant, output: &Sender<String>) -> Result<(), Outcome> {
    if cancel.is_cancelled() {
        return Err(Outcome::Cancelled);
    }
    if Instant::now() >= deadline {
        return Err(Outcome::TimedOut);
    }
    if output.is_closed() {
        return Err(Outcome::OutputDisconnected);
    }
    Ok(())
}
/// Race all provider/output waits against the same absolute turn lifetime.
/// Race mọi lần chờ provider/output với cùng lifetime turn tuyệt đối.
async fn guard<T>(
    future: impl std::future::Future<Output = Result<T, NativeError>>,
    cancel: &Cancellation,
    deadline: Instant,
    output: &Sender<String>,
) -> Result<T, Outcome> {
    ready(cancel, deadline, output)?;
    tokio::select! {biased;
        _=cancel.cancelled()=>Err(Outcome::Cancelled),
        _=sleep_until(deadline)=>Err(Outcome::TimedOut),
        _=output.closed()=>Err(Outcome::OutputDisconnected),
        result=future=>result.map_err(failure),
    }
}
/// Preserve finite primary failure categories without leaking upstream diagnostics.
/// Giữ nhóm lỗi chính hữu hạn không lộ diagnostic upstream.
fn failure(error: NativeError) -> Outcome {
    match error {
        NativeError::Cancelled => Outcome::Cancelled,
        NativeError::Timeout => Outcome::TimedOut,
        other => Outcome::Failed(other),
    }
}
