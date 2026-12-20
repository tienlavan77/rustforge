//! Host-authorized native tool turns over the existing ForgeRust MCP dispatcher.
//! Turn tool native được host cấp quyền qua dispatcher MCP ForgeRust hiện có.

use super::{
    anthropic::{ContentBlock, MessagesRequest},
    contract::{
        Cancellation, Correlation, Effect, Envelope, HostContext, Limits, NativeError,
        NativeRequest, NativeSession, ProviderEvent, ReadTool, ToolBoundary, ToolTicket, TurnState,
    },
};
use crate::modules::{
    mcp::{agent_edits::HostEditControl, agent_session::NativeConnection},
    roles::repository::RoleRepository,
    users::repository::UserRepository,
};
use serde_json::Value;
use sqlx::MySqlPool;
use std::{fmt, time::Duration};
use tokio::time::{Instant, sleep_until};

/// One host-owned bridge, with no model-controlled connection or commit capability.
/// Một bridge thuộc host, không cho model điều khiển connection hoặc quyền commit.
pub(crate) struct NativeBridge {
    pool: MySqlPool,
    actor: u64,
    connection: NativeConnection,
    session: NativeSession,
    definitions: Vec<(ReadTool, Value)>,
    pending: Vec<Pending>,
    cleanup_uncertain: bool,
    #[cfg(test)]
    pub(crate) after_call: Option<(
        tokio::sync::oneshot::Sender<()>,
        tokio::sync::oneshot::Receiver<()>,
    )>,
}
/// A result retains opaque host correlation independently from the provider tool label.
/// Result giữ correlation host opaque độc lập nhãn tool provider.
#[derive(Debug)]
pub(crate) struct BridgeResult {
    correlation: Correlation,
    block: ContentBlock,
}
impl BridgeResult {
    /// Project into provider content only for the originating host-issued request.
    /// Chỉ chuyển thành content provider cho request gốc do host cấp.
    pub(crate) fn into_block(self, request: &NativeRequest) -> Result<ContentBlock, NativeError> {
        if self.correlation != request.correlation {
            return Err(NativeError::Correlation);
        }
        Ok(self.block)
    }
}
/// An accepted single-use invocation; payload never appears in diagnostics.
/// Invocation dùng một lần đã nhận; payload không xuất hiện trong diagnostic.
struct Pending {
    ticket: ToolTicket,
    id: String,
    tool: ReadTool,
    arguments: Value,
}
impl fmt::Debug for NativeBridge {
    /// Redact context, credentials and pending project content.
    /// Che context, credential và nội dung project đang chờ.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("NativeBridge([redacted])")
    }
}
impl NativeBridge {
    /// Verify the host actor against MariaDB before creating a project-bound MCP endpoint.
    /// Kiểm tra actor host tại MariaDB trước tạo endpoint MCP bind project.
    pub(crate) async fn create(
        pool: MySqlPool,
        actor: u64,
        project: u64,
        lifetime: Duration,
        staged: bool,
    ) -> Result<(Self, Option<HostEditControl>), NativeError> {
        authorize(&pool, actor).await?;
        let (mut connection, control) =
            NativeConnection::create(pool.clone(), project, lifetime, staged).await?;
        if !super::acceptance::bind(connection.evidence_session, actor, project, staged)
            || !super::acceptance::staged_evidence::bind(
                connection.evidence_session,
                actor,
                project,
                staged,
            )
        {
            let _ = connection.close().await;
            return Err(NativeError::Permission);
        }
        let definitions = connection
            .catalog()
            .iter()
            .map(|item| {
                let tool = item["name"]
                    .as_str()
                    .and_then(ReadTool::from_name)
                    .ok_or(NativeError::Permission)?;
                Ok((tool, item["inputSchema"].clone()))
            })
            .collect::<Result<Vec<_>, NativeError>>()?;
        let tools = definitions
            .iter()
            .map(|(tool, _)| *tool)
            .collect::<Vec<_>>();
        let context = HostContext::authorized(actor, project, true, &tools)?;
        let session = NativeSession::new(ToolBoundary::ForgeRust(context), Limits::default())?;
        Ok((
            Self {
                pool,
                actor,
                connection,
                session,
                definitions,
                pending: vec![],
                cleanup_uncertain: false,
                #[cfg(test)]
                after_call: None,
            },
            control,
        ))
    }
    /// Begin a host-issued turn and discard queued payloads from any terminal predecessor.
    /// Bắt đầu turn do host cấp và bỏ payload xếp hàng của turn trước đã terminal.
    pub(crate) fn begin_turn(&mut self) -> Result<NativeRequest, NativeError> {
        self.connection.check()?;
        let request = self.session.begin_turn()?;
        self.pending.clear();
        Ok(request)
    }
    /// Build a prompt from the exact deterministic registry schemas.
    /// Tạo prompt từ schema registry chính xác có thứ tự ổn định.
    pub(crate) fn prompt(&self, text: &str) -> Result<MessagesRequest, NativeError> {
        MessagesRequest::prompt(text, self.definitions.clone())
    }
    /// Admit complete correlated events once; wait for tool_use stop before dispatch.
    /// Nhận event hoàn chỉnh đúng correlation một lần; chờ stop tool_use trước dispatch.
    pub(crate) fn receive(&mut self, envelope: Envelope) -> Result<Effect, NativeError> {
        self.connection.check()?;
        let call = if let ProviderEvent::ToolCall {
            provider_id,
            tool,
            arguments,
        } = &envelope.event
        {
            Some((provider_id.clone(), *tool, arguments.value()?))
        } else {
            None
        };
        let before = self.session.tickets();
        let effect = self.session.accept(envelope)?;
        if effect == Effect::ToolPending {
            let ticket = self
                .session
                .tickets()
                .into_iter()
                .find(|t| !before.iter().any(|b| b.call == t.call))
                .ok_or(NativeError::Correlation)?;
            let (id, tool, arguments) = call.ok_or(NativeError::Protocol)?;
            self.pending.push(Pending {
                ticket,
                id,
                tool,
                arguments,
            });
        }
        if matches!(effect, Effect::Failed | Effect::Completed | Effect::Ignored) {
            self.pending.clear();
        }
        Ok(effect)
    }
    /// Inspect host-only receipt state in tests without exposing it through model arguments.
    /// Kiểm tra state receipt chỉ host trong test không expose qua argument model.
    #[cfg(test)]
    pub(crate) fn receipts(
        &self,
    ) -> std::sync::Arc<crate::modules::mcp::native_operation::Operations> {
        self.connection.operations.clone()
    }
    /// Install a native-only test barrier at the actual overlay publication boundary.
    /// Đặt barrier test chỉ native tại boundary publication overlay thật.
    #[cfg(test)]
    pub(crate) fn before_publish(
        &mut self,
        barrier: (
            tokio::sync::oneshot::Sender<()>,
            tokio::sync::oneshot::Receiver<()>,
        ),
    ) {
        self.connection.publication = Some(barrier);
    }

