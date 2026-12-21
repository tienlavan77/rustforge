//! Immutable control-plane configuration shared by CLI, workers and HTTP settings.
//! Cấu hình control-plane bất biến dùng chung cho CLI, worker và HTTP settings.

use std::{collections::HashMap, env, io, path::PathBuf, str::FromStr};

use crate::modules::files::service::FileService;

use super::{DatabaseSettings, Environment, SettingsError, WorkerSettings};

/// Database-only operator settings; loading them never requires an HTTP JWT secret.
/// Cấu hình operator chỉ cần database; việc nạp không yêu cầu JWT secret HTTP.
pub struct ControlPlaneSettings {
    pub database: DatabaseSettings,
    pub worker: WorkerSettings,
    pub global_skills_root: Option<PathBuf>,
}

impl ControlPlaneSettings {
    /// Load prefixed process variables and the selected project dotenv.
    /// Đọc biến process có prefix và dotenv dự án đã chọn.
    pub fn load() -> Result<Self, SettingsError> {
        Self::from_source(&ConfigSource::load()?)
    }

    /// Build operator settings with generic process database and runtime variables excluded.
    /// Tạo cấu hình operator, loại biến database và runtime process không có prefix.
    pub(crate) fn from_source(source: &ConfigSource) -> Result<Self, SettingsError> {
        Ok(Self {
            database: source.database(false)?,
            worker: source.worker(false)?,
            global_skills_root: source.value("GLOBAL_SKILLS_ROOT", false).map(PathBuf::from),
        })
    }
}

/// Keep file and process values separate instead of mutating the process environment.
/// Tách giá trị từ file và process, không thay đổi environment của process.
pub(crate) struct ConfigSource {
    process: HashMap<String, String>,
    file: HashMap<String, String>,
}

impl ConfigSource {
    /// Read explicit config, the installed executable's config, or the development project .env.
    /// Đọc config chỉ định, config của executable đã cài, hoặc .env dự án development.
    pub(crate) fn load() -> Result<Self, SettingsError> {
        let process = env::vars_os()
            .filter_map(|(key, value)| Some((key.into_string().ok()?, value.into_string().ok()?)))
            .collect();
        Self::load_with(process)
    }

    /// Resolve trusted file precedence from a supplied snapshot for deterministic tests.
    /// Resolve ưu tiên file tin cậy từ snapshot truyền vào để test xác định.
    pub(crate) fn load_with(process: HashMap<String, String>) -> Result<Self, SettingsError> {
        let explicit = process.get("FORGERUST_CONFIG_FILE");
        if explicit.is_some_and(|value| value.trim().is_empty()) {
            return Err(SettingsError::new(
                "FORGERUST_CONFIG_FILE must not be empty".into(),
            ));
        }
        let path = Some(match explicit {
            Some(path) => PathBuf::from(path),
            None => FileService::installed_config_path()
                .map_err(|_| {
                    SettingsError::new("Cannot resolve installed ForgeRust configuration".into())
                })?
                .unwrap_or(
                    env::current_dir()
                        .map_err(|_| {
                            SettingsError::new("Cannot resolve project configuration root".into())
                        })?
                        .join(".env"),
                ),
        });
        let file = match path {
            Some(path) => match FileService::read_control_plane_env(&path) {
                Ok(values) => values,
                Err(error) if explicit.is_none() && error.kind() == io::ErrorKind::NotFound => {
                    HashMap::new()
                }
                Err(error) => {
                    return Err(SettingsError::new(format!(
                        "Cannot load ForgeRust control-plane config {}: {error}",
                        path.display()
                    )));
                }
            },
            None => HashMap::new(),
        };
        Ok(Self { process, file })
    }

    /// Prefer prefixed process values, optional explicit server aliases, then trusted file values.
    /// Ưu tiên biến process có prefix, alias server tường minh nếu cho phép, rồi giá trị file tin cậy.
    pub(crate) fn value(&self, key: &str, legacy_process: bool) -> Option<String> {
        let prefixed = format!("FORGERUST_{key}");
        self.process
            .get(&prefixed)
            .or_else(|| legacy_process.then(|| self.process.get(key)).flatten())
            .or_else(|| self.file.get(&prefixed))
            .or_else(|| self.file.get(key))
            .cloned()
    }

    /// Parse a positive numeric setting without disclosing its raw input on failure.
    /// Parse cấu hình số dương và không lộ input thô khi có lỗi.
    pub(crate) fn positive<T: FromStr + PartialEq + Default>(
        &self,
        key: &str,
        default: &str,
        legacy_process: bool,
    ) -> Result<T, SettingsError> {
        self.value(key, legacy_process)
            .as_deref()
            .unwrap_or(default)
            .parse::<T>()
            .ok()
            .filter(|value| *value != T::default())
            .ok_or_else(|| {
                SettingsError::new(format!("FORGERUST_{key} must be a positive integer"))
            })
    }

