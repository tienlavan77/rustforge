//! Request-owned native invocation using the shared integrated runner and FileService fixtures.
//! Invocation native thuộc request dùng runner integrated và fixture FileService chung.

use super::{
    binding::{ProjectBinding, resolve as resolve_binding},
    gateway::InvokeConfiguration,
    model::AgentProfileRecord,
    repository::AgentProfileRepository,
};
use crate::{
    modules::{
        agent::{
            bridge::NativeBridge,
            contract::Cancellation,
            orchestrator::{Outcome, TurnBudget, TurnRunner},
        },
        projects::repository::ProjectRepository,
    },
    shared::error::AppError,
};
use serde::{Deserialize, Serialize};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use tokio::{
    sync::{Mutex, Semaphore, mpsc, oneshot},
    task::JoinSet,
};
use uuid::Uuid;

pub(crate) const MESSAGE_LIMIT: usize = 16_384;

/// Test-only barriers observe the real dispatcher; no production switch exposes these controls.
/// Barrier chỉ test quan sát dispatcher thật; không switch production nào mở control này.
#[cfg(test)]
pub(crate) struct InvokeTestHook {
    pub(crate) publication: std::sync::Mutex<Option<(oneshot::Sender<()>, oneshot::Receiver<()>)>>,
    pub(crate) receipts:
        std::sync::Mutex<Option<Arc<crate::modules::mcp::native_operation::Operations>>>,
}

/// Strict message-only request; no client-controlled identity, endpoint, model or paths.
/// Request chỉ message nghiêm ngặt; không cho client chọn identity, endpoint, model hay path.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvokeRequest {
    pub message: String,
    pub project_id: u64,
}

impl InvokeRequest {
    /// Reject blank or oversized UTF-8 messages before any profile lookup or side effect.
    /// Từ chối message UTF-8 rỗng hoặc quá lớn trước tra profile hay side effect.
    pub(crate) fn validate(&self) -> Result<(), AppError> {
        if self.message.trim().is_empty()
            || self.message.len() > MESSAGE_LIMIT
            || self.project_id == 0
        {
            return Err(AppError::BadRequest(
                "Invalid agent message or project binding".into(),
            ));
        }
        Ok(())
    }
}

/// Bounded synchronous result, emitted only after terminal evidence and owner cleanup.
/// Kết quả đồng bộ bounded, chỉ trả sau evidence terminal và cleanup owner.
#[derive(Serialize)]
pub struct InvokeResponse {
    pub invocation_id: Uuid,
    pub message: String,
}

/// A retained task registry owns cleanup after a dropped HTTP future; no process-global signal.
/// Registry task giữ ownership cleanup sau khi future HTTP bị drop; không signal toàn process.
pub(crate) struct InvokeRuntime {
    pub(crate) configuration: Option<InvokeConfiguration>,
    capacity: Arc<Semaphore>,
    tasks: Mutex<JoinSet<()>>,
    draining: AtomicBool,
}
impl InvokeRuntime {
    /// Default to no provider admission while retaining bounded cleanup ownership.
    /// Mặc định chặn admission provider, vẫn giữ ownership cleanup hữu hạn.
    pub(crate) fn new(configuration: Option<InvokeConfiguration>) -> Self {
        Self {
            configuration,
            capacity: Arc::new(Semaphore::new(4)),
            tasks: Mutex::new(JoinSet::new()),
            draining: AtomicBool::new(false),
        }
    }

