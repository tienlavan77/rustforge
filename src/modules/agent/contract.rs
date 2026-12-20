//! Native Anthropic identity, bounded events and host-owned turn state; no wire or dispatch.
//! Identity, event bounded và state turn Anthropic native thuộc host; không wire hoặc dispatch.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use uuid::Uuid;

/// The only native provider planned for N1; never selects an executable or endpoint.
/// Provider native duy nhất của N1; không chọn executable hoặc endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NativeBackend {
    Anthropic,
}

/// Host-issued session identity; never deserialized from model payloads.
/// Identity session do host cấp; không deserialize từ payload model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SessionId(Uuid);
/// Host-issued turn identity, distinct from session and request identities.
/// Identity turn do host cấp, tách biệt session và request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TurnId(Uuid);
/// Host-issued request identity; renewed after each tool-result round.
/// Identity request do host cấp; cấp mới sau mỗi vòng tool result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RequestId(Uuid);
/// Host-issued tool identity; provider labels alone never authorize a result.
/// Identity tool do host cấp; nhãn provider riêng không cấp quyền result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ToolCallId(Uuid);

/// Immutable host correlation carried by every event and tool result.
/// Correlation host bất biến được gắn vào mọi event và tool result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Correlation {
    session: SessionId,
    turn: TurnId,
    request: RequestId,
}

/// Finite errors intentionally carry no provider text, endpoint, secret or payload.
/// Lỗi hữu hạn không mang text provider, endpoint, secret hoặc payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NativeError {
    Config,
    Credential,
    Protocol,
    Correlation,
    Limit,
    Tool,
    Permission,
    Provider,
    Transport,
    Timeout,
    Cancelled,
}

impl fmt::Display for NativeError {
    /// Emit a fixed safe diagnostic rather than untrusted upstream content.
    /// Xuất diagnostic cố định an toàn thay vì nội dung upstream không tin cậy.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Config => "native_config_invalid",
            Self::Credential => "native_credential_unavailable",
            Self::Protocol => "native_protocol_invalid",
            Self::Correlation => "native_correlation_invalid",
            Self::Limit => "native_limit_exceeded",
            Self::Tool => "native_tool_invalid",
            Self::Permission => "native_permission_denied",
            Self::Provider => "native_provider_failed",
            Self::Transport => "native_transport_failed",
            Self::Timeout => "native_timeout",
            Self::Cancelled => "native_cancelled",
        })
    }
}
impl std::error::Error for NativeError {}

/// Per-event and total-turn quotas; N2 must also bound HTTP/SSE before allocation.
/// Quota từng event và toàn turn; N2 còn phải bound HTTP/SSE trước cấp phát.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    pub event_bytes: usize,
    pub turn_bytes: usize,
    pub turn_events: usize,
    pub pending_calls: usize,
}
impl Default for Limits {
    /// Set byte/event and turn-wide budgets independently.
    /// Đặt budget byte/event và toàn turn độc lập.
    fn default() -> Self {
        Self {
            event_bytes: 65536,
            turn_bytes: 1048576,
            turn_events: 256,
            pending_calls: 8,
        }
    }
}

/// Read and staged tools selected by host profile; commit authority cannot be represented.
/// Tool đọc và staged do profile host chọn; không biểu diễn quyền commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ReadTool {
    FileRead,
    CodeRead,
    CodeSearch,
    CodeGrep,
    EditBegin,
    EditStatus,
    EditDiff,
    EditFile,
    WriteFile,
    DeleteFile,
    ApplyPatch,
}

impl ReadTool {
    /// Resolve only a compiled native tool, excluding commit authority.
    /// Chỉ resolve tool native đã compile, loại quyền commit.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        [
            Self::FileRead,
            Self::CodeRead,
            Self::CodeSearch,
            Self::CodeGrep,
            Self::EditBegin,
            Self::EditStatus,
            Self::EditDiff,
            Self::EditFile,
            Self::WriteFile,
            Self::DeleteFile,
            Self::ApplyPatch,
        ]
        .into_iter()
        .find(|t| t.name() == name)
    }
    /// Return only the fixed ForgeRust tool name.
    /// Trả riêng tên tool ForgeRust cố định.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::FileRead => "file_read",
            Self::CodeRead => "code_read",
            Self::CodeSearch => "code_search",
            Self::CodeGrep => "code_grep",
            Self::EditBegin => "edit_begin",
            Self::EditStatus => "edit_status",
            Self::EditDiff => "edit_diff",
            Self::EditFile => "edit_file",
            Self::WriteFile => "write_file",
            Self::DeleteFile => "delete_file",
            Self::ApplyPatch => "apply_patch",
        }
    }
}

