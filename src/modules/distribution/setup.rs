//! Interactive project configuration, MariaDB migration and first-admin installation.
//! Thiết lập cấu hình dự án, migrate MariaDB và cài Admin đầu tiên tương tác.
use super::Result;
use crate::{
    config::Settings,
    modules::{
        auth::bootstrap::first_admin,
        files::{distribution::DistributionFiles, service::FileService},
    },
};
use rand::RngCore;
use sqlx::{ConnectOptions, mysql::MySqlConnectOptions};
use std::{
    io::{self, IsTerminal, Write},
    net::{TcpListener, ToSocketAddrs},
    path::Path,
};

/// Prompt for a bounded line with an explicit default; EOF cancels setup.
/// Hỏi một dòng có giới hạn và mặc định; EOF hủy setup.
fn prompt(label: &str, default: &str) -> Result<String> {
    print!("{label} [{}]: ", default);
    io::stdout().flush()?;
    let mut line = String::new();
    if io::stdin().read_line(&mut line)? == 0 {
        return Err("Setup cancelled".into());
    }
    let value = line.trim();
    if value.len() > 1024 || value.chars().any(char::is_control) {
        return Err("Invalid setup input".into());
    }
    Ok(if value.is_empty() {
        default.into()
    } else {
        value.into()
    })
}
/// Read a masked secret through the established terminal input implementation.
/// Đọc secret có dấu sao qua cơ chế terminal đã có.
fn secret(label: &str) -> Result<String> {
    println!("{label}");
    crate::cli::commands::auth::masked_password()
}
/// Reject bind configurations the local lifecycle manager cannot safely manage.
/// Từ chối bind mà lifecycle manager cục bộ chưa quản lý an toàn được.
fn managed_host(host: &str) -> Result<()> {
    if host == "localhost"
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified())
    {
        return Ok(());
    }
    Err("Managed setup requires localhost, a loopback IP, 0.0.0.0 or :: for server host".into())
}
/// Restrict SQL identifiers used by local provisioning.
/// Giới hạn identifier SQL dùng provisioning cục bộ.
fn identifier(value: &str) -> Result<&str> {
    if value.is_empty()
        || value.len() > 64
        || !value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return Err(
            "Database/user names must contain only ASCII letters, digits or underscore".into(),
        );
    }
    Ok(value)
}
/// Build a URL with encoded credentials instead of interpolating raw passwords.
/// Tạo URL encode credential thay vì nội suy password thô.
fn database_url(
    host: &str,
    port: u16,
    database: &str,
    user: &str,
    password: &str,
) -> Result<url::Url> {
    let mut url = url::Url::parse("mysql://localhost")?;
    url.set_host(Some(host))
        .map_err(|_| "Invalid database host")?;
    url.set_port(Some(port))
        .map_err(|_| "Invalid database port")?;
    url.set_username(user)
        .map_err(|_| "Invalid database username")?;
    url.set_password(Some(password))
        .map_err(|_| "Invalid database password")?;
    url.set_path(database);
    Ok(url)
}
/// Quote dotenv values using the parser's supported JSON-style double-quoted form.
/// Quote giá trị dotenv bằng chuỗi double-quoted được parser hỗ trợ.
fn dotenv_value(value: &str) -> Result<String> {
    Ok(serde_json::to_string(value)?.replace('$', "\\$"))
}
/// Run setup in the selected project, preserving existing credentials and databases.
/// Chạy setup trong dự án đã chọn, giữ credential và database hiện hữu.
pub(crate) async fn execute(root: &Path, no_start: bool) -> Result<()> {
    if !io::stdin().is_terminal() {
        return Err("Setup requires an interactive terminal".into());
    }
    let root = root.canonicalize()?;
    if root != std::env::current_dir()?.canonicalize()? {
        return Err("Run setup from the selected project root".into());
    }
    let store = DistributionFiles::open()?;
    let _lock = store.lock()?;
    let env_path = root.join(".env");
    if !env_path.try_exists()? {
        let host = prompt("Server host", "127.0.0.1")?;
        managed_host(&host)?;
        let port: u16 = prompt("Server port", "3300")?
            .parse()
            .map_err(|_| "Invalid server port")?;
        if port == 0 {
            return Err("Server port must be 1–65535".into());
        }
        let _probe = TcpListener::bind((host.as_str(), port))
            .map_err(|_| "Server address/port cannot be bound; choose another port")?;
        let db_host = prompt("Database host", "127.0.0.1")?;
        let db_port: u16 = prompt("Database port", "3306")?
            .parse()
            .map_err(|_| "Invalid database port")?;
        let database = prompt("Database name", "forgerust")?;
        identifier(&database)?;
        let user = prompt("Database username", "forgerust")?;
        identifier(&user)?;
        let password = secret("Database runtime password")?;
        let mut url = database_url(&db_host, db_port, &database, &user, &password)?;
        let tls = prompt(
            "Database TLS mode (required/verify_ca/verify_identity/disabled)",
            "required",
        )?;
        if !matches!(
            tls.as_str(),
            "required" | "verify_ca" | "verify_identity" | "disabled"
        ) {
            return Err("Invalid TLS mode".into());
        }
        url.query_pairs_mut().append_pair("ssl-mode", &tls);
        if prompt("Create new database and database user? (yes/no)", "no")? == "yes" {
            let operator = prompt("Database provisioning username", "root")?;
            let operator_password = secret("Database provisioning password (not saved)")?;
            let account_host = prompt("Runtime database account host", "localhost")?;
            if !matches!(account_host.as_str(), "localhost" | "127.0.0.1" | "%") {
                return Err("Unsupported database account host".into());
            }
            let mut admin =
                database_url(&db_host, db_port, "mysql", &operator, &operator_password)?;
            admin.query_pairs_mut().append_pair("ssl-mode", &tls);
            let options: MySqlConnectOptions = admin
                .as_str()
                .parse()
                .map_err(|_| "Invalid provisioning connection")?;
            let mut conn =
                sqlx::MySqlConnection::connect_with(&options.disable_statement_logging())
                    .await
                    .map_err(|_| "Cannot connect database provisioning account")?;
            sqlx::query("SET SESSION sql_mode='NO_BACKSLASH_ESCAPES'")
                .execute(&mut conn)
                .await
                .map_err(|_| "Cannot configure provisioning connection")?;
            // Credentials only enter a non-logging connection; NO_BACKSLASH_ESCAPES pins quoting semantics.
            // Credential chỉ vào connection tắt log; NO_BACKSLASH_ESCAPES cố định semantics quote.
            let quoted = password.replace('\'', "''");
            sqlx::query(&format!(
                "CREATE DATABASE `{database}` CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci"
            ))
            .execute(&mut conn)
            .await
            .map_err(|_| "Cannot create database; existing databases are not replaced")?;
            sqlx::query(&format!("CREATE USER '{user}'@'{account_host}' IDENTIFIED BY '{quoted}'")).execute(&mut conn).await.map_err(|_|"Cannot create database user; existing users are not changed. Database may have been created; resume using existing database mode")?;
            sqlx::query(&format!(
                "GRANT ALL PRIVILEGES ON `{database}`.* TO '{user}'@'{account_host}'"
            ))
            .execute(&mut conn)
            .await
            .map_err(
                |_| "Cannot grant database-scoped privileges; reconcile provisioning then retry",
            )?;
        }
        let options: MySqlConnectOptions = url
            .as_str()
            .parse()
            .map_err(|_| "Invalid runtime database connection")?;
        let pool = sqlx::MySqlPool::connect_with(options.disable_statement_logging())
            .await
            .map_err(|_| "Cannot connect runtime database; check host, credentials and TLS")?;
        pool.close().await;
        let mut bytes = [0u8; 32];
        rand::rngs::OsRng
            .try_fill_bytes(&mut bytes)
            .map_err(|_| "Cannot generate JWT secret")?;
        let jwt: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let env = format!(
            "APP_ENV=production\nAPP_HOST={}\nAPP_PORT={port}\nDATABASE_URL={}\nAUTH_JWT_SECRET={}\nAUTH_JWT_ISSUER=ForgeRust\nAUTH_JWT_AUDIENCE=\"ForgeRust API\"\n",
            dotenv_value(&host)?,
            dotenv_value(url.as_str())?,
            dotenv_value(&jwt)?
        );
        FileService::install_project_env(&root, env.as_bytes())?;
    } else {
        println!("Using existing project .env; credentials and JWT secret preserved.");
    }
    let selected = FileService::read_control_plane_env(&env_path)?;
    let settings = Settings::from_env()?;
    managed_host(&settings.host)?;
    let required = |key: &str| {
        selected
            .get(&format!("FORGERUST_{key}"))
            .or_else(|| selected.get(key))
    };
    if required("DATABASE_URL").map(String::as_str) != Some(settings.database.url.as_str())
        || required("AUTH_JWT_SECRET").map(String::as_str)
            != Some(settings.auth.jwt_secret.as_str())
    {
        return Err(
            "Environment/config override differs from project .env; remove overrides before setup"
                .into(),
        );
    }
    if required("APP_HOST").map(String::as_str) != Some(settings.host.as_str())
        || required("APP_PORT").and_then(|v| v.parse::<u16>().ok()) != Some(settings.port)
    {
        return Err(
            "Server host/port overrides differ from project .env; remove overrides before setup"
                .into(),
        );
    }
    let options: MySqlConnectOptions = settings
        .database
        .url
        .parse()
        .map_err(|_| "Invalid database configuration")?;
    let pool = sqlx::MySqlPool::connect_with(options.disable_statement_logging())
        .await
        .map_err(|_| "Database connection failed (credential redacted)")?;
    let result=async {
        let has_users:i64=sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.tables WHERE table_schema=DATABASE() AND table_name='users'").fetch_one(&pool).await?;
        if has_users>0 {
            let safe:i64=sqlx::query_scalar("SELECT COUNT(*) FROM _sqlx_migrations WHERE version IN (20261127000100,20261127000200) AND success=1").fetch_one(&pool).await.map_err(|_|"Existing database needs migration reconciliation before setup")?;
            if safe!=2{return Err("Existing database has unapplied historical account migrations; reconcile manually before setup".into());}
        }
        crate::infrastructure::database::migration::run_migrations(&pool).await.map_err(|_|"Migration failed; server not started. Inspect migration state without resetting database")?;
        let count:i64=sqlx::query_scalar("SELECT COUNT(*) FROM user_roles ur JOIN roles r ON r.id=ur.role_id WHERE r.role_key='admin'").fetch_one(&pool).await?;
        if count==0 {
            let username=prompt("First Admin username","")?;let email=prompt("First Admin email","")?;
            let password=secret("First Admin password (Argon2id, minimum 12 bytes)")?;
            if password!=secret("Confirm Admin password")?{return Err("Admin passwords do not match; rerun setup to continue".into());}
            if first_admin(&pool,&username,&email,&password).await?{println!("Admin created: {username}");}
        }else{println!("Admin already exists; no account or password changed.");}
        crate::infrastructure::database::migration::verify_migrations(&pool).await?;
        Ok::<(),Box<dyn std::error::Error>>(())
    }.await;
    pool.close().await;
    result?;
    if !no_start {
        let address = (settings.host.as_str(), settings.port)
            .to_socket_addrs()?
            .next()
            .ok_or("Invalid server bind address")?;
        println!("Starting configured server at {address}");
        tokio::task::spawn_blocking(|| {
            crate::cli::commands::server::start_detached().map_err(|e| e.to_string())
        })
        .await?
        .map_err(|e| e.to_string())?;
        super::manager::health(env!("CARGO_PKG_VERSION")).await?;
    }
    Ok(())
}
use sqlx::Connection;

