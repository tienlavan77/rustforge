//! Server-owned gateway allowlists and scoped secret materialization for native invocation.
//! Allowlist gateway phía server và materialize secret đúng scope cho native invocation.

use super::model::AgentProfileRecord;
use crate::{modules::agent::anthropic::AnthropicTransport, shared::error::AppError};
use std::{collections::BTreeMap, sync::Arc};

/// Immutable deployment metadata; endpoint and model policy never come from the HTTP body.
/// Metadata deployment bất biến; endpoint và policy model không đến từ body HTTP.
#[derive(Clone)]
pub struct Gateway {
    pub endpoint: String,
    pub protocol: String,
    pub models: BTreeMap<String, Vec<String>>,
}

/// Server-owned registry seam; implementations must not probe a provider.
/// Seam registry thuộc server; implementation không được probe provider.
pub trait GatewayRegistry: Send + Sync {
    /// Resolve deployment metadata by gateway key, without resolving a credential.
    /// Resolve metadata deployment theo key gateway, không resolve credential.
    fn resolve(&self, key: &str) -> Option<Gateway>;
}

/// Scoped secret-store seam; a reference is never interpreted as a raw API key.
/// Seam secret-store đúng scope; không coi reference là API key thô.
pub trait SecretStore: Send + Sync {
    /// Materialize a key only for the exact gateway/reference pair.
    /// Chỉ materialize key cho đúng cặp gateway/reference.
    fn resolve(&self, gateway: &str, reference: &str) -> Option<Secret>;
}

/// Non-serializable credential; diagnostics intentionally omit its contents.
/// Credential không serialize; diagnostic cố ý bỏ nội dung.
pub struct Secret(pub String);
impl std::fmt::Debug for Secret {
    /// Redact credentials even in debug diagnostics.
    /// Che credential kể cả diagnostic debug.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret([redacted])")
    }
}

/// Explicit deployment injection; default application state has no provider permission.
/// Cấu hình deployment tường minh; state mặc định không có quyền provider.
#[derive(Clone)]
pub struct InvokeConfiguration {
    pub registry: Arc<dyn GatewayRegistry>,
    pub secrets: Arc<dyn SecretStore>,
    pub enabled: bool,
    pub quota_confirmed: bool,
    #[cfg(test)]
    pub(crate) loopback: Option<std::net::SocketAddr>,
    #[cfg(test)]
    pub(crate) timeout: Option<std::time::Duration>,
    #[cfg(test)]
    pub(crate) hook: Option<Arc<super::invoke::InvokeTestHook>>,
}

impl InvokeConfiguration {
    /// Validate the immutable snapshot before credential materialization or any provider I/O.
    /// Kiểm tra snapshot bất biến trước materialize credential hoặc I/O provider.
    pub(crate) fn transport(
        &self,
        snapshot: &AgentProfileRecord,
    ) -> Result<(AnthropicTransport, Secret), AppError> {
        let invalid = || AppError::UnprocessableEntity("Invalid agent gateway binding".into());
        let gateway = self
            .registry
            .resolve(&snapshot.gateway)
            .ok_or_else(invalid)?;
        let efforts = gateway.models.get(&snapshot.model).ok_or_else(invalid)?;
        if gateway.protocol != "anthropic_messages"
            || snapshot
                .effort
                .as_ref()
                .is_some_and(|v| !efforts.contains(v))
        {
            return Err(invalid());
        }
        if !self.enabled || !self.quota_confirmed {
            return Err(AppError::ServiceUnavailable);
        }
        let secret = self
            .secrets
            .resolve(&snapshot.gateway, &snapshot.secret_ref)
            .ok_or_else(invalid)?;
        let models: Vec<_> = gateway.models.keys().map(String::as_str).collect();
        let transport = AnthropicTransport::host_endpoint(
            &gateway.endpoint,
            Some(&secret.0),
            &snapshot.model,
            &models,
            4096,
        )
        .and_then(|t| t.with_effort(snapshot.effort.as_deref()))
        .map_err(|_| invalid())?;
        #[cfg(test)]
        let transport = if let Some(address) = self.loopback {
            transport.test_endpoint(address)
        } else {
            transport
        };
        Ok((transport, secret))
    }
}

/// Build a provider transport directly from the persisted agent profile.
/// Tạo transport provider trực tiếp từ agent profile đã lưu trong database.
pub(crate) fn profile_transport(
    snapshot: &AgentProfileRecord,
) -> Result<(AnthropicTransport, Secret), AppError> {
    let invalid = || AppError::UnprocessableEntity("Invalid agent profile gateway binding".into());
    if snapshot.provider != "anthropic" {
        return Err(AppError::UnprocessableEntity(
            "Native invocation currently supports only anthropic profiles; use terminal chat for openai".into(),
        ));
    }
    let endpoint = if snapshot.gateway.ends_with("/v1/messages") {
        snapshot.gateway.clone()
    } else {
        format!("{}/v1/messages", snapshot.gateway.trim_end_matches('/'))
    };
    let models = vec![snapshot.model.as_str()];
    let transport = AnthropicTransport::host_endpoint(
        &endpoint,
        Some(&snapshot.secret_ref),
        &snapshot.model,
        &models,
        4096,
    )
    .and_then(|transport| transport.with_effort(snapshot.effort.as_deref()))
    .map_err(|_| invalid())?;
    Ok((transport, Secret(snapshot.secret_ref.clone())))
}
