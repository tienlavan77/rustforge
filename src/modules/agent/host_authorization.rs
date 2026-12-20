//! Internal native run issuer using the shared verified HTTP principal boundary.
//! Issuer run native nội bộ dùng chung boundary principal HTTP đã xác thực.
//! No CLI/HTTP route, caller actor, serialized credential, live permission or IPC authority is added.
//! Không thêm route CLI/HTTP, actor caller, credential serialize, quyền live hoặc authority IPC.

use crate::{config::AuthSettings, modules::auth::middleware::authenticate_principal};
use sqlx::MySqlPool;
use std::{collections::HashSet, time::Duration};
use tokio::time::Instant;
use uuid::Uuid;

/// Fixed profiles selected by the trusted fixture owner, never by model arguments.
/// Profile cố định do owner fixture tin cậy chọn, không do argument model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    ReadOnly,
    Staged,
}

/// Bounded errors contain no credential, actor details or upstream diagnostic.
/// Lỗi bounded không chứa credential, chi tiết actor hoặc diagnostic upstream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdmissionError {
    Unauthenticated,
    Forbidden,
    InvalidScope,
    Expired,
    Replay,
    Capacity,
    Storage,
}

/// Opaque, non-cloneable and non-serializable run grant; only the issuer constructs it.
/// Grant run opaque không clone/serialize; chỉ issuer được tạo.
pub struct NativeRunScope {
    pub(super) issuer: Uuid,
    pub(super) run: Uuid,
    pub(super) session: Uuid,
    pub(super) actor: u64,
    pub(super) project: u64,
    pub(super) profile: Profile,
    pub(super) deadline: Instant,
}
impl NativeRunScope {
    /// Return the server-issued run identifier to the trusted supervisor.
    /// Trả run identifier do server cấp cho supervisor tin cậy.
    pub fn run_id(&self) -> Uuid {
        self.run
    }
    /// Return the server-issued session identifier to the trusted supervisor.
    /// Trả session identifier do server cấp cho supervisor tin cậy.
    pub fn session_id(&self) -> Uuid {
        self.session
    }
    /// Check whether this issuer scope is still within its bounded lifetime.
    /// Kiểm tra scope issuer còn trong lifetime bounded.
    pub fn is_expired(&self) -> bool {
        self.deadline <= Instant::now()
    }

    /// Preflight grants always deny provider access; live approval has no implementation here.
    /// Grant preflight luôn chặn provider; approval live chưa triển khai ở đây.
    pub fn require_provider(&self) -> Result<(), AdmissionError> {
        Err(AdmissionError::Forbidden)
    }
}

/// One in-process issuer owns a trusted fixture binding and a bounded set of unconsumed grants.
/// Một issuer trong process sở hữu binding fixture tin cậy và tập grant chưa dùng có giới hạn.
/// It cannot serialize a capability into a child or replace the missing authenticated IPC handshake.
/// Nó không serialize capability sang child hoặc thay handshake IPC xác thực còn thiếu.
pub struct NativeIssuer {
    id: Uuid,
    pub(super) pool: MySqlPool,
    pub(super) settings: AuthSettings,
    fixture_project: u64,
    fixture_profile: Profile,
    pending: HashSet<Uuid>,
}
impl NativeIssuer {
    /// Bind an owner-provisioned fixture before processing any untrusted run request.
    /// Bind fixture do owner provision trước khi xử lý request run không tin cậy.
    /// This internal API requires the fixture owner to enforce disposable schema/root ownership.
    /// API nội bộ yêu cầu owner fixture cưỡng chế ownership schema/root disposable.
    pub fn for_fixture(
        pool: MySqlPool,
        settings: AuthSettings,
        project: u64,
        profile: Profile,
    ) -> Result<Self, AdmissionError> {
        if project == 0 {
            return Err(AdmissionError::InvalidScope);
        }
        Ok(Self {
            id: Uuid::new_v4(),
            pool,
            settings,
            fixture_project: project,
            fixture_profile: profile,
            pending: HashSet::new(),
        })
    }

