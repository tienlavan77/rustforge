//! Offline scripted native contract tests; no HTTP, secret, subprocess or production tool dispatch.
//! Test contract native scripted offline; không HTTP, secret, subprocess hoặc dispatch tool production.

use super::contract::*;
use std::collections::VecDeque;

/// A literal scripted fake provider, intentionally available only in tests.
/// Provider giả scripted literal, chỉ tồn tại trong tests.
struct FakeProvider(VecDeque<Vec<ProviderEvent>>);
/// One bounded fake request stream carrying host correlation and cancellation.
/// Stream request giả bounded mang correlation host và cancellation.
struct FakeStream {
    correlation: Correlation,
    events: VecDeque<ProviderEvent>,
    cancel: Cancellation,
}
impl NativeProvider for FakeProvider {
    type Stream = FakeStream;
    type Input = ();
    /// Open a pre-scripted request without reading configuration or credentials.
    /// Mở request scripted sẵn không đọc cấu hình hoặc credential.
    async fn open(
        &mut self,
        request: NativeRequest,
        _: (),
        cancel: Cancellation,
    ) -> Result<FakeStream, NativeError> {
        assert_eq!(request.backend, NativeBackend::Anthropic);
        Ok(FakeStream {
            correlation: request.correlation,
            events: self.0.pop_front().ok_or(NativeError::Provider)?.into(),
            cancel,
        })
    }
}
impl NativeEventStream for FakeStream {
    /// Return a single bounded event, stopping immediately on cancellation.
    /// Trả một event bounded, dừng ngay khi cancellation.
    async fn next(&mut self) -> Result<Option<Envelope>, NativeError> {
        if self.cancel.is_cancelled() {
            return Err(NativeError::Cancelled);
        }
        Ok(self.events.pop_front().map(|event| Envelope {
            correlation: self.correlation,
            event,
        }))
    }
}