/// Host-only authorization binding; production verification belongs to N3.
/// Binding authorization chỉ host cấp; xác minh production thuộc N3.
#[derive(Clone)]
pub(crate) struct HostContext {
    actor: u64,
    project: u64,
    catalog: BTreeSet<ReadTool>,
}
impl fmt::Debug for HostContext {
    /// Hide actor/project details while keeping diagnostics useful.
    /// Ẩn chi tiết actor/project và giữ diagnostic hữu ích.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("HostContext([redacted])")
    }
}
impl HostContext {
    /// Expose the authorized profile catalog without project/actor overrides.
    /// Xuất catalog profile đã cấp, không override project/actor.
    pub(crate) fn catalog(&self) -> &BTreeSet<ReadTool> {
        &self.catalog
    }

    /// Admit an already-authorized binding only with ready, nonempty ForgeRust catalog.
    /// Nhận binding đã authorize chỉ khi catalog ForgeRust sẵn sàng và không rỗng.
    pub(crate) fn authorized(
        actor: u64,
        project: u64,
        ready: bool,
        catalog: &[ReadTool],
    ) -> Result<Self, NativeError> {
        let unique: BTreeSet<_> = catalog.iter().copied().collect();
        if actor == 0
            || project == 0
            || !ready
            || unique.is_empty()
            || unique.len() != catalog.len()
        {
            return Err(NativeError::Permission);
        }
        Ok(Self {
            actor,
            project,
            catalog: unique,
        })
    }
}

/// Profile cannot silently downgrade an integrated session to text-only.
/// Profile không được âm thầm hạ session integrated thành text-only.
#[derive(Debug, Clone)]
pub(crate) enum ToolBoundary {
    DirectTextOnly,
    ForgeRust(HostContext),
}

/// Request built from host state, never by a model or a deserialized wire DTO.
/// Request tạo từ state host, không từ model hoặc wire DTO deserialize.
#[derive(Debug, Clone)]
pub(crate) struct NativeRequest {
    pub backend: NativeBackend,
    pub correlation: Correlation,
    pub boundary: ToolBoundary,
}

/// Complete object arguments only; safe Debug never prints raw values.
/// Chỉ nhận arguments object hoàn chỉnh; Debug an toàn không in giá trị thô.
pub(crate) struct ToolArguments(Vec<u8>);
impl fmt::Debug for ToolArguments {
    /// Redact the whole payload, including harmless-looking strings.
    /// Che toàn bộ payload kể cả chuỗi có vẻ vô hại.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ToolArguments([redacted])")
    }
}
impl ToolArguments {
    /// Decode already bounded arguments for production MCP schema validation.
    /// Decode argument đã bounded để schema MCP production kiểm tra.
    pub(crate) fn value(&self) -> Result<serde_json::Value, NativeError> {
        serde_json::from_slice(&self.0).map_err(|_| NativeError::Protocol)
    }

    /// Validate bounded complete JSON before storing bytes; reject host-scope overrides.
    /// Kiểm tra JSON hoàn chỉnh bounded trước lưu bytes; chặn override scope host.
    pub(crate) fn complete(bytes: &[u8], limits: Limits) -> Result<Self, NativeError> {
        if bytes.len() > limits.event_bytes {
            return Err(NativeError::Limit);
        }
        let value: serde_json::Value =
            serde_json::from_slice(bytes).map_err(|_| NativeError::Protocol)?;
        let object = value.as_object().ok_or(NativeError::Protocol)?;
        if [
            "session_id",
            "root",
            "credential",
            "api_key",
            "server_name",
            "filesystem_root",
            "turn_id",
            "request_id",
            "server_address",
            "server_token",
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
        ]
        .iter()
        .any(|key| object.contains_key(*key))
        {
            return Err(NativeError::Permission);
        }
        Ok(Self(bytes.to_vec()))
    }
}

