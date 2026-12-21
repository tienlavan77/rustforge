//! Shared trusted configuration for operator commands and the HTTP runtime.
//! Cấu hình tin cậy dùng chung cho lệnh operator và runtime HTTP.

pub mod environment;
pub mod settings;

pub use control_plane::ControlPlaneSettings;
pub use environment::Environment;
pub use settings::{AuthSettings, DatabaseSettings, Settings, SettingsError, WorkerSettings};
pub mod control_plane;

/// Resolve the CLI URL from explicit configuration or project server bind settings.
/// Resolve URL CLI từ cấu hình tường minh hoặc bind server trong dự án.
pub(crate) fn local_server_url() -> Result<String, SettingsError> {
    if let Ok(value) = std::env::var("FORGERUST_SERVER_URL") {
        return Ok(value);
    }
    let source = control_plane::ConfigSource::load()?;
    let host = source
        .value("APP_HOST", true)
        .unwrap_or_else(|| "127.0.0.1".into());
    let host = match host.as_str() {
        "0.0.0.0" => "127.0.0.1",
        "::" => "::1",
        _ => &host,
    };
    let port: u16 = source.positive("APP_PORT", "3300", true)?;
    let host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.into()
    };
    Ok(format!("http://{host}:{port}"))
}