/// Construct already-authorized fixture binding; it is not production authorization evidence.
/// Tạo binding fixture đã authorize; không phải evidence authorization production.
fn integrated() -> ToolBoundary {
    ToolBoundary::ForgeRust(
        HostContext::authorized(
            1,
            10,
            true,
            &[
                ReadTool::FileRead,
                ReadTool::CodeRead,
                ReadTool::CodeSearch,
                ReadTool::CodeGrep,
            ],
        )
        .unwrap(),
    )
}
/// Begin a new fixture session with explicit limits.
/// Mở session fixture mới với limits rõ ràng.
fn session(boundary: ToolBoundary, limits: Limits) -> (NativeSession, NativeRequest) {
    let mut s = NativeSession::new(boundary, limits).unwrap();
    let r = s.begin_turn().unwrap();
    (s, r)
}
/// Create complete arguments through the validation boundary.
/// Tạo arguments hoàn chỉnh qua boundary validation.
fn args(bytes: &[u8]) -> ToolArguments {
    ToolArguments::complete(bytes, Limits::default()).unwrap()
}
/// Build a literal provider call without a host dispatch capability.
/// Tạo call provider literal không có capability dispatch host.
fn call(id: &str) -> ProviderEvent {
    ProviderEvent::ToolCall {
        provider_id: id.into(),
        tool: ReadTool::FileRead,
        arguments: args(br#"{"path":"a.rs"}"#),
    }
}
/// Submit an event using only the request's existing correlation.
/// Gửi event chỉ bằng correlation hiện có của request.
fn accept(
    s: &mut NativeSession,
    r: &NativeRequest,
    event: ProviderEvent,
) -> Result<Effect, NativeError> {
    s.accept(Envelope {
        correlation: r.correlation,
        event,
    })
}

/// Verify delta → call → host result → next request → end_turn without any production MCP call.
/// Kiểm tra delta → call → result host → request kế → end_turn không gọi MCP production.
#[tokio::test]
async fn native_contract_scripted_turn() {
    let (mut s, r) = session(integrated(), Limits::default());
    let mut fake = FakeProvider(
        vec![
            vec![
                ProviderEvent::TextDelta("before".into()),
                call("provider-1"),
                ProviderEvent::Stop(StopReason::ToolUse),
            ],
            vec![
                ProviderEvent::TextDelta("after".into()),
                ProviderEvent::Stop(StopReason::EndTurn),
            ],
        ]
        .into(),
    );
    let cancel = Cancellation::default();
    let mut stream = fake.open(r.clone(), (), cancel.clone()).await.unwrap();
    assert_eq!(
        s.accept(stream.next().await.unwrap().unwrap()),
        Ok(Effect::TextAccepted)
    );
    assert_eq!(s.state(), TurnState::Active);
    assert!(s.begin_turn().is_err());
    assert_eq!(
        s.accept(stream.next().await.unwrap().unwrap()),
        Ok(Effect::ToolPending)
    );
    assert_eq!(
        s.accept(stream.next().await.unwrap().unwrap()),
        Ok(Effect::Waiting)
    );
    assert!(s.continue_turn().is_err());
    let ticket = s.tickets()[0];
    s.tool_result(ticket, b"bounded result").unwrap();
    assert_eq!(
        s.tool_result(ticket, b"duplicate"),
        Err(NativeError::Correlation)
    );
    let next = s.continue_turn().unwrap();
    assert_ne!(next.correlation, r.correlation);
    assert_eq!(
        accept(&mut s, &r, ProviderEvent::TextDelta("late".into())),
        Err(NativeError::Correlation)
    );
    let mut stream = fake.open(next, (), cancel).await.unwrap();
    assert_eq!(
        s.accept(stream.next().await.unwrap().unwrap()),
        Ok(Effect::TextAccepted)
    );
    assert_eq!(
        s.accept(stream.next().await.unwrap().unwrap()),
        Ok(Effect::Completed)
    );
    assert_eq!(s.state(), TurnState::Completed);
    assert!(stream.next().await.unwrap().is_none());
}

/// Reject absent/unready binding, missing catalog and tools in text-only or disallowed catalogs.
/// Chặn binding thiếu/chưa ready, catalog thiếu và tool trong text-only hoặc catalog không cho phép.
#[test]
fn native_contract_binding_and_catalog() {
    for (actor, project, ready, catalog) in [
        (0, 10, true, vec![ReadTool::FileRead]),
        (1, 0, true, vec![ReadTool::FileRead]),
        (1, 10, false, vec![ReadTool::FileRead]),
        (1, 10, true, vec![]),
        (1, 10, true, vec![ReadTool::FileRead, ReadTool::FileRead]),
    ] {
        assert!(matches!(
            HostContext::authorized(actor, project, ready, &catalog),
            Err(NativeError::Permission)
        ));
    }
    let (mut s, r) = session(ToolBoundary::DirectTextOnly, Limits::default());
    assert_eq!(accept(&mut s, &r, call("x")), Err(NativeError::Permission));
    let context = HostContext::authorized(1, 10, true, &[ReadTool::CodeRead]).unwrap();
    let (mut s, r) = session(ToolBoundary::ForgeRust(context), Limits::default());
    assert_eq!(accept(&mut s, &r, call("x")), Err(NativeError::Permission));
}

/// Refuse wrong session/turn/request and single-use tool-ticket replay.
/// Chặn sai session/turn/request và replay ticket tool dùng một lần.
#[test]
fn native_contract_correlation_and_replay() {
    let (mut s, r) = session(integrated(), Limits::default());
    let (_, other) = session(integrated(), Limits::default());
    assert_eq!(
        accept(&mut s, &other, call("x")),
        Err(NativeError::Correlation)
    );
    assert_eq!(s.state(), TurnState::Active);
    accept(&mut s, &r, call("x")).unwrap();
    assert_eq!(accept(&mut s, &r, call("x")), Err(NativeError::Correlation));
    let ticket = s.tickets()[0];
    assert_eq!(
        s.tool_result(ticket, b"early"),
        Err(NativeError::Correlation)
    );
    accept(&mut s, &r, ProviderEvent::Stop(StopReason::ToolUse)).unwrap();
    let mut wrong = ticket;
    wrong.correlation = other.correlation;
    assert_eq!(
        s.tool_result(wrong, b"wrong"),
        Err(NativeError::Correlation)
    );
    s.tool_result(ticket, b"ok").unwrap();
    let next = s.continue_turn().unwrap();
    assert_eq!(
        accept(&mut s, &next, call("x")),
        Err(NativeError::Correlation)
    );
    accept(&mut s, &next, ProviderEvent::Stop(StopReason::EndTurn)).unwrap();
    let turn2 = s.begin_turn().unwrap();
    assert_eq!(
        accept(&mut s, &next, ProviderEvent::TextDelta("old turn".into())),
        Err(NativeError::Correlation)
    );
    assert_eq!(accept(&mut s, &turn2, call("x")), Ok(Effect::ToolPending));
}

/// Never complete with pending tools, missing completion or unsupported stops.
/// Không hoàn thành khi còn pending tool, thiếu completion hoặc stop chưa hỗ trợ.
#[test]
fn native_contract_stops_and_eof() {
    for stop in [
        ProviderEvent::Eof,
        ProviderEvent::Stop(StopReason::Unsupported),
        ProviderEvent::Stop(StopReason::ToolUse),
    ] {
        let (mut s, r) = session(integrated(), Limits::default());
        assert_eq!(accept(&mut s, &r, stop), Err(NativeError::Protocol));
        assert_eq!(s.state(), TurnState::Failed);
        assert_eq!(
            accept(&mut s, &r, ProviderEvent::Stop(StopReason::EndTurn)),
            Ok(Effect::Ignored)
        );
    }
    let (mut s, r) = session(integrated(), Limits::default());
    accept(&mut s, &r, call("pending")).unwrap();
    assert_eq!(
        accept(&mut s, &r, ProviderEvent::Stop(StopReason::EndTurn)),
        Err(NativeError::Protocol)
    );
    assert_eq!(s.state(), TurnState::Failed);
}

/// Cancel/timeout remain terminal despite late events, result replay or repeated cancellation.
/// Cancel/timeout giữ terminal dù event muộn, replay result hoặc cancel lặp.
#[tokio::test]
async fn native_contract_cancel_timeout_and_failure() {
    for state in [TurnState::Cancelled, TurnState::TimedOut, TurnState::Failed] {
        let (mut s, r) = session(integrated(), Limits::default());
        accept(&mut s, &r, call("pending")).unwrap();
        let ticket = s.tickets()[0];
        match state {
            TurnState::Cancelled => s.cancel(),
            TurnState::TimedOut => s.time_out(),
            _ => {
                accept(&mut s, &r, ProviderEvent::Failure(NativeError::Transport)).unwrap();
            }
        }
        s.cancel();
        s.time_out();
        assert_eq!(s.state(), state);
        assert_eq!(
            accept(&mut s, &r, ProviderEvent::Stop(StopReason::EndTurn)),
            Ok(Effect::Ignored)
        );
        assert!(s.tool_result(ticket, b"late").is_err());
        assert!(s.tickets().is_empty());
    }
    let (_, r) = session(ToolBoundary::DirectTextOnly, Limits::default());
    let token = Cancellation::default();
    let mut fake = FakeProvider(vec![vec![ProviderEvent::TextDelta("text".into())]].into());
    let mut stream = fake.open(r, (), token.clone()).await.unwrap();
    token.cancel();
    token.cancel();
    assert!(matches!(stream.next().await, Err(NativeError::Cancelled)));
}

/// Reject incomplete JSON, scope overrides and payloads before retaining raw bytes.
/// Chặn JSON chưa hoàn chỉnh, override scope và payload trước giữ bytes thô.
#[test]
fn native_contract_complete_arguments_and_redaction() {
    for data in [br#"{"path":"x""#.as_slice(), b"[]", b"null", b"{} trailing"] {
        assert!(matches!(
            ToolArguments::complete(data, Limits::default()),
            Err(NativeError::Protocol)
        ));
    }
    for key in [
        "actor",
        "actor_id",
        "project",
        "project_id",
        "profile",
        "server",
        "token",
        "endpoint",
        "transaction_id",
        "workspace_id",
        "root_path",
        "approval",
    ] {
        let data = format!(r#"{{"{key}":"SECRET_SENTINEL"}}"#);
        assert!(matches!(
            ToolArguments::complete(data.as_bytes(), Limits::default()),
            Err(NativeError::Permission)
        ));
    }
    let event = ProviderEvent::TextDelta("SECRET_SENTINEL".into());
    let arguments = args(br#"{"path":"SECRET_SENTINEL"}"#);
    let diagnostic = format!("{event:?} {arguments:?}");
    assert!(!diagnostic.contains("SECRET_SENTINEL"));
    for error in [
        NativeError::Config,
        NativeError::Credential,
        NativeError::Protocol,
        NativeError::Correlation,
        NativeError::Limit,
        NativeError::Tool,
        NativeError::Permission,
        NativeError::Provider,
        NativeError::Transport,
        NativeError::Timeout,
        NativeError::Cancelled,
    ] {
        assert!(!format!("{error:?} {error}").contains("SECRET_SENTINEL"));
    }
}

/// Exercise exact default event, turn byte, event count and pending-call boundaries.
/// Kiểm tra đúng biên mặc định event, byte toàn turn, số event và pending call.
#[test]
fn native_contract_default_limits() {
    let limits = Limits::default();
    for size in [limits.event_bytes - 1, limits.event_bytes] {
        let (mut s, r) = session(ToolBoundary::DirectTextOnly, limits);
        assert_eq!(
            accept(&mut s, &r, ProviderEvent::TextDelta("x".repeat(size))),
            Ok(Effect::TextAccepted)
        );
    }
    let (mut s, r) = session(ToolBoundary::DirectTextOnly, limits);
    assert_eq!(
        accept(
            &mut s,
            &r,
            ProviderEvent::TextDelta("x".repeat(limits.event_bytes + 1))
        ),
        Err(NativeError::Limit)
    );
    let (mut s, r) = session(ToolBoundary::DirectTextOnly, limits);
    for _ in 0..limits.turn_bytes / limits.event_bytes {
        accept(
            &mut s,
            &r,
            ProviderEvent::TextDelta("x".repeat(limits.event_bytes)),
        )
        .unwrap();
    }
    assert_eq!(
        accept(&mut s, &r, ProviderEvent::TextDelta("x".into())),
        Err(NativeError::Limit)
    );
    let (mut s, r) = session(ToolBoundary::DirectTextOnly, limits);
    for _ in 0..limits.turn_events {
        accept(&mut s, &r, ProviderEvent::TextDelta(String::new())).unwrap();
    }
    assert_eq!(
        accept(&mut s, &r, ProviderEvent::TextDelta(String::new())),
        Err(NativeError::Limit)
    );
    let (mut s, r) = session(integrated(), limits);
    for i in 0..limits.pending_calls {
        accept(&mut s, &r, call(&i.to_string())).unwrap();
    }
    assert_eq!(accept(&mut s, &r, call("over")), Err(NativeError::Limit));
    assert_eq!(s.tickets().len(), limits.pending_calls);
    let exact = format!(r#"{{"x":"{}"}}"#, "x".repeat(limits.event_bytes - 8));
    assert_eq!(exact.len(), limits.event_bytes);
    assert!(ToolArguments::complete(exact.as_bytes(), limits).is_ok());
    assert!(matches!(
        ToolArguments::complete("x".repeat(limits.event_bytes + 1).as_bytes(), limits),
        Err(NativeError::Limit)
    ));
}

/// Bound host results as well as provider events and refuse invalid configuration.
/// Bound result host cùng event provider và từ chối cấu hình lỗi.
#[test]
fn native_contract_result_budget_and_config() {
    let limits = Limits {
        event_bytes: 32,
        turn_bytes: 64,
        turn_events: 16,
        pending_calls: 1,
    };
    let (mut s, r) = session(integrated(), limits);
    accept(&mut s, &r, call("x")).unwrap();
    accept(&mut s, &r, ProviderEvent::Stop(StopReason::ToolUse)).unwrap();
    assert_eq!(
        s.tool_result(s.tickets()[0], &[0; 33]),
        Err(NativeError::Limit)
    );
    assert_eq!(s.state(), TurnState::Failed);
    assert!(
        NativeSession::new(
            ToolBoundary::DirectTextOnly,
            Limits {
                event_bytes: 0,
                ..limits
            }
        )
        .is_err()
    );
}
