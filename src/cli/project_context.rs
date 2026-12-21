//! Control-plane configuration and project context for project CLI commands.
//! Cấu hình control-plane và context project cho các lệnh CLI project.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

use sqlx::MySqlPool;

use crate::{
    config::DatabaseSettings, infrastructure::database::pool::create_pool,
    modules::files::service::FileService,
};

/// Create the operator pool using the single trusted control-plane loader.
/// Tạo pool operator bằng loader control-plane tin cậy dùng chung.
pub async fn create_project_cli_pool() -> Result<MySqlPool, Box<dyn std::error::Error>> {
    let settings = crate::config::ControlPlaneSettings::load()?;
    create_pool(&settings.database)
        .await
        .map_err(|error| io::Error::other(database_connection_diagnostic(&error)).into())
}

/// Classify connection failures without exposing credentials, URLs or server error text.
/// Phân loại lỗi kết nối, không lộ credential, URL hoặc nội dung lỗi từ server.
fn database_connection_diagnostic(error: &sqlx::Error) -> String {
    let detail = match error {
        sqlx::Error::Database(database) => {
            let number = database
                .try_downcast_ref::<sqlx::mysql::MySqlDatabaseError>()
                .map(|error| error.number());
            match number {
                Some(1045 | 1698) => {
                    "DB_ACCESS_DENIED: check database password and user account host permissions"
                }
                Some(1044) => "DB_PERMISSION_DENIED: user cannot access the configured database",
                Some(1049) => "DB_NOT_FOUND: configured database does not exist",
                _ => "DB_SERVER_REJECTED: MariaDB rejected the connection",
            }
        }
        sqlx::Error::Tls(_) => {
            "DB_TLS_FAILED: check ssl-mode and MariaDB certificate/TLS configuration"
        }
        sqlx::Error::Configuration(_) | sqlx::Error::InvalidArgument(_) => {
            "DB_CONFIG_INVALID: check DATABASE_URL encoding and connection options"
        }
        sqlx::Error::Io(error) => {
            return format!(
                "Could not connect to the project database: DB_NETWORK_FAILED ({:?}); check host, port, DNS and firewall",
                error.kind()
            );
        }
        sqlx::Error::PoolTimedOut => {
            "DB_TIMEOUT: connection pool acquire timeout; check database reachability and capacity"
        }
        sqlx::Error::Protocol(_) => {
            "DB_PROTOCOL_FAILED: invalid database handshake or authentication protocol"
        }
        _ => "DB_CONNECTION_FAILED: database connection could not be established",
    };
    format!("Could not connect to the project database: {detail}")
}

/// Create the isolated worker pool with the same database and dedicated connection limits.
/// Tạo pool worker cô lập dùng cùng database và giới hạn kết nối riêng.
pub async fn create_worker_cli_pool() -> Result<MySqlPool, Box<dyn std::error::Error>> {
    let settings = crate::config::ControlPlaneSettings::load()?;
    let database = DatabaseSettings {
        url: settings.database.url,
        max_connections: settings.worker.max_connections,
        acquire_timeout_secs: settings.worker.acquire_timeout_secs,
    };
    Ok(create_pool(&database).await?)
}

/// Resolve a registered project from an explicit ID or the current project root.
/// Resolve project đã đăng ký từ ID rõ ràng hoặc root project hiện tại.
pub async fn resolve_project_context(
    project_id: Option<u64>,
    pool: &MySqlPool,
) -> Result<(u64, FileService), Box<dyn std::error::Error>> {
    let id = resolve_worker_control_project(project_id, pool).await?;
    let files = FileService::new(pool.clone());
    let metadata = files.read_project_metadata(id).await?;
    let value: serde_json::Value = serde_json::from_slice(&metadata.content)?;
    if value.get("id").and_then(|v| v.as_u64()) != Some(id) {
        return Err(io::Error::other("Project metadata ID does not match database record").into());
    }
    Ok((id, files))
}

/// Resolve database-scoped worker control without taking the source publication lock.
/// Resolve điều khiển worker theo database mà không lấy khóa publication source.
/// Status and stop must remain available while a publisher holds the filesystem gate.
/// Status và stop phải còn dùng được khi publisher đang giữ gate filesystem.
pub async fn resolve_worker_control_project(
    project_id: Option<u64>,
    pool: &MySqlPool,
) -> Result<u64, Box<dyn std::error::Error>> {
    let id = if let Some(id) = project_id {
        let exists: Option<u64> = sqlx::query_scalar("SELECT id FROM projects WHERE id=?")
            .bind(id)
            .fetch_optional(pool)
            .await?;
        exists.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("Project ID {id} was not found"),
            )
        })?
    } else {
        let root = discover_project_root(env::current_dir()?)?;
        let canonical = fs::canonicalize(root)?;
        let rows: Vec<(u64,)> =
            sqlx::query_as("SELECT id FROM projects WHERE CAST(root_path AS BINARY)=? LIMIT 2")
                .bind(canonical.as_os_str().as_encoded_bytes())
                .fetch_all(pool)
                .await?;
        match rows.as_slice() {
            [(id,)] => *id,
            [] => {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "Current directory is not a registered ForgeRust project",
                )
                .into());
            }
            _ => {
                return Err(io::Error::other(
                    "Multiple ForgeRust projects are registered for the current root",
                )
                .into());
            }
        }
    };
    Ok(id)
}

/// Walk upward to the nearest directory containing ForgeRust project metadata.
/// Tìm ngược lên thư mục cha gần nhất có metadata project ForgeRust.
fn discover_project_root(mut current: PathBuf) -> Result<PathBuf, Box<dyn std::error::Error>> {
    loop {
        if current.join(".forgerust/project.json").is_file() {
            return Ok(current);
        }
        if !current.pop() {
            break;
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "Current directory is not a registered ForgeRust project",
    )
    .into())
}

/// Keep the root helper independently testable without database access.
/// Giữ helper root có thể kiểm thử độc lập mà không cần database.
#[allow(dead_code)]
fn _root_marker(path: &Path) -> bool {
    path.join(".forgerust/project.json").is_file()
}

#[cfg(test)]
mod connection_diagnostic_tests {
    use super::*;

    /// Preserve actionable categories while suppressing driver messages with credentials.
    /// Giữ phân loại hữu ích, không đưa nội dung driver chứa credential ra màn hình.
    #[test]
    fn database_connection_diagnostics_redact_driver_details() {
        let secret = "mysql://runtime:SECRET_PASSWORD@private-host/schema";
        let cases = [
            (
                sqlx::Error::Io(io::Error::new(io::ErrorKind::ConnectionRefused, secret)),
                "DB_NETWORK_FAILED",
            ),
            (
                sqlx::Error::Tls(io::Error::other(secret).into()),
                "DB_TLS_FAILED",
            ),
            (
                sqlx::Error::Configuration(io::Error::other(secret).into()),
                "DB_CONFIG_INVALID",
            ),
            (sqlx::Error::Protocol(secret.into()), "DB_PROTOCOL_FAILED"),
            (sqlx::Error::PoolTimedOut, "DB_TIMEOUT"),
        ];
        for (error, expected) in cases {
            let message = database_connection_diagnostic(&error);
            assert!(message.contains(expected), "{message}");
            assert!(!message.contains("SECRET_PASSWORD"));
            assert!(!message.contains("private-host"));
            assert!(!message.contains("mysql://"));
        }
    }
}
