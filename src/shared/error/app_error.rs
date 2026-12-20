//! Shared HTTP application error mapping for API boundaries.
//! Ánh xạ lỗi HTTP dùng chung cho các ranh giới API của ứng dụng.

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};

use crate::modules::code_index::error::CodeIndexError;
use crate::modules::files::error::FileServiceError;
use crate::modules::skills::error::SkillError;
use crate::modules::tools::code_read::CodeReadError;

use super::{error_code::ErrorCode, error_response::ErrorResponse};

/// Các loại lỗi dùng chung trong ứng dụng.
/// Shared application error types.
#[derive(Debug)]
pub enum AppError {
    /// Mandatory context cannot fit the configured provider projection budget.
    /// Context bắt buộc không vừa budget projection provider đã cấu hình.
    ContextBudgetExceeded,
    BadRequest(String),
    Unauthorized,
    Forbidden,
    NotFound,
    Conflict(String),
    UnprocessableEntity(String),
    ServiceUnavailable,
    BadGateway,
    /// Upstream network connection failed before a response was received.
    /// Kết nối upstream thất bại trước khi nhận response.
    UpstreamTransport,
    /// Upstream returned an HTTP failure status.
    /// Upstream trả về HTTP status lỗi.
    UpstreamHttp(u16),
    /// Upstream response could not be decoded or violated its protocol contract.
    /// Response upstream không giải mã được hoặc sai contract protocol.
    UpstreamProtocol,
    /// Upstream payload exceeded the bounded response limit.
    /// Payload upstream vượt giới hạn response.
    UpstreamPayloadLimit,
    /// Provider failed after the turn and cleanup could not be confirmed.
    /// Provider lỗi sau lượt chạy và chưa xác nhận cleanup.
    UpstreamCleanup,
    GatewayTimeout,
    TooManyRequests,

    // Thông tin chi tiết chỉ được lưu ở server.
    // Internal details are only logged on the server.
    InternalServerError(String),
}