/// Provider events are data only; host result/cancel are separate operations.
/// Event provider chỉ là dữ liệu; result/cancel host là thao tác riêng.
pub(crate) enum ProviderEvent {
    TextDelta(String),
    ToolCall {
        provider_id: String,
        tool: ReadTool,
        arguments: ToolArguments,
    },
    Stop(StopReason),
    Failure(NativeError),
    Eof,
}
impl fmt::Debug for ProviderEvent {
    /// Never print provider-controlled text, labels or arguments.
    /// Không in text, nhãn hoặc argument do provider kiểm soát.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ProviderEvent([redacted])")
    }
}
/// Wire-independent stop semantics; unknown stops fail closed.
/// Ngữ nghĩa stop độc lập wire; stop lạ bị chặn.
#[derive(Debug, Clone, Copy)]
pub(crate) enum StopReason {
    EndTurn,
    ToolUse,
    Unsupported,
}

/// Every provider event is scoped to one host-issued request.
/// Mọi event provider thuộc đúng một request do host cấp.
#[derive(Debug)]
pub(crate) struct Envelope {
    pub correlation: Correlation,
    pub event: ProviderEvent,
}

/// Terminal transitions are immutable; tool waiting is not completion.
/// Transition terminal bất biến; chờ tool không phải hoàn thành.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TurnState {
    Active,
    WaitingForTools,
    Completed,
    Failed,
    Cancelled,
    TimedOut,
}
impl TurnState {
    /// Identify states that no late event may mutate.
    /// Xác định state không event muộn nào được sửa.
    fn terminal(self) -> bool {
        matches!(
            self,
            Self::Completed | Self::Failed | Self::Cancelled | Self::TimedOut
        )
    }
}

/// Host correlation and call identity required to submit a single-use tool result.
/// Correlation host và identity call bắt buộc để gửi tool result dùng một lần.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ToolTicket {
    pub correlation: Correlation,
    pub call: ToolCallId,
}

/// Contract effects describe accepted data; they never dispatch a production tool.
/// Effect contract mô tả dữ liệu được nhận; không dispatch tool production.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Effect {
    TextAccepted,
    ToolPending,
    Waiting,
    Completed,
    Failed,
    Ignored,
}