    /// Count accepted calls so the runner can reserve continuation budget before dispatch.
    /// Đếm call đã nhận để runner dành budget continuation trước dispatch.
    pub(crate) fn pending_count(&self) -> usize {
        self.pending.len()
    }

    /// Dispatch a bounded batch through production MCP, preserving each original provider ID.
    /// Dispatch batch bounded qua MCP production, giữ nguyên từng ID provider gốc.
    pub(crate) async fn dispatch(
        &mut self,
        cancel: &Cancellation,
        deadline: Instant,
    ) -> Result<Vec<BridgeResult>, NativeError> {
        if self.session.state() != TurnState::WaitingForTools || self.pending.is_empty() {
            return Err(NativeError::Protocol);
        }
        let result = self.dispatch_inner(cancel, deadline).await;
        if result.is_err() {
            self.session.cancel();
            self.pending.clear();
            // Closing prevents reuse of a connection interrupted mid-response.
            // Đóng ngăn tái dùng connection bị ngắt giữa response.
            self.cleanup_uncertain |= self.connection.close().await.is_err();
        }
        result
    }
    /// Consume tickets before waiting so interrupted operations cannot be replayed.
    /// Tiêu thụ ticket trước chờ để operation bị ngắt không thể replay.
    async fn dispatch_inner(
        &mut self,
        cancel: &Cancellation,
        deadline: Instant,
    ) -> Result<Vec<BridgeResult>, NativeError> {
        let mut results = vec![];
        for pending in std::mem::take(&mut self.pending) {
            let operation = async {
                authorize(&self.pool, self.actor).await?;
                self.connection.check()?;
                super::observer::emit(super::observer::Event::ToolStart(pending.tool));
                self.connection
                    .call(pending.tool.name(), pending.arguments)
                    .await
            };
            let response = tokio::select! { biased;
                _ = cancel.cancelled() => return Err(NativeError::Cancelled),
                _ = sleep_until(deadline) => return Err(NativeError::Timeout),
                result = operation => result?,
            };
            #[cfg(test)]
            if let Some((entered, release)) = self.after_call.take() {
                let _ = entered.send(());
                tokio::select! { biased;
                    _=cancel.cancelled()=>return Err(NativeError::Cancelled),
                    _=sleep_until(deadline)=>return Err(NativeError::Timeout),
                    _=release=>{},
                }
            }
            let (content, is_error) = bounded_result(response)?;
            self.session
                .tool_result(pending.ticket, content.as_bytes())?;
            super::observer::emit(super::observer::Event::ToolResult(pending.tool, !is_error));
            results.push(BridgeResult {
                correlation: pending.ticket.correlation,
                block: ContentBlock::ToolResult {
                    tool_use_id: pending.id,
                    content,
                    is_error,
                },
            });
        }
        Ok(results)
    }
    /// Renew request identity only after every accepted tool result was consumed.
    /// Chỉ cấp mới identity request sau khi tiêu thụ đủ result tool đã nhận.
    pub(crate) fn continue_turn(&mut self) -> Result<NativeRequest, NativeError> {
        self.connection.check()?;
        self.session.continue_turn()
    }
    /// Revoke immediately on a dropped runtime future without pretending asynchronous join.
    /// Thu hồi ngay khi future runtime bị drop không giả định đã join bất đồng bộ.
    pub(crate) fn revoke(&mut self) {
        self.session.cancel();
        self.pending.clear();
        self.connection.revoke();
    }
    /// Explicit close revokes and discards staging without committing any file.
    /// Đóng tường minh thu hồi và bỏ staging, không commit file nào.
    pub(crate) async fn close(&mut self) -> Result<(), NativeError> {
        self.session.cancel();
        self.pending.clear();
        let closed = self.connection.close().await;
        if self.cleanup_uncertain {
            Err(NativeError::Transport)
        } else {
            closed
        }
    }
}
/// Match current database Admin policy; never trust a model role or a caller boolean.
/// Khớp policy Admin hiện tại trong DB; không tin role model hoặc boolean caller.
async fn authorize(pool: &MySqlPool, actor: u64) -> Result<(), NativeError> {
    let user = UserRepository::find_by_id(pool, actor)
        .await
        .map_err(|_| NativeError::Permission)?;
    if !user.is_some_and(|u| u.is_active) {
        return Err(NativeError::Permission);
    }
    let roles = RoleRepository::find_by_user_id(pool, actor)
        .await
        .map_err(|_| NativeError::Permission)?;
    if !roles
        .iter()
        .any(|r| r.role_key.eq_ignore_ascii_case("admin"))
    {
        return Err(NativeError::Permission);
    }
    Ok(())
}
/// Preserve successful tool data but replace all operation diagnostics with a fixed safe error.
/// Giữ dữ liệu tool thành công nhưng thay toàn bộ diagnostic bằng lỗi cố định an toàn.
fn bounded_result(response: Value) -> Result<(String, bool), NativeError> {
    if response.get("error").is_some() || response["result"]["isError"] == true {
        return Ok(("native_tool_failed".into(), true));
    }
    let result = response.get("result").ok_or(NativeError::Protocol)?;
    let content = serde_json::to_string(result).map_err(|_| NativeError::Protocol)?;
    if content.len() > Limits::default().event_bytes {
        return Err(NativeError::Limit);
    }
    Ok((content, false))
}
#[cfg(test)]
pub(crate) mod tests;