    /// Snapshot profile and deployment before spawning an owned, bounded native turn.
    /// Snapshot profile và deployment trước spawn turn native hữu hạn có owner.
    pub(crate) async fn invoke(
        &self,
        pool: sqlx::MySqlPool,
        actor: u64,
        id: u64,
        request: InvokeRequest,
    ) -> Result<InvokeResponse, AppError> {
        request.validate()?;
        if self.draining.load(Ordering::Acquire) {
            return Err(AppError::ServiceUnavailable);
        }
        let snapshot = AgentProfileRepository::find_by_id(&pool, id)
            .await
            .map_err(|_| internal())?
            .ok_or(AppError::NotFound)?;
        if !snapshot.enabled {
            return Err(AppError::Conflict("Agent profile is disabled".into()));
        }
        let project = ProjectRepository::find_by_id(&pool, request.project_id)
            .await
            .map_err(|_| internal())?
            .ok_or(AppError::NotFound)?;
        if !project.is_active {
            return Err(AppError::Conflict("Project is inactive".into()));
        }
        let binding = ProjectBinding {
            profile_id: snapshot.id,
            profile_version: snapshot.version,
            actor_id: actor,
            project_id: project.id,
            binding_version: project.updated_at.and_utc().timestamp().max(1) as u64,
            binding_checksum: String::new(),
            enabled: snapshot.enabled && project.is_active,
        };
        let _binding_snapshot = {
            let mut binding = binding;
            binding.binding_checksum = super::binding::checksum(&binding);
            resolve_binding(
                Some(&binding),
                actor,
                snapshot.id,
                snapshot.version,
                Some(project.id),
            )
            .map_err(|_| AppError::Forbidden)?;
            binding
        };
        let (provider, secret, config) = if let Some(config) = self.configuration.clone() {
            let (provider, secret) = config.transport(&snapshot)?;
            (provider, secret, Some(config))
        } else {
            let (provider, secret) = super::gateway::profile_transport(&snapshot)?;
            (provider, secret, None)
        };
        let permit = self
            .capacity
            .clone()
            .try_acquire_owned()
            .map_err(|_| AppError::TooManyRequests)?;
        let (mut reply, response) = oneshot::channel();
        let mut tasks = self.tasks.lock().await;
        while tasks.try_join_next().is_some() {}
        tasks.spawn(async move {
            let _permit = permit;
            let result = execute(
                pool,
                actor,
                snapshot,
                request.project_id,
                request.message,
                provider,
                &secret.0,
                &mut reply,
                config,
            )
            .await;
            let _ = reply.send(result);
        });
        drop(tasks);
        response.await.map_err(|_| internal())?
    }

    /// Close admission before server shutdown while retained tasks continue cleanup.
    /// Đóng admission trước shutdown server trong khi task retained tiếp tục cleanup.
    pub(crate) fn begin_draining(&self) {
        self.draining.store(true, Ordering::Release);
    }

    /// Await all owned invocation cleanup tasks during server shutdown or deterministic tests.
    /// Chờ mọi task cleanup invocation sở hữu khi shutdown server hoặc test xác định.
    pub(crate) async fn drain(&self) {
        let mut tasks = self.tasks.lock().await;
        while tasks.join_next().await.is_some() {}
    }
}

/// Convert an invocation failure into a safe internal application error.
/// Chuyển lỗi invocation thành lỗi ứng dụng nội bộ an toàn.
fn internal() -> AppError {
    AppError::InternalServerError("Agent invocation failed".into())
}

/// Execute one provider turn while retaining the response channel ownership.
/// Chạy một provider turn và giữ ownership của response channel.
async fn execute(
    pool: sqlx::MySqlPool,
    actor: u64,
    _snapshot: AgentProfileRecord,
    project_id: u64,
    message: String,
    mut provider: crate::modules::agent::anthropic::AnthropicTransport,
    _secret: &str,
    _reply: &mut oneshot::Sender<Result<InvokeResponse, AppError>>,
    _configuration: Option<super::gateway::InvokeConfiguration>,
) -> Result<InvokeResponse, AppError> {
    let (bridge, _edit_control) = NativeBridge::create(
        pool,
        actor,
        project_id,
        std::time::Duration::from_secs(120),
        true,
    )
    .await
    .map_err(|_| AppError::Forbidden)?;
    let mut runner = TurnRunner::integrated(bridge);
    let (output, mut received) = mpsc::channel::<String>(32);
    let report = runner
        .run(
            &mut provider,
            &message,
            output.clone(),
            Cancellation::default(),
            TurnBudget::default(),
        )
        .await;
    drop(output);
    let mut text = String::new();
    while let Some(chunk) = received.recv().await {
        if text.len().saturating_add(chunk.len()) > MESSAGE_LIMIT {
            let _ = runner.close().await;
            return Err(AppError::TooManyRequests);
        }
        text.push_str(&chunk);
    }
    let outcome = report.outcome;
    tracing::warn!(
        target = "forgerust::agent",
        outcome = ?outcome,
        cleanup = ?report.cleanup,
        requests = report.counters.requests,
        events = report.counters.events,
        "agent invocation turn finished"
    );
    runner
        .close()
        .await
        .map_err(|_| AppError::ServiceUnavailable)?;
    match outcome {
        Outcome::Completed => Ok(InvokeResponse {
            invocation_id: Uuid::new_v4(),
            message: text,
        }),
        Outcome::Cancelled => Err(AppError::GatewayTimeout),
        Outcome::TimedOut => Err(AppError::GatewayTimeout),
        Outcome::OutputDisconnected => Err(AppError::ServiceUnavailable),
        Outcome::Failed(_) => Err(AppError::BadGateway),
    }
}