/// One session owns at most one active turn; payloads are not retained by this state machine.
/// Một session sở hữu tối đa một turn active; state machine không giữ payload.
pub(crate) struct NativeSession {
    session: SessionId,
    boundary: ToolBoundary,
    limits: Limits,
    current: Option<Correlation>,
    state: TurnState,
    bytes: usize,
    events: usize,
    seen_calls: BTreeSet<String>,
    pending: BTreeMap<ToolCallId, Correlation>,
}
impl NativeSession {
    /// Create a host-bound session; no provider/context deserialization is available.
    /// Tạo session bind host; không có deserialize provider/context.
    pub(crate) fn new(boundary: ToolBoundary, limits: Limits) -> Result<Self, NativeError> {
        if limits.event_bytes == 0
            || limits.turn_bytes < limits.event_bytes
            || limits.turn_events == 0
            || limits.pending_calls == 0
        {
            return Err(NativeError::Config);
        }
        Ok(Self {
            session: SessionId(Uuid::new_v4()),
            boundary,
            limits,
            current: None,
            state: TurnState::Completed,
            bytes: 0,
            events: 0,
            seen_calls: BTreeSet::new(),
            pending: BTreeMap::new(),
        })
    }
    /// Begin a fresh turn only after the previous one is terminal.
    /// Chỉ mở turn mới sau khi turn trước terminal.
    pub(crate) fn begin_turn(&mut self) -> Result<NativeRequest, NativeError> {
        if self.current.is_some() && !self.state.terminal() {
            return Err(NativeError::Protocol);
        }
        self.current = Some(Correlation {
            session: self.session,
            turn: TurnId(Uuid::new_v4()),
            request: RequestId(Uuid::new_v4()),
        });
        self.state = TurnState::Active;
        self.bytes = 0;
        self.events = 0;
        self.pending.clear();
        self.seen_calls.clear();
        self.request()
    }
    /// Return a host-authored request without exposing mutable identity or context.
    /// Trả request host tạo mà không cho sửa identity hoặc context gốc.
    fn request(&self) -> Result<NativeRequest, NativeError> {
        Ok(NativeRequest {
            backend: NativeBackend::Anthropic,
            correlation: self.current.ok_or(NativeError::Protocol)?,
            boundary: self.boundary.clone(),
        })
    }
    /// Expose only lifecycle state, never stored tool payloads.
    /// Chỉ xuất state lifecycle, không payload tool đã lưu.
    pub(crate) fn state(&self) -> TurnState {
        self.state
    }
    /// Check scope before accepting data; terminal events are immutable no-ops.
    /// Kiểm tra scope trước nhận dữ liệu; event terminal là no-op bất biến.
    fn correlate(&self, correlation: Correlation) -> Result<(), NativeError> {
        if self.current != Some(correlation) {
            return Err(NativeError::Correlation);
        }
        Ok(())
    }
    /// Account each event/result before changing state or retaining a provider label.
    /// Tính quota mỗi event/result trước đổi state hoặc giữ nhãn provider.
    fn charge(&mut self, bytes: usize) -> Result<(), NativeError> {
        let total = self.bytes.checked_add(bytes).ok_or(NativeError::Limit)?;
        if bytes > self.limits.event_bytes
            || total > self.limits.turn_bytes
            || self.events >= self.limits.turn_events
        {
            self.state = TurnState::Failed;
            self.pending.clear();
            return Err(NativeError::Limit);
        }
        self.bytes = total;
        self.events += 1;
        Ok(())
    }
    /// Accept only complete, correlated events; never run tools or treat EOF as success.
    /// Chỉ nhận event hoàn chỉnh đúng correlation; không chạy tool hoặc coi EOF là success.
    pub(crate) fn accept(&mut self, envelope: Envelope) -> Result<Effect, NativeError> {
        if self.state.terminal() {
            return Ok(Effect::Ignored);
        }
        self.correlate(envelope.correlation)?;
        let bytes = match &envelope.event {
            ProviderEvent::TextDelta(s) => s.len(),
            ProviderEvent::ToolCall {
                provider_id,
                arguments,
                ..
            } => provider_id
                .len()
                .checked_add(arguments.0.len())
                .ok_or(NativeError::Limit)?,
            _ => 0,
        };
        self.charge(bytes)?;
        if self.state != TurnState::Active {
            return Err(NativeError::Protocol);
        }
        match envelope.event {
            ProviderEvent::TextDelta(_) => Ok(Effect::TextAccepted),
            ProviderEvent::ToolCall {
                provider_id, tool, ..
            } => {
                let ToolBoundary::ForgeRust(context) = &self.boundary else {
                    return Err(NativeError::Permission);
                };
                if !context.catalog.contains(&tool) {
                    return Err(NativeError::Permission);
                }
                if provider_id.is_empty()
                    || provider_id.len() > 256
                    || provider_id.chars().any(char::is_control)
                {
                    return Err(NativeError::Tool);
                }
                if self.seen_calls.contains(&provider_id) {
                    return Err(NativeError::Correlation);
                }
                if self.pending.len() >= self.limits.pending_calls {
                    return Err(NativeError::Limit);
                }
                self.seen_calls.insert(provider_id);
                self.pending
                    .insert(ToolCallId(Uuid::new_v4()), envelope.correlation);
                Ok(Effect::ToolPending)
            }
            ProviderEvent::Stop(StopReason::ToolUse) if !self.pending.is_empty() => {
                self.state = TurnState::WaitingForTools;
                Ok(Effect::Waiting)
            }
            ProviderEvent::Stop(StopReason::EndTurn) if self.pending.is_empty() => {
                self.state = TurnState::Completed;
                Ok(Effect::Completed)
            }
            ProviderEvent::Failure(_) => {
                self.state = TurnState::Failed;
                self.pending.clear();
                Ok(Effect::Failed)
            }
            _ => {
                self.state = TurnState::Failed;
                self.pending.clear();
                Err(NativeError::Protocol)
            }
        }
    }
    /// Issue host tickets scoped beyond the provider label; no dispatch capability is returned.
    /// Cấp ticket host có scope vượt nhãn provider; không trả capability dispatch.
    pub(crate) fn tickets(&self) -> Vec<ToolTicket> {
        self.pending
            .iter()
            .map(|(call, correlation)| ToolTicket {
                correlation: *correlation,
                call: *call,
            })
            .collect()
    }
    /// Consume a result exactly once while waiting; payload is bounded and not retained.
    /// Nhận result đúng một lần khi đang chờ; payload bounded và không giữ lại.
    pub(crate) fn tool_result(
        &mut self,
        ticket: ToolTicket,
        bytes: &[u8],
    ) -> Result<(), NativeError> {
        if self.state.terminal() {
            return Err(NativeError::Protocol);
        }
        self.correlate(ticket.correlation)?;
        if self.state != TurnState::WaitingForTools
            || self.pending.get(&ticket.call) != Some(&ticket.correlation)
        {
            return Err(NativeError::Correlation);
        }
        self.charge(bytes.len())?;
        self.pending.remove(&ticket.call);
        Ok(())
    }
    /// Resume the same turn with a fresh request only after all pending results arrive.
    /// Tiếp tục cùng turn bằng request mới chỉ sau khi nhận đủ result.
    pub(crate) fn continue_turn(&mut self) -> Result<NativeRequest, NativeError> {
        if self.state != TurnState::WaitingForTools || !self.pending.is_empty() {
            return Err(NativeError::Protocol);
        }
        let mut correlation = self.current.ok_or(NativeError::Protocol)?;
        correlation.request = RequestId(Uuid::new_v4());
        self.current = Some(correlation);
        self.state = TurnState::Active;
        self.request()
    }
    /// Cancel idempotently; late events never change a terminal outcome.
    /// Cancel idempotent; event muộn không đổi kết quả terminal.
    pub(crate) fn cancel(&mut self) {
        if !self.state.terminal() {
            self.state = TurnState::Cancelled;
            self.pending.clear();
        }
    }
    /// Mark a contract timeout without claiming network or process cleanup.
    /// Đánh dấu timeout contract mà không claim dọn network hoặc process.
    pub(crate) fn time_out(&mut self) {
        if !self.state.terminal() {
            self.state = TurnState::TimedOut;
            self.pending.clear();
        }
    }
}

