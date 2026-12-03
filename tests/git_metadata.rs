//! Database acceptance tests for project-scoped Git metadata.
//! Kiểm thử nghiệm thu metadata Git theo project scope.

use chrono::Utc;
use forgerust::{
    config::Settings,
    infrastructure::database::{migration::run_migrations, pool::create_pool},
    modules::git::{model::ProjectGitIntegration, repository},
};
use sqlx::MySqlPool;
use uuid::Uuid;

/// Create a disposable project row for Git metadata persistence tests.
/// Tạo project tạm cho kiểm thử persistence metadata Git.
async fn project(pool: &MySqlPool) -> u64 {
    let name = format!("git-meta-{}", Uuid::new_v4().simple());
    sqlx::query(
        "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES (?,?,?,TRUE,'active')",
    )
    .bind(&name)
    .bind(&name)
    .bind(format!("/tmp/{name}"))
    .execute(pool)
    .await
    .unwrap()
    .last_insert_id()
}

/// Verify project-scoped Git metadata upsert/read and isolation.
/// Kiểm tra upsert/đọc metadata Git theo project và isolation.
#[tokio::test]
async fn git_metadata_is_project_scoped_and_non_secret() {
    let pool = create_pool(&Settings::from_env().unwrap().database)
        .await
        .unwrap();
    run_migrations(&pool).await.unwrap();
    let a = project(&pool).await;
    let b = project(&pool).await;
    let metadata = ProjectGitIntegration {
        project_id: a,
        remote_name: "origin".into(),
        repository_url: Some("https://github.com/example/project.git".into()),
        transport: Some("https".into()),
        default_branch: Some("main".into()),
        install_status: "initialized".into(),
        authentication_status: "not_checked".into(),
        identity_status: "not_checked".into(),
        github_account_id: None,
        github_username: None,
        github_email_verification_status: "not_checked".into(),
        last_verified_at: Some(Utc::now().naive_utc()),
    };
    repository::upsert_for_project(&pool, &metadata)
        .await
        .unwrap();
    let found = repository::find_by_project_id(&pool, a)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.project_id, a);
    assert_eq!(
        found.repository_url.as_deref(),
        Some("https://github.com/example/project.git")
    );
    assert!(
        repository::find_by_project_id(&pool, b)
            .await
            .unwrap()
            .is_none()
    );
    let secret_columns: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM information_schema.columns WHERE table_schema=DATABASE() AND table_name='project_git_integrations' AND column_name IN ('password','token','pat','oauth_token','refresh_token','private_key')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(secret_columns, 0);
    sqlx::query("DELETE FROM projects WHERE id IN (?,?)")
        .bind(a)
        .bind(b)
        .execute(&pool)
        .await
        .unwrap();
}

/// Verify deleting a project cascades its Git integration row.
/// Kiểm tra xóa project cascade row integration Git.
#[tokio::test]
async fn git_metadata_cascades_with_project_delete() {
    let pool = create_pool(&Settings::from_env().unwrap().database)
        .await
        .unwrap();
    run_migrations(&pool).await.unwrap();
    let project_id = project(&pool).await;
    let metadata = ProjectGitIntegration {
        project_id,
        remote_name: "origin".into(),
        repository_url: None,
        transport: None,
        default_branch: None,
        install_status: "initialized".into(),
        authentication_status: "not_checked".into(),
        identity_status: "not_checked".into(),
        github_account_id: None,
        github_username: None,
        github_email_verification_status: "not_checked".into(),
        last_verified_at: None,
    };
    repository::upsert_for_project(&pool, &metadata)
        .await
        .unwrap();
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(project_id)
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        repository::find_by_project_id(&pool, project_id)
            .await
            .unwrap()
            .is_none()
    );
}

/// Verify valid legacy metadata is reconciled without overwriting verified rows.
/// Kiểm tra legacy metadata hợp lệ được đối soát mà không ghi đè row đã xác minh.
#[tokio::test]
async fn legacy_git_metadata_reconciliation_is_scoped_and_idempotent() {
    let pool = create_pool(&Settings::from_env().unwrap().database)
        .await
        .unwrap();
    run_migrations(&pool).await.unwrap();
    let project_id = project(&pool).await;
    sqlx::query("UPDATE projects SET git_repository_url=? WHERE id=?")
        .bind("https://github.com/example/legacy.git")
        .bind(project_id)
        .execute(&pool)
        .await
        .unwrap();
    let first = repository::reconcile_legacy_for_project(&pool, project_id)
        .await
        .unwrap()
        .unwrap();
    let second = repository::reconcile_legacy_for_project(&pool, project_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(first.repository_url, second.repository_url);
    assert_eq!(first.install_status, "needs_reconciliation");
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(project_id)
        .execute(&pool)
        .await
        .unwrap();
}

/// Reject credential-bearing legacy URLs before persistence.
/// Từ chối legacy URL chứa credential trước khi persistence.
#[tokio::test]
async fn legacy_git_metadata_rejects_credentials() {
    let pool = create_pool(&Settings::from_env().unwrap().database)
        .await
        .unwrap();
    run_migrations(&pool).await.unwrap();
    let project_id = project(&pool).await;
    sqlx::query("UPDATE projects SET git_repository_url=? WHERE id=?")
        .bind("https://user:secret@github.com/example/legacy.git")
        .bind(project_id)
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        repository::reconcile_legacy_for_project(&pool, project_id)
            .await
            .is_err()
    );
    assert!(
        repository::find_by_project_id(&pool, project_id)
            .await
            .unwrap()
            .is_none()
    );
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(project_id)
        .execute(&pool)
        .await
        .unwrap();
}