#[cfg(test)]
mod tests {
    use super::*;
    /// Validate supported bind addresses before any database provisioning.
    /// Kiểm tra bind hỗ trợ trước mọi provisioning database.
    #[test]
    fn distribution_managed_bind() {
        for host in ["localhost", "127.0.0.1", "::1", "0.0.0.0", "::"] {
            assert!(managed_host(host).is_ok());
        }
        for host in ["", "192.0.2.1", "example.com"] {
            assert!(managed_host(host).is_err());
        }
    }
    /// Keep secret punctuation intact across URL and dotenv encoding.
    /// Giữ nguyên dấu câu secret qua encode URL và dotenv.
    #[test]
    fn distribution_config_encoding() {
        let password = "a@:#$\\\"' b";
        let url = database_url("localhost", 3306, "fixture", "runtime", password).unwrap();
        let quoted = dotenv_value(url.as_str()).unwrap();
        let source = format!("DATABASE_URL={quoted}\n");
        let values: std::collections::HashMap<_, _> = dotenvy::from_read_iter(source.as_bytes())
            .map(|v| v.unwrap())
            .collect();
        assert_eq!(values["DATABASE_URL"], url.as_str());
        assert!(identifier("valid_123").is_ok());
        for invalid in ["", "db;DROP TABLE users", "../db", "a`b"] {
            assert!(identifier(invalid).is_err());
        }
    }
}