/// Cooperative cancellation passed to providers; task/HTTP cleanup is an N4 responsibility.
/// Cancellation hợp tác truyền provider; dọn task/HTTP thuộc N4.
#[derive(Debug, Clone, Default)]
pub(crate) struct Cancellation(Arc<CancelState>);

/// Persistent flag plus notify prevents lost cancellation wakeups.
/// Cờ bền cùng notify ngăn mất wakeup cancellation.
#[derive(Debug, Default)]
struct CancelState {
    flag: AtomicBool,
    notify: tokio::sync::Notify,
}
impl Cancellation {
    /// Register before checking the flag, so cancellation cannot lose a wakeup.
    /// Đăng ký trước khi kiểm tra cờ để không mất wakeup cancellation.
    pub(crate) async fn cancelled(&self) {
        let notified = self.0.notify.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if !self.is_cancelled() {
            notified.await;
        }
    }

    /// Notify consumers without blocking or requiring a runtime.
    /// Thông báo consumer không block hoặc cần runtime.
    pub(crate) fn cancel(&self) {
        self.0.flag.store(true, Ordering::Release);
        self.0.notify.notify_waiters();
    }
    /// Observe cancellation for each bounded stream step.
    /// Quan sát cancellation mỗi bước stream bounded.
    pub(crate) fn is_cancelled(&self) -> bool {
        self.0.flag.load(Ordering::Acquire)
    }
}

/// Provider interface accepts host request/context and a cooperative cancellation signal.
/// Interface provider nhận request/context host và signal cancellation hợp tác.
pub(crate) trait NativeProvider {
    type Stream: NativeEventStream;
    type Input;
    /// Open a stream without exposing any production dispatch interface.
    /// Mở stream mà không expose interface dispatch production.
    async fn open(
        &mut self,
        request: NativeRequest,
        input: Self::Input,
        cancel: Cancellation,
    ) -> Result<Self::Stream, NativeError>;
}
/// Stream contract; None is EOF and must be rejected unless completion was already accepted.
/// Contract stream; None là EOF và phải bị từ chối nếu chưa completion.
pub(crate) trait NativeEventStream {
    /// Yield one event with complete payloads and host correlation.
    /// Trả một event với payload hoàn chỉnh và correlation host.
    async fn next(&mut self) -> Result<Option<Envelope>, NativeError>;
}
