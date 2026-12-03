//! CLI adapter for project-scoped Git metadata installation.
//! Adapter CLI cho cài metadata Git theo project.

use std::path::PathBuf;

use crate::{
    cli::command::GitCommand,
    config::Settings,
    infrastructure::database::pool::create_pool,
    modules::{
        files::service::FileService,
        git::{model::GitInstallOptions, repository::SqlxGitMetadataStore, service::GitService},
    },
};

/// Execute a Git CLI command after resolving the registered project root.
/// Thực thi Git CLI sau khi resolve project root đã đăng ký.
pub async fn execute(command: GitCommand) -> Result<(), Box<dyn std::error::Error>> {
    let GitCommand::Install {
        project_id,
        remote,
        remote_name,
        branch,
        json,
        dry_run,
        yes,
    } = command;
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    let files = FileService::new(pool.clone());
    let project_id =
        super::project::resolve_project_id_for_option(project_id, &pool, &files).await?;
    let root: String =
        sqlx::query_scalar("SELECT root_path FROM projects WHERE id=? AND is_active=TRUE LIMIT 1")
            .bind(project_id)
            .fetch_optional(&pool)
            .await?
            .ok_or("Project not found or inactive")?;
    let root = std::fs::canonicalize(PathBuf::from(root))?;
    let service = GitService::new(project_id, root)?;
    let store = SqlxGitMetadataStore { pool: &pool };
    let result = service
        .install_with_store(
            &GitInstallOptions {
                remote,
                remote_name,
                branch,
                dry_run,
                yes,
            },
            &store,
        )
        .await?;
    if json {
        println!("{}", serde_json::to_string_pretty(&result)?);
    } else {
        println!(
            "Project: {}\nRoot: {}\nGit status: {}\nAction: project-local metadata only\nMutated: {}",
            result.project_id, result.root, result.status, result.mutated
        );
    }
    Ok(())
}
