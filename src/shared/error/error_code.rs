//! Shared API error code vocabulary.
//! Tập mã lỗi API dùng chung.

/// Mã lỗi chuẩn hóa của toàn bộ ứng dụng.
/// Standardized error codes used throughout the application.
#[derive(Debug, Clone, Copy)]
pub enum ErrorCode {
    ContextBudgetExceeded,
    BadRequest,
    Unauthorized,
    Forbidden,
    NotFound,
    Conflict,
    UnprocessableEntity,
    ServiceUnavailable,
    BadGateway,
    UpstreamTransport,
    UpstreamHttp,
    UpstreamProtocol,
    UpstreamPayloadLimit,
    UpstreamCleanup,
    GatewayTimeout,
    TooManyRequests,
    InternalServerError,
}

impl ErrorCode {
    /// Trả về chuỗi mã lỗi tương ứng.
    /// Return the string representation of the error code.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::ContextBudgetExceeded => "CONTEXT_BUDGET_EXCEEDED",
            Self::BadRequest => "BAD_REQUEST",
            Self::Unauthorized => "UNAUTHORIZED",
            Self::Forbidden => "FORBIDDEN",
            Self::NotFound => "NOT_FOUND",
            Self::UnprocessableEntity => "UNPROCESSABLE_ENTITY",
            Self::ServiceUnavailable => "SERVICE_UNAVAILABLE",
            Self::BadGateway => "BAD_GATEWAY",
            Self::UpstreamTransport => "UPSTREAM_TRANSPORT",
            Self::UpstreamHttp => "UPSTREAM_HTTP",
            Self::UpstreamProtocol => "UPSTREAM_PROTOCOL",
            Self::UpstreamPayloadLimit => "UPSTREAM_PAYLOAD_LIMIT",
            Self::UpstreamCleanup => "UPSTREAM_CLEANUP",
            Self::GatewayTimeout => "GATEWAY_TIMEOUT",
            Self::TooManyRequests => "TOO_MANY_REQUESTS",
            Self::Conflict => "CONFLICT",
            Self::InternalServerError => "INTERNAL_SERVER_ERROR",
        }
    }
}
