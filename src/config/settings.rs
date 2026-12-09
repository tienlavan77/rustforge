//! HTTP settings from explicit environment aliases and trusted ForgeRust configuration.
//! Cấu hình HTTP từ alias environment tường minh và cấu hình ForgeRust tin cậy.

use std::fmt;

use super::control_plane::ConfigSource;

use crate::config::Environment;

/// Cấu hình kết nối cơ sở dữ liệu.
/// Database connection configuration.
#[derive(Debug, Clone)]
pub struct DatabaseSettings {
    pub url: String,
    pub max_connections: u32,
    pub acquire_timeout_secs: u64,
}

/// Cấu hình xác thực JWT.
/// JWT authentication configuration.
#[derive(Debug, Clone)]
pub struct AuthSettings {
    pub jwt_secret: String,
    pub jwt_issuer: String,
    pub jwt_audience: String,
    pub access_token_ttl_secs: u64,
    pub refresh_token_ttl_secs: u64,
}

/// Configuration dedicated to isolated project worker subprocesses.
/// Cấu hình riêng cho các subprocess worker project được cô lập.
#[derive(Debug, Clone)]
pub struct WorkerSettings {
    pub max_connections: u32,
    pub acquire_timeout_secs: u64,
    pub max_active_workers: usize,
}

/// Cấu hình tổng thể của ứng dụng.
/// Application-wide configuration.
#[derive(Debug, Clone)]
pub struct Settings {
    pub environment: Environment,
    pub host: String,
    pub port: u16,
    pub log_level: String,
    pub database: DatabaseSettings,
    pub auth: AuthSettings,
    pub worker: WorkerSettings,
    /// Optional approved global skill source root.
    /// Root source skill global được phê duyệt, có thể không cấu hình.
    pub global_skills_root: Option<std::path::PathBuf>,
}

/// Lỗi phát sinh trong quá trình đọc hoặc kiểm tra cấu hình.
/// Errors raised while loading or validating configuration.
#[derive(Debug, Clone)]
pub struct SettingsError {
    pub message: String,
}

impl SettingsError {
    /// Tạo một lỗi cấu hình mới.
    /// Create a new configuration error.
    pub fn new(message: String) -> Self {
        Self { message }
    }
}

impl fmt::Display for SettingsError {
    /// Chuyển lỗi cấu hình thành chuỗi để hiển thị.
    /// Format the configuration error as a displayable string.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for SettingsError {}

impl Settings {
    /// Load explicit server environment and trusted config without discovering a cwd `.env`.
    /// Đọc environment server tường minh và config tin cậy, không tự tìm `.env` tại cwd.
    pub fn from_env() -> Result<Self, SettingsError> {
        let source = ConfigSource::load()?;
        let environment = Environment::parse(
            &source
                .value("APP_ENV", true)
                .unwrap_or_else(|| "development".into()),
        )
        .map_err(SettingsError::new)?;
        let default_log_level = match environment {
            Environment::Development => "debug",
            Environment::Production => "info",
            Environment::Test => "warn",
        };
        let settings = Self {
            environment,
            host: source
                .value("APP_HOST", true)
                .unwrap_or_else(|| "0.0.0.0".into()),
            port: source.positive("APP_PORT", "3300", true)?,
            log_level: source
                .value("LOG_LEVEL", true)
                .unwrap_or_else(|| default_log_level.into()),
            database: source.database(true)?,
            auth: AuthSettings {
                jwt_secret: source.value("AUTH_JWT_SECRET", true).ok_or_else(|| {
                    SettingsError::new("AUTH_JWT_SECRET is required for the HTTP server".into())
                })?,
                jwt_issuer: source
                    .value("AUTH_JWT_ISSUER", true)
                    .unwrap_or_else(|| "ForgeRust".into()),
                jwt_audience: source
                    .value("AUTH_JWT_AUDIENCE", true)
                    .unwrap_or_else(|| "ForgeRust API".into()),
                access_token_ttl_secs: source.positive(
                    "AUTH_ACCESS_TOKEN_TTL_SECS",
                    "900",
                    true,
                )?,
                refresh_token_ttl_secs: source.positive(
                    "AUTH_REFRESH_TOKEN_TTL_SECS",
                    "604800",
                    true,
                )?,
            },
            worker: source.worker(true)?,
            global_skills_root: source
                .value("GLOBAL_SKILLS_ROOT", false)
                .map(std::path::PathBuf::from),
        };
        settings.validate()?;
        Ok(settings)
    }