    /// Validate the selected database URL before constructing a pool or running migrations.
    /// Kiểm tra URL database đã chọn trước khi tạo pool hoặc chạy migration.
    pub(crate) fn database(&self, legacy_process: bool) -> Result<DatabaseSettings, SettingsError> {
        let url = self.value("DATABASE_URL", legacy_process).ok_or_else(|| SettingsError::new(
            "ForgeRust control-plane database is not configured; set FORGERUST_DATABASE_URL or FORGERUST_CONFIG_FILE or the project .env".into()
        ))?;
        let valid = url::Url::parse(&url)
            .ok()
            .is_some_and(|url| url.scheme() == "mysql" && !url.path().trim_matches('/').is_empty());
        if !valid {
            return Err(SettingsError::new(
                "FORGERUST_DATABASE_URL must be a mysql:// URL with a database name".into(),
            ));
        }
        Ok(DatabaseSettings {
            url,
            max_connections: self.positive("DB_MAX_CONNECTIONS", "10", legacy_process)?,
            acquire_timeout_secs: self.positive("DB_ACQUIRE_TIMEOUT_SECS", "5", legacy_process)?,
        })
    }

    /// Read bounded worker pool settings from the same trusted source as its parent.
    /// Đọc giới hạn pool worker từ cùng nguồn tin cậy với process cha.
    pub(crate) fn worker(&self, legacy_process: bool) -> Result<WorkerSettings, SettingsError> {
        Ok(WorkerSettings {
            max_connections: self.positive("WORKER_DB_MAX_CONNECTIONS", "2", legacy_process)?,
            acquire_timeout_secs: self.positive(
                "WORKER_DB_ACQUIRE_TIMEOUT_SECS",
                "5",
                legacy_process,
            )?,
            max_active_workers: self.positive("MAX_ACTIVE_WORKERS", "20", legacy_process)?,
        })
    }

    /// Gate CLI test hooks using trusted runtime settings, never generic application variables.
    /// Chặn hook test CLI theo runtime tin cậy, không dùng biến application không có prefix.
    fn production_runtime(&self) -> bool {
        Environment::parse(
            &self
                .value("APP_ENV", false)
                .unwrap_or_else(|| "development".into()),
        )
        .map_or(true, |environment| environment == Environment::Production)
    }
}

/// Resolve a configured global skill root without requiring database or HTTP credentials.
/// Resolve root skill global đã cấu hình mà không yêu cầu credential database hoặc HTTP.
pub fn configured_global_skills_root() -> Result<Option<PathBuf>, SettingsError> {
    Ok(ConfigSource::load()?
        .value("GLOBAL_SKILLS_ROOT", false)
        .map(PathBuf::from))
}

/// Disable test-only runtime hooks in production or when trusted config cannot be read.
/// Tắt hook runtime chỉ dành cho test ở production hoặc khi không đọc được config tin cậy.
pub fn is_production_runtime() -> bool {
    ConfigSource::load().map_or(true, |source| source.production_runtime())
}

