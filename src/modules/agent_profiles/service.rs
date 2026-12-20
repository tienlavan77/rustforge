//! Validation, packet admission, and safe persistence for agent profiles.
//! Kiểm tra, admission packet và lưu trữ an toàn cho hồ sơ agent.

use super::{
    model::{AgentProfileResponse, CreateAgentProfile, UpdateAgentProfile},
    repository::AgentProfileRepository,
};
use crate::shared::error::AppError;

const MAX_PAGE_SIZE: u64 = 100;

/// Service coordinating validated agent profile CRUD and guarded native admission.
/// Service điều phối CRUD profile đã kiểm tra và admission native có guard.
#[derive(Clone)]
pub struct AgentProfileService {
    pool: sqlx::MySqlPool,
    runtime: std::sync::Arc<super::invoke::InvokeRuntime>,
    packets: std::sync::Arc<super::packet::PacketRegistry>,
}

impl AgentProfileService {
    /// Create a profile service from the shared database pool.
    /// Tạo service profile từ database pool dùng chung.
    pub fn new(pool: sqlx::MySqlPool) -> Self {
        Self {
            pool,
            runtime: std::sync::Arc::new(super::invoke::InvokeRuntime::new(None)),
            packets: std::sync::Arc::new(super::packet::PacketRegistry::default()),
        }
    }

    /// Install server-owned provider policy without accepting it from an HTTP body.
    /// Cài policy provider thuộc server mà không nhận policy từ HTTP body.
    pub fn with_invocation_configuration(
        mut self,
        configuration: super::gateway::InvokeConfiguration,
    ) -> Self {
        self.runtime = std::sync::Arc::new(super::invoke::InvokeRuntime::new(Some(configuration)));
        self
    }

    /// Invoke an immutable profile as the authenticated server principal.
    /// Gọi profile bất biến với principal đã xác thực phía server.
    pub async fn invoke(
        &self,
        actor: u64,
        id: u64,
        request: super::invoke::InvokeRequest,
    ) -> Result<super::invoke::InvokeResponse, AppError> {
        self.runtime
            .invoke(self.pool.clone(), actor, id, request)
            .await
    }

    /// Read the enabled profile snapshot and perform text-only chat without project context.
    /// Đọc snapshot profile bật và chat chỉ văn bản, không context project.
    pub async fn chat(
        &self,
        id: u64,
        request: super::chat::ChatRequest,
    ) -> Result<super::chat::ChatResponse, AppError> {
        request.validate()?;
        let snapshot = AgentProfileRepository::find_by_id(&self.pool, id)
            .await
            .map_err(map_error)?
            .ok_or(AppError::NotFound)?;
        if !snapshot.enabled {
            return Err(AppError::Conflict("Agent profile is disabled".into()));
        }
        let transport = super::chat_transport::ChatTransport::from_profile(&snapshot)?;
        let message = transport.send(&request.messages).await?;
        Ok(super::chat::ChatResponse { message })
    }

    /// Close native invocation admission while shutdown drains retained tasks.
    /// Đóng admission native trong khi shutdown drain các task còn giữ.
    pub fn begin_invocation_draining(&self) {
        self.runtime.begin_draining();
    }

    /// Await retained invocation cleanup without affecting unrelated workers.
    /// Chờ cleanup invocation còn giữ mà không ảnh hưởng worker khác.
    pub async fn drain_invocations(&self) {
        self.runtime.drain().await;
    }

    /// Prepare a redacted packet bound to the exact current profile snapshot.
    /// Chuẩn bị packet đã lọc, gắn đúng snapshot profile hiện hành.
    pub async fn prepare_acceptance_packet(
        &self,
        id: u64,
        now: u64,
        ttl_secs: u64,
    ) -> Result<super::packet::AcceptancePacket, AppError> {
        if ttl_secs == 0 || ttl_secs > 86_400 {
            return Err(AppError::BadRequest("Invalid packet expiry".into()));
        }
        let profile = AgentProfileRepository::find_by_id(&self.pool, id)
            .await
            .map_err(map_error)?
            .ok_or(AppError::NotFound)?;
        Ok(self.packets.prepare(&profile, now, ttl_secs))
    }

    /// Admit an approved packet once while rechecking expiry and profile version.
    /// Admit packet đã duyệt đúng một lần, kiểm tra lại hạn và version profile.
    pub async fn admit_acceptance(
        &self,
        id: u64,
        request: super::packet::AcceptanceRequest,
        now: u64,
    ) -> Result<super::packet::AcceptanceAdmission, AppError> {
        let profile = AgentProfileRepository::find_by_id(&self.pool, id)
            .await
            .map_err(map_error)?
            .ok_or(AppError::NotFound)?;
        self.packets
            .admit(request, &profile, now)
            .map_err(|error| match error {
                super::packet::PacketError::Invalid => {
                    AppError::BadRequest("Invalid acceptance request".into())
                }
                super::packet::PacketError::NotFound => AppError::NotFound,
                super::packet::PacketError::Expired | super::packet::PacketError::Mismatch => {
                    AppError::Conflict("Acceptance packet is stale".into())
                }
                super::packet::PacketError::NotApproved => AppError::ServiceUnavailable,
            })
    }

    /// Expose the packet registry only to unit tests for admission assertions.
    /// Chỉ cấp packet registry cho unit test để kiểm tra admission.
    #[cfg(test)]
    pub(crate) fn packet_registry(&self) -> std::sync::Arc<super::packet::PacketRegistry> {
        self.packets.clone()
    }

