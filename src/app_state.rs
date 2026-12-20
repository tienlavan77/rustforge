//! Shared application services and database state passed to handlers.
//! State database và các service dùng chung được truyền tới handler.

use sqlx::MySqlPool;
use std::sync::Arc;

use crate::{
    config::{AuthSettings, WorkerSettings},
    modules::{
        appsettings::service::AppSettingService,
        auth::service::AuthService,
        files::service::FileService,
        projects::{service::ProjectService, worker_manager::WorkerManager},
    },
};

/// Trạng thái dùng chung của toàn bộ ứng dụng.
/// Shared application state available to all application components.
#[derive(Clone)]
pub struct AppState {
    /// Connection pool dùng để truy cập MariaDB.
    /// Database connection pool used to access MariaDB.
    pub db: MySqlPool,

    /// Service quản lý application settings.
    /// Service for managing application settings.
    pub app_settings: AppSettingService,

    /// Service quản lý xác thực.
    /// Service for managing authentication.
    pub auth: AuthService,
    pub projects: ProjectService,
    /// Admin-managed native agent profile service.
    /// Service hồ sơ native agent do Admin quản lý.
    pub agent_profiles: crate::modules::agent_profiles::AgentProfileService,
    /// Persistent JSONL chat session service.
    /// Service session chat JSONL bền vững.
    pub chat_sessions: crate::modules::chat_sessions::ChatSessionService,

    /// Service quản lý mọi thao tác file trong project root.
    /// Shared service for all project-root filesystem operations.
    pub files: FileService,
    pub workers: WorkerManager,
    pub mcp_http: crate::modules::mcp::http::HttpMcpState,
    pub code_cache: Arc<crate::modules::tools::code_read::CodeCache>,
}

impl AppState {
    /// Tạo application state từ database pool và cấu hình xác thực.
    /// Create application state from a database pool and authentication settings.
    pub fn new(db: MySqlPool, auth_settings: AuthSettings) -> Self {
        Self::new_with_worker_settings(
            db,
            auth_settings,
            WorkerSettings {
                max_connections: 2,
                acquire_timeout_secs: 5,
                max_active_workers: 20,
            },
        )
    }

    /// Create application state using configured isolated-worker limits.
    /// Tạo application state với giới hạn worker cô lập từ cấu hình.
    pub fn new_with_worker_settings(
        db: MySqlPool,
        auth_settings: AuthSettings,
        worker_settings: WorkerSettings,
    ) -> Self {
        let app_settings = AppSettingService::new(db.clone());
        let auth = AuthService::new(db.clone(), auth_settings);
        let projects = ProjectService::new(db.clone());
        let agent_profiles = crate::modules::agent_profiles::AgentProfileService::new(db.clone());
        let files = FileService::new(db.clone());
        let chat_sessions =
            crate::modules::chat_sessions::ChatSessionService::new(db.clone(), files.clone());
        let workers = WorkerManager::new(db.clone(), worker_settings);

        Self {
            db,
            app_settings,
            auth,
            projects,
            agent_profiles,
            chat_sessions,
            files,
            workers,
            mcp_http: crate::modules::mcp::http::HttpMcpState::default(),
            code_cache: Arc::new(crate::modules::tools::code_read::CodeCache::new()),
        }
    }
}