    /// Authenticate through the HTTP principal resolver; derive actor and scope exclusively server-side.
    /// Xác thực qua resolver principal HTTP; suy actor và scope hoàn toàn phía server.
    /// No actor/project/profile/mode fields from a run request are accepted.
    /// Không nhận field actor/project/profile/mode từ request run.
    pub async fn issue_preflight(
        &mut self,
        token: &str,
        lifetime: Duration,
    ) -> Result<NativeRunScope, AdmissionError> {
        if lifetime.is_zero() || lifetime > Duration::from_secs(30) {
            return Err(AdmissionError::InvalidScope);
        }
        let principal = authenticate_principal(&self.pool, &self.settings, token)
            .await
            .map_err(|status| {
                if status == axum::http::StatusCode::UNAUTHORIZED {
                    AdmissionError::Unauthenticated
                } else {
                    AdmissionError::Storage
                }
            })?;
        if !principal.is_admin() {
            return Err(AdmissionError::Forbidden);
        }
        let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM projects WHERE id=?)")
            .bind(self.fixture_project)
            .fetch_one(&self.pool)
            .await
            .map_err(|_| AdmissionError::Storage)?;
        if !exists {
            return Err(AdmissionError::InvalidScope);
        }
        if self.pending.len() >= 128 {
            return Err(AdmissionError::Capacity);
        }
        let run = Uuid::new_v4();
        self.pending.insert(run);
        Ok(NativeRunScope {
            issuer: self.id,
            run,
            session: Uuid::new_v4(),
            actor: principal.actor(),
            project: self.fixture_project,
            profile: self.fixture_profile,
            deadline: Instant::now() + lifetime,
        })
    }

    /// Consume one grant once under the original issuer and current actor authorization.
    /// Dùng grant đúng một lần dưới issuer gốc và authorization actor hiện hành.
    /// The grant remains in-process and does not authenticate a child IPC producer.
    /// Grant vẫn trong process và không xác thực producer IPC child.
    pub(crate) async fn consume_preflight(
        &mut self,
        scope: NativeRunScope,
        token: &str,
    ) -> Result<NativeRunScope, AdmissionError> {
        if scope.issuer != self.id
            || scope.project != self.fixture_project
            || scope.profile != self.fixture_profile
            || scope.session.is_nil()
        {
            return Err(AdmissionError::InvalidScope);
        }
        if !self.pending.remove(&scope.run) {
            return Err(AdmissionError::Replay);
        }
        if scope.deadline <= Instant::now() {
            return Err(AdmissionError::Expired);
        }
        let principal = authenticate_principal(&self.pool, &self.settings, token)
            .await
            .map_err(|status| {
                if status == axum::http::StatusCode::UNAUTHORIZED {
                    AdmissionError::Unauthenticated
                } else {
                    AdmissionError::Storage
                }
            })?;
        if principal.actor() != scope.actor || !principal.is_admin() {
            return Err(AdmissionError::Forbidden);
        }
        Ok(scope)
    }

    /// Prepare the production project/catalog/session and close its dedicated pool without a provider.
    /// Chuẩn bị project/catalog/session production và đóng pool riêng mà không có provider.
    pub async fn preflight(
        &mut self,
        scope: NativeRunScope,
        token: &str,
    ) -> Result<(), AdmissionError> {
        let scope = self.consume_preflight(scope, token).await?;
        let pool = sqlx::mysql::MySqlPoolOptions::new()
            .max_connections(2)
            .acquire_timeout(Duration::from_secs(3))
            .connect_with((*self.pool.connect_options()).clone())
            .await
            .map_err(|_| AdmissionError::Storage)?;
        let budget = crate::modules::agent::orchestrator::TurnBudget {
            timeout: Duration::from_secs(5),
            cleanup_timeout: Duration::from_secs(3),
            ..Default::default()
        };
        let prepare = async {
            let mut runner = crate::cli::commands::agent_native::bind(
                pool.clone(),
                crate::cli::commands::agent_native::Binding {
                    actor: scope.actor,
                    project: scope.project,
                    staged: scope.profile == Profile::Staged,
                },
                budget,
            )
            .await
            .map_err(|_| AdmissionError::Forbidden)?;
            runner.close().await.map_err(|_| AdmissionError::Storage)
        };
        let result = tokio::time::timeout_at(scope.deadline, prepare)
            .await
            .map_err(|_| AdmissionError::Expired)
            .and_then(|result| result);
        tokio::time::timeout(Duration::from_secs(3), pool.close())
            .await
            .map_err(|_| AdmissionError::Storage)?;
        result
    }
}

#[cfg(test)]
#[path = "host_authorization_tests.rs"]
mod tests;
