//! Explicit host-file provider snapshot and redacted finite Messages policy for acceptance only.
//! Snapshot provider từ file host tường minh và policy Messages hữu hạn redacted cho nghiệm thu.

use crate::modules::{
    agent::{anthropic::AnthropicTransport, contract::NativeError, orchestrator::TurnBudget},
    files::{checksum, service::FileService},
};
use serde::{Deserialize, Serialize};
use std::{path::Path, time::Duration};

/// Non-secret approval facts; no provider/model selection is accepted from model arguments.
/// Facts approval không secret; không nhận lựa chọn provider/model từ argument model.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub endpoint: String,
    pub model: String,
    pub allowed_models: Vec<String>,
    pub protocol: String,
    pub anthropic_version: String,
    pub max_tokens: u32,
    pub requests: u32,
    pub turn_seconds: u64,
    /// Each resource owner has this separate cleanup cap; total child wall time is independently bounded.
    /// Mỗi owner tài nguyên có cap cleanup riêng; tổng wall time child được giới hạn độc lập.
    pub cleanup_seconds: u64,
    pub request_seconds: u64,
    pub wall_seconds: u64,
}
impl Policy {
    /// Validate every finite bound without opening a socket or exposing a credential.
    /// Kiểm tra mọi giới hạn hữu hạn, không mở socket hoặc lộ credential.
    pub(crate) fn validate(&self) -> Result<(), NativeError> {
        if self.protocol != "anthropic-messages"
            || self.anthropic_version != "2023-06-01"
            || self.max_tokens == 0
            || self.max_tokens > 4096
            || self.requests == 0
            || self.requests > 4
            || self.turn_seconds == 0
            || self.turn_seconds > 15
            || self.cleanup_seconds == 0
            || self.cleanup_seconds > 5
            || self.request_seconds == 0
            || self.request_seconds > self.turn_seconds
            || self.wall_seconds != 30
            || self.allowed_models.is_empty()
            || self.allowed_models.len() > 32
            || self.model.len() > 128
            || self.endpoint.len() > 2048
        {
            return Err(NativeError::Config);
        }
        let allowed = self
            .allowed_models
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        let _ = AnthropicTransport::host_endpoint(
            &self.endpoint,
            Some("validation-only"),
            &self.model,
            &allowed,
            self.max_tokens,
        )?;
        Ok(())
    }
    /// Hash only redacted approval facts, never provider credentials.
    /// Chỉ hash facts approval redacted, không credential provider.
    pub(crate) fn sha(&self) -> Result<String, NativeError> {
        self.validate()?;
        Ok(checksum::calculate(
            &serde_json::to_vec(self).map_err(|_| NativeError::Config)?,
        ))
    }
}

/// Secret snapshot is transported only on private authenticated IPC, never argv/env/log/evidence.
/// Snapshot secret chỉ truyền qua IPC riêng đã xác thực, không argv/env/log/evidence.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct HostProvider {
    pub(crate) policy: Policy,
    key: String,
}
impl HostProvider {
    /// Resolve exactly one absolute host-selected secret file through FileService; ignore ambient env.
    /// Resolve đúng một file secret host chọn tuyệt đối qua FileService; bỏ qua env xung quanh.
    pub(crate) fn load(path: &Path) -> Result<Self, NativeError> {
        if !path.is_absolute() {
            return Err(NativeError::Config);
        }
        let map = FileService::read_control_plane_env(path).map_err(|_| NativeError::Config)?;
        let value = |k: &str| map.get(k).cloned().ok_or(NativeError::Config);
        let policy = Policy {
            endpoint: value("FORGERUST_CLAUDE_BASE_URL")?,
            model: value("FORGERUST_CLAUDE_MODEL")?,
            allowed_models: value("FORGERUST_NATIVE_ALLOWED_MODELS")?
                .split(',')
                .map(|s| s.trim().to_owned())
                .collect(),
            protocol: value("FORGERUST_NATIVE_PROTOCOL")?,
            anthropic_version: "2023-06-01".into(),
            max_tokens: 4096,
            requests: 4,
            turn_seconds: 15,
            cleanup_seconds: 5,
            request_seconds: 15,
            wall_seconds: 30,
        };
        let result = Self {
            policy,
            key: value("ANTHROPIC_API_KEY")?,
        };
        let _ = result.transport()?;
        Ok(result)
    }
    /// Construct transport from the signed host snapshot, with no child environment fallback.
    /// Tạo transport từ snapshot host đã ký, không fallback environment child.
    pub(crate) fn transport(&self) -> Result<(AnthropicTransport, TurnBudget), NativeError> {
        self.policy.validate()?;
        let allowed = self
            .policy
            .allowed_models
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        let transport = AnthropicTransport::host_endpoint(
            &self.policy.endpoint,
            Some(&self.key),
            &self.policy.model,
            &allowed,
            self.policy.max_tokens,
        )?
        .bounded_request(self.policy.request_seconds)?;
        #[cfg(test)]
        let transport = {
            let url = url::Url::parse(&self.policy.endpoint).map_err(|_| NativeError::Config)?;
            if url.host_str() == Some("127.0.0.1") {
                transport.test_endpoint(std::net::SocketAddr::from((
                    [127, 0, 0, 1],
                    url.port().ok_or(NativeError::Config)?,
                )))
            } else {
                transport
            }
        };
        Ok((
            transport,
            TurnBudget {
                requests: self.policy.requests as usize,
                timeout: Duration::from_secs(self.policy.turn_seconds),
                cleanup_timeout: Duration::from_secs(self.policy.cleanup_seconds),
                ..Default::default()
            },
        ))
    }
}
