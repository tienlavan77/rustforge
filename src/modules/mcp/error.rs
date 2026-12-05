//! Redacted HTTP errors for MCP administration and registry recovery.
//! Lỗi HTTP đã lọc cho quản trị MCP và phục hồi registry.

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;

#[derive(Debug)]
pub enum McpAdminError {
    ApprovalRequired,
    PolicyRequired,
    Conflict(&'static str),
    NotFound,
    RateLimit(u64),
    Unavailable,
}

impl McpAdminError {
    /// Return a fixed reason suitable for the response and audit.
    /// Trả lý do cố định dùng cho response và audit.
    pub(super) fn code(&self) -> &'static str {
        match self {
            Self::ApprovalRequired => "approval_required",
            Self::PolicyRequired => "policy_required",
            Self::Conflict(code) => code,
            Self::NotFound => "not_found",
            Self::RateLimit(_) => "rate_limit_exceeded",
            Self::Unavailable => "registry_unavailable",
        }
    }
}

impl From<sqlx::Error> for McpAdminError {
    /// Classify database failure without exposing SQL or connection details.
    /// Phân loại lỗi database mà không lộ SQL hoặc thông tin kết nối.
    fn from(error: sqlx::Error) -> Self {
        let kind = match error {
            sqlx::Error::Database(_) => "database",
            sqlx::Error::RowNotFound => "row_missing",
            sqlx::Error::ColumnDecode { .. } => "decode",
            sqlx::Error::PoolTimedOut => "pool_timeout",
            _ => "unavailable",
        };
        tracing::error!(kind, "MCP control-plane database operation failed");
        Self::Unavailable
    }
}

impl IntoResponse for McpAdminError {
    /// Convert a control-plane error into a redacted JSON response.
    /// Chuyển lỗi control plane thành JSON response đã lọc.
    fn into_response(self) -> Response {
        let status = match self {
            Self::ApprovalRequired | Self::PolicyRequired => StatusCode::FORBIDDEN,
            Self::Conflict(_) => StatusCode::CONFLICT,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::RateLimit(_) => StatusCode::TOO_MANY_REQUESTS,
            Self::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
        };
        let mut response = (status, Json(json!({"error": self.code()}))).into_response();
        if let Self::RateLimit(seconds) = self {
            response
                .headers_mut()
                .insert(axum::http::header::RETRY_AFTER, seconds.into());
        }
        response
    }
}

impl std::fmt::Display for McpAdminError {
    /// Display only the stable public error code.
    /// Chỉ hiển thị mã lỗi công khai ổn định.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for McpAdminError {}
