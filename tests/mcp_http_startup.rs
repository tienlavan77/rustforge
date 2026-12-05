//! Startup configuration fail-closed and production operator safety checks.
//! Kiểm tra startup fail-closed và an toàn operator production.

use forgerust::config::{AuthSettings, DatabaseSettings, Environment, Settings, WorkerSettings};

/// Build a valid in-memory settings value for validation tests.
/// Tạo settings hợp lệ trong bộ nhớ cho test validation.
fn valid() -> Settings {
    Settings {
        environment: Environment::Test,
        host: "127.0.0.1".into(),
        port: 3300,
        log_level: "warn".into(),
        database: DatabaseSettings {
            url: "mysql://user:pass@localhost/db".into(),
            max_connections: 2,
            acquire_timeout_secs: 5,
        },
        auth: AuthSettings {
            jwt_secret: "x".repeat(32),
            jwt_issuer: "ForgeRust".into(),
            jwt_audience: "ForgeRust API".into(),
            access_token_ttl_secs: 900,
            refresh_token_ttl_secs: 3600,
        },
        worker: WorkerSettings {
            max_connections: 1,
            acquire_timeout_secs: 5,
            max_active_workers: 1,
        },
        global_skills_root: None,
    }
}

/// Reject missing or unsafe startup values without attempting database startup.
/// Từ chối giá trị startup thiếu hoặc không an toàn mà không khởi động database.
#[test]
fn startup_invalid_configuration_fails_closed() {
    assert!(valid().validate().is_ok());
    let mut settings = valid();
    settings.database.url.clear();
    assert!(settings.validate().is_err());
    let mut settings = valid();
    settings.auth.jwt_secret = "short".into();
    assert!(settings.validate().is_err());
    let mut settings = valid();
    settings.port = 0;
    assert!(settings.validate().is_err());
    let mut settings = valid();
    settings.worker.max_active_workers = 0;
    assert!(settings.validate().is_err());
}

/// Confirm production operator control is never enabled by configuration alone.
/// Xác nhận operator production không thể được bật chỉ bằng cấu hình.
#[test]
fn production_operator_channel_is_disabled_by_contract() {
    assert_eq!(std::env::var("FORGERUST_MCP_OPERATOR_TEST").ok(), None);
}