    /// Kiểm tra tính hợp lệ của toàn bộ cấu hình ứng dụng.
    /// Validate all application configuration settings.
    pub fn validate(&self) -> Result<(), SettingsError> {
        // Validate application host.
        // Kiểm tra địa chỉ host không được để trống.
        if self.host.trim().is_empty() {
            return Err(SettingsError::new(
                "APP_HOST must not be empty.".to_string(),
            ));
        }

        // Validate application port.
        // Kiểm tra port phải lớn hơn 0.
        if self.port == 0 {
            return Err(SettingsError::new(
                "APP_PORT must be greater than 0.".to_string(),
            ));
        }

        // Validate log level.
        // Chỉ chấp nhận các mức log được hỗ trợ.
        let valid_log_levels = ["trace", "debug", "info", "warn", "error", "off"];

        let normalized_log_level = self.log_level.trim().to_lowercase();

        if !valid_log_levels.contains(&normalized_log_level.as_str()) {
            return Err(SettingsError::new(
                "LOG_LEVEL must be one of: trace, debug, info, warn, error, off.".to_string(),
            ));
        }

        // Validate database URL.
        // Kiểm tra URL phải sử dụng MySQL/MariaDB protocol.
        if self.database.url.trim().is_empty() || !self.database.url.starts_with("mysql://") {
            return Err(SettingsError::new(
                "DATABASE_URL must be a valid mysql:// connection URL.".to_string(),
            ));
        }

        // Validate database connection pool size.
        // Số lượng kết nối tối đa phải lớn hơn 0.
        if self.database.max_connections == 0 {
            return Err(SettingsError::new(
                "DB_MAX_CONNECTIONS must be greater than 0.".to_string(),
            ));
        }

        // Validate database acquire timeout.
        // Thời gian chờ kết nối database phải lớn hơn 0.
        if self.database.acquire_timeout_secs == 0 {
            return Err(SettingsError::new(
                "DB_ACQUIRE_TIMEOUT_SECS must be greater than 0.".to_string(),
            ));
        }

        if self.worker.max_connections == 0
            || self.worker.acquire_timeout_secs == 0
            || self.worker.max_active_workers == 0
        {
            return Err(SettingsError::new(
                "Worker connection and worker limit settings must be greater than 0.".to_string(),
            ));
        }

        // Validate JWT secret.
        // Secret JWT phải có ít nhất 32 bytes.
        if self.auth.jwt_secret.trim().is_empty() || self.auth.jwt_secret.as_bytes().len() < 32 {
            return Err(SettingsError::new(
                "AUTH_JWT_SECRET must contain at least 32 bytes.".to_string(),
            ));
        }

        // Validate JWT issuer.
        // JWT issuer không được để trống.
        if self.auth.jwt_issuer.trim().is_empty() {
            return Err(SettingsError::new(
                "AUTH_JWT_ISSUER must not be empty.".to_string(),
            ));
        }

        // Validate JWT audience.
        // JWT audience không được để trống.
        if self.auth.jwt_audience.trim().is_empty() {
            return Err(SettingsError::new(
                "AUTH_JWT_AUDIENCE must not be empty.".to_string(),
            ));
        }

        // Validate access token lifetime.
        // Thời gian sống của access token phải lớn hơn 0.
        if self.auth.access_token_ttl_secs == 0 {
            return Err(SettingsError::new(
                "AUTH_ACCESS_TOKEN_TTL_SECS must be greater than 0.".to_string(),
            ));
        }

        Ok(())
    }
}