/// Read an operator token from prefixed process configuration or the trusted config file.
/// Đọc token operator từ biến process có prefix hoặc file cấu hình tin cậy.
pub fn mcp_admin_token() -> Result<Option<String>, SettingsError> {
    Ok(ConfigSource::load()?.value("MCP_ADMIN_TOKEN", false))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Application runtime aliases cannot override trusted production mode or enable test hooks.
    /// Alias runtime application không được ghi đè production tin cậy hoặc bật hook test.
    #[test]
    fn application_environment_cannot_override_operator_runtime() {
        let values = source(&[("APP_ENV", "development")], &[("APP_ENV", "production")]);
        assert!(values.production_runtime());
        let values = source(&[("FORGERUST_APP_ENV", "invalid")], &[]);
        assert!(values.production_runtime());
        let values = source(
            &[("FORGERUST_APP_ENV", "test"), ("APP_ENV", "production")],
            &[],
        );
        assert!(!values.production_runtime());
    }

    /// Build independent configuration maps without mutating environment shared by other tests.
    /// Tạo map cấu hình độc lập, không thay đổi environment dùng chung với test khác.
    fn source(process: &[(&str, &str)], file: &[(&str, &str)]) -> ConfigSource {
        let collect = |pairs: &[(&str, &str)]| {
            pairs
                .iter()
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect()
        };
        ConfigSource {
            process: collect(process),
            file: collect(file),
        }
    }

    /// A prefixed process URL always wins over both trusted file aliases.
    /// URL process có prefix luôn ưu tiên hơn cả hai alias trong file tin cậy.
    #[test]
    fn prefixed_process_database_wins() {
        let values = source(
            &[("FORGERUST_DATABASE_URL", "mysql://localhost/process")],
            &[
                ("FORGERUST_DATABASE_URL", "mysql://localhost/file_prefixed"),
                ("DATABASE_URL", "mysql://localhost/file_legacy"),
            ],
        );
        assert_eq!(
            ControlPlaneSettings::from_source(&values)
                .unwrap()
                .database
                .url,
            "mysql://localhost/process"
        );
    }

    /// Prefixed file values win independently of the ordering of legacy aliases.
    /// Giá trị file có prefix ưu tiên hơn alias cũ, không phụ thuộc thứ tự dòng.
    #[test]
    fn prefixed_file_database_wins() {
        let values = source(
            &[("DATABASE_URL", "mysql://localhost/printshop")],
            &[
                ("DATABASE_URL", "mysql://localhost/legacy"),
                ("FORGERUST_DATABASE_URL", "mysql://localhost/forgerust"),
            ],
        );
        assert_eq!(
            values.database(false).unwrap().url,
            "mysql://localhost/forgerust"
        );
    }

    /// Generic process URLs cannot supply the CLI database when trusted config is missing.
    /// URL process không có prefix không được cung cấp database CLI khi thiếu config tin cậy.
    #[test]
    fn generic_process_database_fails_closed_for_cli() {
        let values = source(&[("DATABASE_URL", "mysql://localhost/printshop")], &[]);
        let error = values.database(false).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("control-plane database is not configured")
        );
    }

    /// Explicit legacy server variables remain supported with prefixed values taking precedence.
    /// Biến server cũ tường minh vẫn được hỗ trợ, biến có prefix được ưu tiên.
    #[test]
    fn server_explicit_legacy_environment_is_compatible() {
        let values = source(
            &[("DATABASE_URL", "mysql://localhost/ci")],
            &[("DATABASE_URL", "mysql://localhost/config")],
        );
        assert_eq!(values.database(true).unwrap().url, "mysql://localhost/ci");
    }

    /// Invalid application runtime values do not affect database-only operator settings.
    /// Giá trị runtime application sai không ảnh hưởng cấu hình operator chỉ cần database.
    #[test]
    fn cli_does_not_require_http_settings_or_auth() {
        let values = source(
            &[
                ("APP_PORT", "invalid"),
                ("AUTH_JWT_SECRET", "wrong"),
                ("DB_MAX_CONNECTIONS", "0"),
            ],
            &[("DATABASE_URL", "mysql://localhost/forgerust")],
        );
        let settings = ControlPlaneSettings::from_source(&values).unwrap();
        assert_eq!(settings.database.max_connections, 10);
        assert_eq!(settings.worker.max_connections, 2);
    }

    /// Reject zero and malformed prefixed limits rather than silently using defaults.
    /// Từ chối giới hạn có prefix bằng không hoặc sai định dạng thay vì ngầm dùng mặc định.
    #[test]
    fn invalid_operator_pool_limits_are_rejected() {
        for key in [
            "FORGERUST_DB_MAX_CONNECTIONS",
            "FORGERUST_WORKER_DB_MAX_CONNECTIONS",
            "FORGERUST_WORKER_DB_ACQUIRE_TIMEOUT_SECS",
        ] {
            for value in ["0", "invalid", "-1"] {
                let values = source(
                    &[
                        ("FORGERUST_DATABASE_URL", "mysql://localhost/forgerust"),
                        (key, value),
                    ],
                    &[],
                );
                assert!(ControlPlaneSettings::from_source(&values).is_err(), "{key}");
            }
        }
    }

    /// Malformed database errors redact credentials instead of printing connection input.
    /// Lỗi database sai định dạng che credential thay vì in input kết nối.
    #[test]
    fn invalid_database_diagnostics_redact_values() {
        let values = source(
            &[(
                "FORGERUST_DATABASE_URL",
                "postgres://user:secret@localhost/app",
            )],
            &[],
        );
        let error = values.database(false).unwrap_err().to_string();
        assert!(!error.contains("secret"));
        assert!(!error.contains("postgres://"));
    }

    /// Resolve the global skills root from trusted file settings without process mutation.
    /// Resolve root skill global từ file tin cậy mà không thay đổi process.
    #[test]
    fn global_skill_file_setting_is_preserved() {
        let values = source(
            &[],
            &[
                ("DATABASE_URL", "mysql://localhost/forgerust"),
                ("FORGERUST_GLOBAL_SKILLS_ROOT", "/operator/skills"),
            ],
        );
        assert_eq!(
            ControlPlaneSettings::from_source(&values)
                .unwrap()
                .global_skills_root,
            Some(PathBuf::from("/operator/skills"))
        );
    }
}
