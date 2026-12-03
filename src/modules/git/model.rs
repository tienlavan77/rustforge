//! Request and response models for project-local Git installation.
//! Model request/response cho cài đặt Git trong project.

use chrono::NaiveDateTime;
use serde::Serialize;

/// Options controlling a safe Git metadata installation.
/// Tùy chọn điều khiển việc cài metadata Git an toàn.
#[derive(Debug, Clone)]
pub struct GitInstallOptions {
    pub remote: Option<String>,
    pub remote_name: String,
    pub branch: Option<String>,
    pub dry_run: bool,
    pub yes: bool,
}

/// Evidence returned after Git preflight or installation.
/// Evidence trả về sau preflight hoặc cài đặt Git.
#[derive(Debug, Clone, Serialize)]
pub struct GitInstallResult {
    pub project_id: u64,
    pub root: String,
    pub status: String,
    pub git_dir: String,
    pub remote_configured: bool,
    pub remote_name: Option<String>,
    pub branch: Option<String>,
    pub mutated: bool,
}

/// Persisted non-secret Git metadata scoped to one project.
/// Metadata Git không bí mật được lưu theo một project.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ProjectGitIntegration {
    pub project_id: u64,
    pub remote_name: String,
    pub repository_url: Option<String>,
    pub transport: Option<String>,
    pub default_branch: Option<String>,
    pub install_status: String,
    pub authentication_status: String,
    pub identity_status: String,
    pub github_account_id: Option<String>,
    pub github_username: Option<String>,
    pub github_email_verification_status: String,
    pub last_verified_at: Option<NaiveDateTime>,
}
