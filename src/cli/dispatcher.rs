//! Route CLI operations to their shared command handlers and report safe failures.
//! Điều phối thao tác CLI tới handler dùng chung và báo lỗi an toàn.

use crate::cli::command::CliCommand;

/// Dispatch CLI commands to their handlers.
/// Phân phối command CLI tới handler tương ứng.
pub async fn dispatch(command: CliCommand) {
    match command {
        CliCommand::Setup { no_start } => {
            let root = std::env::current_dir();
            let result = match root {
                Ok(root) => crate::modules::distribution::setup(&root, no_start).await,
                Err(error) => Err(error.into()),
            };
            if let Err(error) = result {
                eprintln!("Setup failed: {error}");
                std::process::exit(1);
            }
        }
        CliCommand::Release { version, dry_run } => {
            if let Err(error) = crate::modules::distribution::release(&version, dry_run) {
                eprintln!("Release failed: {error}");
                std::process::exit(1);
            }
        }
        CliCommand::Update { version, check } => {
            if let Err(error) = crate::modules::distribution::update(version, check).await {
                eprintln!("Update failed: {error}");
                std::process::exit(1);
            }
        }
        CliCommand::Rollback { version } => {
            if let Err(error) = crate::modules::distribution::rollback(version).await {
                eprintln!("Rollback failed: {error}");
                std::process::exit(1);
            }
        }
        CliCommand::DistributionLayout => println!("installation-root-v1"),
        CliCommand::DistributionSchema => println!(
            "{}",
            crate::infrastructure::database::migration::schema_fingerprint()
        ),
        CliCommand::DistributionVerifySchema => {
            let result = async {
                let settings = crate::config::ControlPlaneSettings::load()?;
                let pool = crate::infrastructure::database::create_pool(&settings.database)
                    .await
                    .map_err(|_| "Database connection failed (redacted)")?;
                let result =
                    crate::infrastructure::database::migration::verify_migrations(&pool).await;
                pool.close().await;
                result.map_err(|_| "Installed database does not match release migrations")?;
                Ok::<(), Box<dyn std::error::Error>>(())
            }
            .await;
            if let Err(error) = result {
                eprintln!("Schema check failed: {error}");
                std::process::exit(1);
            }
        }

        CliCommand::Chat {
            project_id,
            session_id,
            command,
        } => {
            if let Err(error) =
                crate::cli::commands::chat_session::execute(project_id, session_id, command).await
            {
                eprintln!("Chat session failed: {error}");
                std::process::exit(1);
            }
        }
        CliCommand::Auth { command } => {
            if let Err(error) = crate::cli::commands::auth::execute(command).await {
                eprintln!("Login failed: {error}");
                std::process::exit(1);
            }
        }
        CliCommand::NativeHostChild => {
            if crate::modules::agent::acceptance::supervisor::child_entry()
                .await
                .is_err()
            {
                eprintln!("native_host_rejected");
                std::process::exit(1);
            }
        }
        CliCommand::AgentMcpBridge => {
            if crate::modules::mcp::agent_session::run_bridge()
                .await
                .is_err()
            {
                eprintln!("MCP bridge session unavailable");
                std::process::exit(1);
            }
        }
        CliCommand::Agent { command } => {
            if let Err(error) = crate::cli::commands::agent::execute(command).await {
                eprintln!("Agent command failed: {error}");
                std::process::exit(1);
            }
        }
        CliCommand::Project { command } => {
            if let Err(error) = crate::cli::commands::project::execute(command).await {
                eprintln!("Project command failed: {error}");
                std::process::exit(1);
            }
        }
        CliCommand::Skills { command } => {
            if let Err(error) = crate::cli::commands::skills::execute(command).await {
                eprintln!("Skills command failed: {error}");
                std::process::exit(1);
            }
        }
        CliCommand::McpServer {
            project_root,
            project_id,
        } => {
            if let Err(error) = crate::cli::commands::mcp::execute(project_root, project_id).await {
                eprintln!("MCP server failed: {error}");
                std::process::exit(1);
            }
        }
        CliCommand::Mcp { command } => {
            if let Err(error) = crate::cli::commands::mcp::execute_command(command).await {
                eprintln!("MCP CLI command failed: {error}");
                std::process::exit(1);
            }
        }
        CliCommand::Git { command } => {
            if let Err(error) = crate::cli::commands::git::execute(command).await {
                eprintln!("Git command failed: {error}");
                std::process::exit(1);
            }
        }
        CliCommand::Worker { project_id } => {
            if let Err(error) = crate::cli::commands::worker::execute(project_id).await {
                eprintln!("Worker command failed: {error}");
                std::process::exit(1);
            }
        }
        CliCommand::Server { command } => {
            if let Err(error) = crate::cli::commands::server::execute(command) {
                eprintln!("Server command failed: {error}");
                std::process::exit(1);
            }
        }
        CliCommand::Start => {
            if let Err(error) = crate::cli::commands::server::execute(Some(
                crate::cli::command::ServerCommand::Start,
            )) {
                eprintln!("Server start failed: {error}");
                std::process::exit(1);
            }
        }
        CliCommand::Restart => {
            if let Err(error) = crate::cli::commands::server::execute(Some(
                crate::cli::command::ServerCommand::Restart,
            )) {
                eprintln!("Server restart failed: {error}");
                std::process::exit(1);
            }
        }
        CliCommand::Stop => {
            if let Err(error) = crate::cli::commands::server::execute(Some(
                crate::cli::command::ServerCommand::Stop,
            )) {
                eprintln!("Server stop failed: {error}");
                std::process::exit(1);
            }
        }

        CliCommand::Migrate => {
            if let Err(error) = crate::cli::commands::migrate::execute().await {
                eprintln!("Migration failed: {error}");
                std::process::exit(1);
            }
        }

        CliCommand::InstallBin { force } => {
            if let Err(error) = crate::cli::commands::install_bin::execute(force) {
                eprintln!("Binary installation failed: {error}");
                std::process::exit(1);
            }
        }

        CliCommand::Status => {
            println!("Status command is not implemented yet.");
        }

        CliCommand::Version => {
            crate::cli::commands::version::execute();
        }
    }
}
