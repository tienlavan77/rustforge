//! Project-scoped persistence for non-secret Git integration metadata.
//! Persistence theo project cho metadata Git không bí mật.

use sqlx::MySqlPool;
use std::{future::Future, pin::Pin};

use super::model::ProjectGitIntegration;
use super::service::GitMetadataStore;
use super::service::transport_for_remote;

/// Production SQLx adapter for the Git metadata persistence seam.
/// Adapter SQLx production cho boundary persistence metadata Git.
pub struct SqlxGitMetadataStore<'a> {
    pub pool: &'a MySqlPool,
}

impl GitMetadataStore for SqlxGitMetadataStore<'_> {
    /// Persist metadata through the project-scoped SQLx repository.
    /// Lưu metadata qua repository SQLx theo project scope.
    fn upsert<'a>(
        &'a self,
        metadata: ProjectGitIntegration,
    ) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>> {
        Box::pin(async move {
            upsert_for_project(self.pool, &metadata)
                .await
                .map_err(|error| error.to_string())
        })
    }
}

/// Persist verified Git metadata for one project without touching legacy columns.
/// Lưu metadata Git đã xác minh cho một project mà không đổi cột legacy.
pub async fn upsert_for_project(
    pool: &MySqlPool,
    metadata: &ProjectGitIntegration,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO project_git_integrations (project_id,remote_name,repository_url,transport,default_branch,install_status,authentication_status,identity_status,github_account_id,github_username,github_email_verification_status,last_verified_at) VALUES (?,?,?,?,?,?,?, ?,?,?,?,?) ON DUPLICATE KEY UPDATE remote_name=VALUES(remote_name),repository_url=VALUES(repository_url),transport=VALUES(transport),default_branch=VALUES(default_branch),install_status=VALUES(install_status),authentication_status=VALUES(authentication_status),identity_status=VALUES(identity_status),github_account_id=VALUES(github_account_id),github_username=VALUES(github_username),github_email_verification_status=VALUES(github_email_verification_status),last_verified_at=VALUES(last_verified_at)",
    )
    .bind(metadata.project_id)
    .bind(&metadata.remote_name)
    .bind(&metadata.repository_url)
    .bind(&metadata.transport)
    .bind(&metadata.default_branch)
    .bind(&metadata.install_status)
    .bind(&metadata.authentication_status)
    .bind(&metadata.identity_status)
    .bind(&metadata.github_account_id)
    .bind(&metadata.github_username)
    .bind(&metadata.github_email_verification_status)
    .bind(metadata.last_verified_at)
    .execute(pool)
    .await?;
    Ok(())
}

/// Read Git metadata for exactly one project scope.
/// Đọc metadata Git đúng theo một project scope.
pub async fn find_by_project_id(
    pool: &MySqlPool,
    project_id: u64,
) -> Result<Option<ProjectGitIntegration>, sqlx::Error> {
    sqlx::query_as(
        "SELECT project_id,remote_name,repository_url,transport,default_branch,install_status,authentication_status,identity_status,github_account_id,github_username,github_email_verification_status,CAST(last_verified_at AS DATETIME) AS last_verified_at FROM project_git_integrations WHERE project_id=? LIMIT 1",
    )
    .bind(project_id)
    .fetch_optional(pool)
    .await
}

/// Reconcile one valid legacy project URL without overwriting verified metadata.
/// Đối soát một legacy project URL hợp lệ mà không ghi đè metadata đã xác minh.
pub async fn reconcile_legacy_for_project(
    pool: &MySqlPool,
    project_id: u64,
) -> Result<Option<ProjectGitIntegration>, sqlx::Error> {
    let legacy: Option<String> =
        sqlx::query_scalar("SELECT git_repository_url FROM projects WHERE id=? LIMIT 1")
            .bind(project_id)
            .fetch_optional(pool)
            .await?;
    let Some(url) = legacy.filter(|value| !value.trim().is_empty()) else {
        return Ok(None);
    };
    let transport = transport_for_remote(&url).ok_or_else(|| {
        sqlx::Error::Protocol("legacy Git URL is unsupported or contains credentials".into())
    })?;
    if let Some(existing) = find_by_project_id(pool, project_id).await? {
        if existing.repository_url.as_deref() != Some(url.as_str()) {
            return Err(sqlx::Error::Protocol(
                "legacy Git URL conflicts with verified integration".into(),
            ));
        }
        return Ok(Some(existing));
    }
    let metadata = ProjectGitIntegration {
        project_id,
        remote_name: "origin".into(),
        repository_url: Some(url),
        transport: Some(transport),
        default_branch: None,
        install_status: "needs_reconciliation".into(),
        authentication_status: "not_checked".into(),
        identity_status: "not_checked".into(),
        github_account_id: None,
        github_username: None,
        github_email_verification_status: "not_checked".into(),
        last_verified_at: None,
    };
    upsert_for_project(pool, &metadata).await?;
    Ok(Some(metadata))
}
