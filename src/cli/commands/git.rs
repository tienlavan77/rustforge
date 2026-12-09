//! CLI adapter for project-scoped Git metadata installation.
//! Adapter CLI cho cài metadata Git theo project.

use std::{
    io::{self, IsTerminal, Write},
    path::PathBuf,
};

use crate::{
    cli::command::GitCommand,
    config::ControlPlaneSettings,
    infrastructure::database::pool::create_pool,
    modules::{
        files::service::FileService,
        git::{model::GitInstallOptions, repository::SqlxGitMetadataStore, service::GitService},
    },
};

/// Execute Git installation for any registered project, including inactive projects.
/// Thực thi cài Git cho mọi project đã đăng ký, kể cả project inactive.
pub async fn execute(command: GitCommand) -> Result<(), Box<dyn std::error::Error>> {
    let GitCommand::Install {
        project_id,
        remote,
        remote_name,
        branch,
        json,
        dry_run,
        yes,
        inspect_user_ssh,
        ..
    } = command;
    let settings = ControlPlaneSettings::load()?;
    let pool = create_pool(&settings.database).await?;
    let files = FileService::new(pool.clone());
    let project_id =
        super::project::resolve_project_id_for_option(project_id, &pool, &files).await?;
    let root: String = sqlx::query_scalar("SELECT root_path FROM projects WHERE id=? LIMIT 1")
        .bind(project_id)
        .fetch_optional(&pool)
        .await?
        .ok_or("Project not found")?;
    let root = std::fs::canonicalize(PathBuf::from(root))?;
    let service = GitService::new(project_id, root)?;
    if inspect_user_ssh {
        let ssh = service.inspect_user_ssh().await?;
        if !dry_run {
            service.configure_user_ssh().await?;
        }
        if !json {
            println!("[git] ✓ SSH config inspected: {}", ssh);
        }
    }
    let store = SqlxGitMetadataStore { pool: &pool };
    let requested_remote_name = remote_name.clone();
    let requested_branch = branch.clone();
    if !json {
        println!("[git] ✓ Project resolved: {project_id}");
        println!("[git] ✓ Canonical root: {}", service_root(&service));
    }
    let progress = |stage: &str| {
        if !json {
            println!("[git] {stage}...");
        }
    };
    let mut result = service
        .install_with_store_progress(
            &GitInstallOptions {
                remote,
                remote_name,
                branch: branch.clone(),
                dry_run,
                yes,
            },
            &store,
            progress,
        )
        .await?;
    if !json
        && !dry_run
        && result.status == "already_initialized"
        && !result.remote_configured
        && std::io::stdin().is_terminal()
    {
        println!("[git] Existing repository has no configured remote");
        let prompted_remote = prompt_optional("Remote URL (blank to keep local-only): ")?;
        let prompted_branch = if branch.is_none() {
            prompt_optional("Default branch (blank to skip): ")?
        } else {
            requested_branch
        };
        if prompted_remote.is_some() || prompted_branch.is_some() {
            println!("[git] Applying requested repository configuration...");
            result = service
                .install_with_store_progress(
                    &GitInstallOptions {
                        remote: prompted_remote,
                        remote_name: requested_remote_name,
                        branch: prompted_branch,
                        dry_run: false,
                        yes: true,
                    },
                    &store,
                    progress,
                )
                .await?;
        }
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&result)?);
    } else {
        println!("[git] Completed: {}", result.status);
        println!(
            "Project: {}\nRoot: {}\nGit status: {}\nAction: project-local metadata only\nMutated: {}",
            result.project_id, result.root, result.status, result.mutated
        );
    }
    Ok(())
}

/// Return the verified root used by the Git service for progress output.
/// Trả root đã xác minh mà Git service sử dụng để hiển thị tiến trình.
fn service_root(service: &GitService) -> &str {
    service.root_for_display()
}

/// Prompt for optional interactive Git metadata without reading credentials.
/// Hỏi metadata Git tùy chọn mà không đọc credential.
fn prompt_optional(message: &str) -> Result<Option<String>, io::Error> {
    print!("{message}");
    io::stdout().flush()?;
    let mut input = String::new();
    io::stdin().read_line(&mut input)?;
    let value = input.trim().to_string();
    Ok((!value.is_empty()).then_some(value))
}