impl AppError {
    /// Chuyển loại lỗi thành HTTP status code.
    /// Convert an application error into an HTTP status code.
    fn status_code(&self) -> StatusCode {
        match self {
            Self::ContextBudgetExceeded => StatusCode::BAD_REQUEST,
            Self::UnprocessableEntity(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Self::ServiceUnavailable => StatusCode::SERVICE_UNAVAILABLE,
            Self::BadGateway
            | Self::UpstreamTransport
            | Self::UpstreamHttp(_)
            | Self::UpstreamProtocol
            | Self::UpstreamPayloadLimit
            | Self::UpstreamCleanup => StatusCode::BAD_GATEWAY,
            Self::GatewayTimeout => StatusCode::GATEWAY_TIMEOUT,
            Self::TooManyRequests => StatusCode::TOO_MANY_REQUESTS,
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::Unauthorized => StatusCode::UNAUTHORIZED,
            Self::Forbidden => StatusCode::FORBIDDEN,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Conflict(_) => StatusCode::CONFLICT,
            Self::InternalServerError(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    /// Xác định mã lỗi tương ứng.
    /// Determine the corresponding error code.
    pub(crate) fn public_code(&self) -> String {
        match self {
            Self::UpstreamHttp(status) => format!("UPSTREAM_HTTP_{status}"),
            Self::Conflict(message) if message.starts_with("Session is busy") => {
                "SESSION_BUSY".into()
            }
            Self::Conflict(message) if message.starts_with("Agent profile changed") => {
                "PROFILE_CHANGED".into()
            }
            Self::Conflict(message) if message.starts_with("Agent profile is disabled") => {
                "PROFILE_DISABLED".into()
            }
            Self::Conflict(message) if message.starts_with("Chat turn cancelled") => {
                "CANCELLED".into()
            }
            Self::Conflict(message) if message.starts_with("Project is inactive") => {
                "PROJECT_INACTIVE".into()
            }
            Self::Conflict(message) if message.starts_with("Session is closed") => {
                "SESSION_CLOSED".into()
            }
            Self::Conflict(message) if message.starts_with("Request ID was used") => {
                "REQUEST_ID_REUSE".into()
            }
            Self::Conflict(message) if message.starts_with("Session file") => {
                "SESSION_FILE_CONFLICT".into()
            }
            Self::Conflict(message)
                if message.starts_with("Session timeline")
                    || message.starts_with("Timeline snapshot") =>
            {
                "TIMELINE_CONFLICT".into()
            }
            Self::Conflict(message) if message.starts_with("Agent profile changed") => {
                "PROFILE_CHANGED".into()
            }
            _ => self.error_code().as_str().to_string(),
        }
    }

    /// Return the normalized error code used by logs and persisted turn state.
    /// Trả mã lỗi chuẩn hóa dùng trong log và trạng thái lượt đã lưu.
    fn error_code(&self) -> ErrorCode {
        match self {
            Self::ContextBudgetExceeded => ErrorCode::ContextBudgetExceeded,
            Self::UnprocessableEntity(_) => ErrorCode::UnprocessableEntity,
            Self::ServiceUnavailable => ErrorCode::ServiceUnavailable,
            Self::BadGateway => ErrorCode::BadGateway,
            Self::UpstreamTransport => ErrorCode::UpstreamTransport,
            Self::UpstreamHttp(_) => ErrorCode::UpstreamHttp,
            Self::UpstreamProtocol => ErrorCode::UpstreamProtocol,
            Self::UpstreamPayloadLimit => ErrorCode::UpstreamPayloadLimit,
            Self::UpstreamCleanup => ErrorCode::UpstreamCleanup,
            Self::GatewayTimeout => ErrorCode::GatewayTimeout,
            Self::TooManyRequests => ErrorCode::TooManyRequests,
            Self::BadRequest(_) => ErrorCode::BadRequest,
            Self::Unauthorized => ErrorCode::Unauthorized,
            Self::Forbidden => ErrorCode::Forbidden,
            Self::NotFound => ErrorCode::NotFound,
            Self::Conflict(_) => ErrorCode::Conflict,
            Self::InternalServerError(_) => ErrorCode::InternalServerError,
        }
    }

    /// Tạo thông báo an toàn để trả về client.
    /// Generate a safe message to return to the client.
    fn public_message(&self) -> String {
        match self {
            Self::ContextBudgetExceeded => "Required provider context exceeds its budget".into(),
            Self::UnprocessableEntity(message) => message.clone(),
            Self::ServiceUnavailable => "Agent invocation is not configured or enabled".into(),
            Self::BadGateway => "Agent upstream failed".into(),
            Self::UpstreamTransport => "Provider connection failed; check gateway/network".into(),
            Self::UpstreamHttp(status) => format!("Provider returned HTTP {status}"),
            Self::UpstreamProtocol => "Provider returned an invalid response".into(),
            Self::UpstreamPayloadLimit => "Provider response exceeded the allowed limit".into(),
            Self::UpstreamCleanup => "Provider failed and cleanup is unconfirmed".into(),
            Self::GatewayTimeout => "Agent invocation timed out".into(),
            Self::TooManyRequests => "Agent invocation capacity reached".into(),
            Self::BadRequest(message) => message.clone(),

            Self::Unauthorized => "Authentication is required".to_string(),

            Self::Forbidden => "Access is forbidden".to_string(),

            Self::NotFound => "Resource not found".to_string(),

            Self::Conflict(message) => message.clone(),

            Self::InternalServerError(_) => "An internal server error occurred".to_string(),
        }
    }
}

impl std::fmt::Display for AppError {
    /// Format the error for local logs and CLI diagnostics.
    /// Định dạng lỗi cho log nội bộ và thông báo CLI.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InternalServerError(context) => formatter.write_str(context),
            _ => formatter.write_str(&self.public_message()),
        }
    }
}

impl std::error::Error for AppError {}

/// Chuyển AppError thành HTTP response.
/// Convert AppError into an HTTP response.
impl IntoResponse for AppError {
    /// Return the public HTTP error and log internal details separately.
    /// Trả lỗi HTTP công khai và ghi riêng chi tiết nội bộ.
    fn into_response(self) -> Response {
        // Ghi chi tiết lỗi nội bộ vào server log.
        // Log internal error details on the server.
        if let Self::InternalServerError(ref context) = self {
            tracing::error!(
                error_context = %context,
                "Internal server error"
            );
        }

        let status = self.status_code();

        let body = ErrorResponse::new(self.error_code(), self.public_message());

        (status, Json(body)).into_response()
    }
}

/// Chuyển lỗi I/O thành lỗi nội bộ của ứng dụng.
/// Convert I/O errors into application internal errors.
impl From<std::io::Error> for AppError {
    /// Wrap I/O failures with their local diagnostic context.
    /// Bọc lỗi I/O cùng thông tin chẩn đoán nội bộ.
    fn from(error: std::io::Error) -> Self {
        Self::InternalServerError(error.to_string())
    }
}

/// Map shared skill ingest failures to safe HTTP application errors.
/// Ánh xạ lỗi ingest skill dùng chung thành lỗi HTTP an toàn.
impl From<SkillError> for AppError {
    fn from(error: SkillError) -> Self {
        match error {
            SkillError::InvalidMetadata(message) => Self::BadRequest(message),
            SkillError::InvalidReferencePath => {
                Self::BadRequest("Invalid skill reference path".into())
            }
            SkillError::SizeLimit | SkillError::ReferenceSizeLimit => {
                Self::BadRequest("Skill input exceeds the allowed size".into())
            }
            SkillError::SourceNotFound => Self::NotFound,
            SkillError::SourceUnavailable => {
                Self::InternalServerError("Skill source unavailable".into())
            }
            SkillError::ChecksumMismatch | SkillError::RevisionMismatch => {
                Self::Conflict("Skill evidence is stale or mismatched".into())
            }
            SkillError::InvalidScope | SkillError::ProjectNotFound | SkillError::NotFound => {
                Self::NotFound
            }
            SkillError::ScopeConflict => Self::Conflict("Skill scope conflict".into()),
            SkillError::PathEscapesRoot => {
                Self::BadRequest("Skill path escapes its allowed root".into())
            }
            _ => Self::InternalServerError(error.to_string()),
        }
    }
}

/// Convert filesystem service errors into the application's HTTP error model.
/// Chuyển lỗi filesystem service sang mô hình lỗi HTTP chung của ứng dụng.
impl From<FileServiceError> for AppError {
    /// Map filesystem safety and storage failures without exposing internal paths.
    /// Ánh xạ lỗi an toàn filesystem và lưu trữ mà không làm lộ đường dẫn nội bộ.
    fn from(error: FileServiceError) -> Self {
        match error {
            FileServiceError::WorkspaceBusy => Self::Conflict("Project files are busy".into()),
            FileServiceError::RecoveryRequired => {
                Self::Conflict("Project file recovery is required".into())
            }
            FileServiceError::ProjectNotFound | FileServiceError::FileNotFound => Self::NotFound,
            FileServiceError::ReadLimitExceeded => {
                Self::BadRequest("Project file exceeds read limit".into())
            }
            FileServiceError::AbsolutePathNotAllowed
            | FileServiceError::PathTraversalNotAllowed
            | FileServiceError::InvalidRelativePath(_)
            | FileServiceError::InvalidExcerptPattern(_) => {
                Self::BadRequest("Invalid project file path or excerpt pattern".to_string())
            }
            FileServiceError::SymlinkOutsideProjectRoot
            | FileServiceError::PermissionDenied
            | FileServiceError::ProtectedPath(_) => Self::Forbidden,
            FileServiceError::ChecksumMismatch { .. } => {
                Self::Conflict("File checksum mismatch".to_string())
            }
            FileServiceError::AlreadyExists(_) => {
                Self::Conflict("Project file already exists".to_string())
            }
            FileServiceError::ProjectRootMissing
            | FileServiceError::Filesystem(_)
            | FileServiceError::Database(_) => {
                Self::InternalServerError("Project filesystem operation failed".to_string())
            }
        }
    }
}

/// Convert shared code-read failures into safe application error categories.
/// Chuyển lỗi code-read dùng chung thành các nhóm lỗi ứng dụng an toàn.
impl From<CodeReadError> for AppError {
    /// Preserve path, input, UTF-8, exclusion and FileService semantics.
    /// Giữ semantics path, input, UTF-8, exclusion và FileService.
    fn from(error: CodeReadError) -> Self {
        match error {
            CodeReadError::FileService(error) => error.into(),
            CodeReadError::InvalidLineRange | CodeReadError::InvalidChecksum => {
                Self::BadRequest("Invalid code-read request".into())
            }
            CodeReadError::InvalidUtf8 => Self::BadRequest("Unsupported source encoding".into()),
            CodeReadError::ExcludedPath => Self::Forbidden,
            CodeReadError::IndexFileNotFound => Self::Conflict("Code index file not found".into()),
            CodeReadError::SymbolNotFound => Self::NotFound,
            CodeReadError::AmbiguousSymbol { .. } => {
                Self::Conflict("Symbol name is ambiguous in file".into())
            }
            CodeReadError::StaleIndex { .. } => Self::Conflict("Code index is stale".into()),
            CodeReadError::StagedFileUnindexed => {
                Self::Conflict("Staged file has no committed symbol index".into())
            }
            CodeReadError::CacheCapacityExceeded => {
                Self::InternalServerError("Code cache capacity exceeded".into())
            }
        }
    }
}

/// Convert code-index and graph failures into the shared HTTP error model.
/// Chuyển lỗi code index và graph sang mô hình lỗi HTTP dùng chung.
impl From<CodeIndexError> for AppError {
    /// Map index failures to the common application error categories.
    /// Ánh xạ lỗi index vào các nhóm lỗi ứng dụng dùng chung.
    fn from(error: CodeIndexError) -> Self {
        match error {
            CodeIndexError::UnsupportedLanguage | CodeIndexError::InvalidSource(_) => {
                Self::BadRequest("Unsupported or invalid source file".to_string())
            }
            CodeIndexError::ScopeViolation => Self::Forbidden,
            CodeIndexError::FileService(message) => {
                Self::InternalServerError(format!("Code index file operation failed: {message}"))
            }
            CodeIndexError::StaleSnapshot => Self::Conflict("Stale graph snapshot".into()),
            CodeIndexError::LockContention(_, _) => Self::InternalServerError(error.to_string()),
            CodeIndexError::Database(message) => Self::InternalServerError(format!(
                "Code index database operation failed: {message}"
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kiểm tra ánh xạ HTTP status code của các lỗi.
    /// Test HTTP status code mapping for application errors.
    #[test]
    fn test_error_status_mapping() {
        assert_eq!(
            AppError::BadRequest("Invalid input".to_string()).status_code(),
            StatusCode::BAD_REQUEST
        );

        assert_eq!(
            AppError::Unauthorized.status_code(),
            StatusCode::UNAUTHORIZED
        );

        assert_eq!(AppError::Forbidden.status_code(), StatusCode::FORBIDDEN);

        assert_eq!(AppError::NotFound.status_code(), StatusCode::NOT_FOUND);

        assert_eq!(
            AppError::Conflict("Conflict".to_string()).status_code(),
            StatusCode::CONFLICT
        );

        assert_eq!(
            AppError::InternalServerError("Database failed".to_string()).status_code(),
            StatusCode::INTERNAL_SERVER_ERROR
        );
    }

    /// Đảm bảo lỗi nội bộ không bị tiết lộ cho client.
    /// Ensure internal error details are never exposed to clients.
    #[test]
    fn test_internal_error_message_is_hidden() {
        let error = AppError::InternalServerError("Database password is incorrect".to_string());

        assert_eq!(error.public_message(), "An internal server error occurred");
    }

    /// Verify code-read domain errors use the shared safe application mapping.
    /// Kiểm tra lỗi domain code-read dùng mapping AppError an toàn dùng chung.
    #[test]
    fn test_code_read_error_mapping() {
        let bad_range =
            AppError::from(crate::modules::tools::code_read::CodeReadError::InvalidLineRange);
        assert_eq!(bad_range.status_code(), StatusCode::BAD_REQUEST);
        let excluded =
            AppError::from(crate::modules::tools::code_read::CodeReadError::ExcludedPath);
        assert_eq!(excluded.status_code(), StatusCode::FORBIDDEN);
    }
}