    /// Create a profile after validating all provider metadata.
    /// Tạo profile sau khi kiểm tra toàn bộ metadata provider.
    pub async fn create(
        &self,
        input: &CreateAgentProfile,
    ) -> Result<AgentProfileResponse, AppError> {
        validate(
            &input.name,
            &input.provider,
            &input.gateway,
            &input.model,
            &input.secret_ref,
            input.effort.as_deref(),
        )?;
        AgentProfileRepository::create(&self.pool, input)
            .await
            .map(AgentProfileResponse::from)
            .map_err(map_error)
    }

    /// List profiles with bounded pagination and redacted responses.
    /// Liệt kê profile với phân trang giới hạn và response đã lọc secret.
    pub async fn list(
        &self,
        page: u64,
        requested_limit: u64,
    ) -> Result<(Vec<AgentProfileResponse>, u64, u64), AppError> {
        let page = page.max(1);
        let limit = requested_limit.clamp(1, MAX_PAGE_SIZE);
        let (items, total) = AgentProfileRepository::list_page(&self.pool, page, limit)
            .await
            .map_err(map_error)?;
        Ok((
            items.into_iter().map(AgentProfileResponse::from).collect(),
            total,
            limit,
        ))
    }

    /// Find one redacted profile by ID.
    /// Tìm một profile theo ID và lọc secret.
    pub async fn find(&self, id: u64) -> Result<AgentProfileResponse, AppError> {
        AgentProfileRepository::find_by_id(&self.pool, id)
            .await
            .map_err(map_error)?
            .map(AgentProfileResponse::from)
            .ok_or(AppError::NotFound)
    }

    /// Update a profile under optimistic version control.
    /// Cập nhật profile với kiểm soát version lạc quan.
    pub async fn update(
        &self,
        id: u64,
        input: &UpdateAgentProfile,
    ) -> Result<AgentProfileResponse, AppError> {
        validate(
            &input.name,
            &input.provider,
            &input.gateway,
            &input.model,
            &input.secret_ref,
            input.effort.as_deref(),
        )?;
        AgentProfileRepository::update(&self.pool, id, input)
            .await
            .map_err(map_error)?
            .map(AgentProfileResponse::from)
            .ok_or(AppError::Conflict(
                "Profile version is stale or missing".into(),
            ))
    }

    /// Delete one profile while preserving separate runtime evidence.
    /// Xóa một profile và giữ evidence runtime tách biệt.
    pub async fn delete(&self, id: u64) -> Result<(), AppError> {
        let deleted = AgentProfileRepository::delete(&self.pool, id)
            .await
            .map_err(map_error)?;
        if deleted {
            Ok(())
        } else {
            Err(AppError::NotFound)
        }
    }

    /// Validate bounded profile metadata before repository access.
    /// Kiểm tra metadata profile có giới hạn trước khi gọi repository.
    fn validate_fields(
        name: &str,
        provider: &str,
        gateway: &str,
        model: &str,
        secret_ref: &str,
        effort: Option<&str>,
    ) -> Result<(), AppError> {
        validate(name, provider, gateway, model, secret_ref, effort)
    }
}

/// Validate required metadata and reject oversized or blank values.
/// Kiểm tra metadata bắt buộc và từ chối giá trị rỗng hoặc quá dài.
fn validate(
    name: &str,
    provider: &str,
    gateway: &str,
    model: &str,
    secret_ref: &str,
    effort: Option<&str>,
) -> Result<(), AppError> {
    let values = [
        ("name", name),
        ("provider", provider),
        ("gateway", gateway),
        ("model", model),
        ("secret_ref", secret_ref),
    ];
    for (field, value) in values {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return Err(AppError::BadRequest(format!("{field} is required")));
        }
        if trimmed.len() > 255 {
            return Err(AppError::BadRequest(format!("{field} is too long")));
        }
    }
    if !matches!(provider.trim(), "anthropic" | "openai") {
        return Err(AppError::BadRequest(
            "provider must be anthropic or openai".into(),
        ));
    }
    let endpoint = url::Url::parse(gateway)
        .map_err(|_| AppError::BadRequest("gateway must be a valid HTTPS endpoint".into()))?;
    if endpoint.scheme() != "https"
        || endpoint.host_str().is_none()
        || !endpoint.username().is_empty()
        || endpoint.password().is_some()
        || endpoint.query().is_some()
        || endpoint.fragment().is_some()
    {
        return Err(AppError::BadRequest(
            "gateway must be a clean HTTPS base URL or provider endpoint".into(),
        ));
    }
    let path = endpoint.path();
    let valid_path = path.is_empty()
        || path == "/"
        || (provider == "anthropic" && path.ends_with("/v1/messages"))
        || (provider == "openai" && path.ends_with("/v1/responses"));
    if !valid_path {
        return Err(AppError::BadRequest(
            "gateway path does not match provider".into(),
        ));
    }
    if let Some(value) = effort {
        if value.trim().is_empty() || value.len() > 64 {
            return Err(AppError::BadRequest("effort is invalid".into()));
        }
    }
    Ok(())
}

/// Convert repository failures into a safe internal application error.
/// Chuyển lỗi repository thành lỗi ứng dụng nội bộ an toàn.
fn map_error(error: sqlx::Error) -> AppError {
    tracing::error!(error = ?error, "Agent profile database operation failed");
    AppError::InternalServerError("Agent profile database operation failed".into())
}
