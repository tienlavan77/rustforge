//! Folder scanner tests using the production FileService boundary.
//! Kiểm thử folder scanner qua boundary FileService production.

use forgerust::{
    config::Settings,
    infrastructure::database::{migration::run_migrations, pool::create_pool},
    modules::{files::service::FileService, skills::scanner::scan},
};
use sqlx::MySqlPool;
use uuid::Uuid;

/// Create a disposable project row whose files are managed by FileService.
/// Tạo project tạm có file được quản lý bởi FileService.
async fn project(pool: &MySqlPool) -> u64 {
    let name = format!("skill-scan-{}", Uuid::new_v4().simple());
    let root = std::env::temp_dir().join(&name);
    sqlx::query(
        "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES (?,?,?,FALSE,'stopped')",
    )
    .bind(&name)
    .bind(&name)
    .bind(root.to_string_lossy().as_ref())
    .execute(pool)
    .await
    .unwrap()
    .last_insert_id()
}

/// Scan valid and invalid skills without direct filesystem access or mutation.
/// Scan skill hợp lệ/lỗi mà không truy cập filesystem trực tiếp hoặc mutate ngoài boundary.
#[tokio::test]
async fn scans_valid_skill_and_keeps_invalid_result() -> Result<(), Box<dyn std::error::Error>> {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let project_id = project(&pool).await;
    let files = FileService::new(pool.clone());
    files.create_project_root(project_id).await?;
    files
        .write_file(
            project_id,
            "coder/SKILL.md",
            b"---\nname: Coder\ndescription: Rules\n---\n# Main\n",
            None,
        )
        .await?;
    files
        .write_file(project_id, "coder/references/rules.md", b"# Rules\n", None)
        .await?;
    files
        .write_file(
            project_id,
            "broken/SKILL.md",
            b"---\nname: Broken\n---\n",
            None,
        )
        .await?;

    let root = files.directory_path(project_id, "").await?;
    let results = scan(&files, project_id, &root).await?;
    assert_eq!(results.len(), 2);
    assert!(results.iter().any(|item| {
        item.parsed
            .as_ref()
            .is_some_and(|skill| skill.slug == "coder")
    }));
    assert!(results.iter().any(|item| item.error.is_some()));
    assert_eq!(results[0].relative_path, "broken");

    files.remove_project_root(project_id).await?;
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(project_id)
        .execute(&pool)
        .await?;
    Ok(())
}
