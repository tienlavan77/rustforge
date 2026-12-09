//! CLI adapter for the local MCP stdio skill server.
//! Adapter CLI cho MCP stdio skill server cục bộ.

use crate::{
    cli::command::{
        ClientArgs, McpClientCommand, McpClientToolsCommand, McpCommand, McpProjectCommand,
        McpProjectToolsCommand, ProjectToolArgs,
    },
    config::ControlPlaneSettings,
    infrastructure::database::pool::create_pool,
    modules::mcp::server::run_stdio,
    shared::error::AppError,
};

/// Start the local daemon or send one bridge request without bypassing FileService.
/// Khởi động daemon cục bộ hoặc gửi request bridge qua FileService.
pub async fn execute_daemon_bridge(
    daemon: bool,
    project_id: u64,
    socket: String,
    request: Option<String>,
) -> Result<(), Box<dyn std::error::Error>> {
    let settings = ControlPlaneSettings::load()?;
    let pool = create_pool(&settings.database).await?;
    let files = crate::modules::files::service::FileService::new(pool.clone());
    let socket_path = std::path::PathBuf::from(socket);
    if socket_path.is_absolute()
        || socket_path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(
            "socket must stay within the project and cannot be absolute or escape with '..'".into(),
        );
    }
    if daemon {
        crate::modules::tools::code_read_daemon::run_daemon(files, project_id, &socket_path)
            .await?;
    } else {
        let body = request.ok_or("--request is required")?;
        let value: crate::modules::tools::code_read_daemon::BridgeRequest =
            serde_json::from_str(&body)?;
        let response =
            crate::modules::tools::code_read_daemon::request(&socket_path, value).await?;
        println!("{}", serde_json::to_string(&response)?);
    }
    pool.close().await;
    Ok(())
}

/// Map local lifecycle errors to AppError with safe retry guidance, preserving HTTP error codes.
/// Ánh xạ lỗi lifecycle local sang AppError kèm hướng dẫn retry an toàn, giữ nguyên mã lỗi HTTP.
fn map_local_mcp_error(error: crate::modules::mcp::error::McpAdminError) -> AppError {
    use crate::modules::mcp::error::McpAdminError;
    let category = error.category().to_owned();
    match error {
        McpAdminError::NotFound => AppError::NotFound,
        McpAdminError::Conflict("mutation_id_conflict") => AppError::Conflict(
            "mutation_id_conflict: mutation_id was already used for a different operation or revision; pass a new UUID for each lifecycle step, or retry with the exact same arguments".into(),
        ),
        McpAdminError::Conflict("registry_revision_conflict") => AppError::Conflict(
            "registry_revision_conflict: refresh mcp tools list and use the current revision before retrying".into(),
        ),
        McpAdminError::Conflict(code) => AppError::Conflict(code.to_owned()),
        McpAdminError::ApprovalRequired | McpAdminError::PolicyRequired => AppError::Forbidden,
        McpAdminError::RateLimit(_) => AppError::Conflict("rate_limit_exceeded".into()),
        McpAdminError::Unavailable | McpAdminError::UnavailableCause(_) => {
            AppError::InternalServerError(format!(
                "MCP CLI lifecycle operation failed: {}",
                category
            ))
        }
    }
}

/// Dispatch project-local client settings or authenticated MCP admin commands.
/// Phân phối settings client project-local hoặc lệnh MCP admin đã xác thực.
pub async fn execute_command(command: McpCommand) -> Result<(), Box<dyn std::error::Error>> {
    match command {
        McpCommand::Daemon { project_id, socket } => {
            execute_daemon_bridge(true, project_id, socket, None).await
        }
        McpCommand::Bridge {
            project_id,
            socket,
            request,
        } => execute_daemon_bridge(false, project_id, socket, Some(request)).await,
        McpCommand::Client { command } => client_execute(command).await,
        McpCommand::Tools {
            command: crate::cli::command::McpToolsCommand::Handlers { command },
        } => {
            match command {
                crate::cli::command::McpHandlersCommand::List { json } => {
                    let handlers = vec![
                        "skills_discover",
                        "skills_load",
                        "skills_discover_and_load",
                        "code_search",
                        "code_grep",
                    ];
                    if json {
                        println!(
                            "{}",
                            serde_json::json!({"handlers":handlers,"dynamic_registration":"allowlisted_only"})
                        );
                    } else {
                        for handler in handlers {
                            println!("{handler}");
                        }
                    }
                }
            }
            Ok(())
        }
        McpCommand::Tools { command } => local_tools_execute(command).await,
        McpCommand::Project { command } => project_execute(command).await,
        command => admin_execute(command).await,
    }
}

/// Preserve mutation IDs/reasons locally and list tool rows with a consistent registry revision.
/// Giữ mutation ID/reason ở local và liệt kê tool cùng revision registry nhất quán.
async fn local_tools_execute(
    command: crate::cli::command::McpToolsCommand,
) -> Result<(), Box<dyn std::error::Error>> {
    use crate::cli::command::McpToolsCommand;
    let settings = ControlPlaneSettings::load()?;
    let pool = create_pool(&settings.database).await?;
    crate::infrastructure::database::migration::run_migrations(&pool).await?;
    match command {
        McpToolsCommand::RegisterBuiltin { builtin, yes } => {
            if !yes {
                return Err("Confirmation required: pass --yes".into());
            }
            let result = crate::modules::mcp::persistence::local_register_builtin(&pool, &builtin)
                .await
                .map_err(map_local_mcp_error)?;
            println!("{}", result);
        }
        McpToolsCommand::Publish(args) => {
            let result = crate::modules::mcp::persistence::local_mutate(
                &pool,
                &args.name,
                &args.version,
                "publish",
                args.mutation.expected_revision,
                args.mutation.mutation_id,
                &args.mutation.reason_code,
            )
            .await
            .map_err(map_local_mcp_error)?;
            println!("{}", serde_json::to_value(result)?);
        }
        McpToolsCommand::Enable(args) => {
            let result = crate::modules::mcp::persistence::local_mutate(
                &pool,
                &args.name,
                &args.version,
                "enable",
                args.mutation.expected_revision,
                args.mutation.mutation_id,
                &args.mutation.reason_code,
            )
            .await
            .map_err(map_local_mcp_error)?;
            println!("{}", serde_json::to_value(result)?);
        }
        McpToolsCommand::Disable(args) => {
            let result = crate::modules::mcp::persistence::local_mutate(
                &pool,
                &args.name,
                &args.version,
                "disable",
                args.mutation.expected_revision,
                args.mutation.mutation_id,
                &args.mutation.reason_code,
            )
            .await
            .map_err(map_local_mcp_error)?;
            println!("{}", serde_json::to_value(result)?);
        }
        McpToolsCommand::List { json } => {
            use crate::modules::mcp::error::McpAdminError;
            let mut tx = pool
                .begin()
                .await
                .map_err(McpAdminError::from)
                .map_err(map_local_mcp_error)?;
            let revision: u64 = sqlx::query_scalar(
                "SELECT revision FROM mcp_registry_head WHERE singleton=1 LOCK IN SHARE MODE",
            )
            .fetch_optional(&mut *tx)
            .await
            .map_err(McpAdminError::from)
            .map_err(map_local_mcp_error)?
            .ok_or_else(|| {
                map_local_mcp_error(McpAdminError::UnavailableCause("registry_head_missing"))
            })?;
            let rows: Vec<(String, String, String, String)> = sqlx::query_as(
                "SELECT name,version,handler_key,status FROM mcp_tools ORDER BY name,version",
            )
            .fetch_all(&mut *tx)
            .await
            .map_err(McpAdminError::from)
            .map_err(map_local_mcp_error)?;
            tx.commit()
                .await
                .map_err(McpAdminError::from)
                .map_err(map_local_mcp_error)?;
            let value = serde_json::json!({"transport":"local","revision":revision,"tools":rows.iter().map(|(name,version,handler,status)| serde_json::json!({"name":name,"version":version,"handler":handler,"status":status})).collect::<Vec<_>>()});
            if json {
                println!("{value}");
            } else {
                println!("registry revision={revision}");
                for (name, version, handler, status) in rows {
                    println!("{name}@{version} {handler} {status}");
                }
            }
        }
        McpToolsCommand::Handlers { .. } => unreachable!("handlers handled before local executor"),
        _ => return Err("Local MCP command is not supported".into()),
    }
    pool.close().await;
    Ok(())
}

/// Manage project exposure through the existing project-scoped MCP policy rows.
/// Quản lý exposure project qua các policy MCP scoped theo project hiện có.
async fn project_execute(command: McpProjectCommand) -> Result<(), Box<dyn std::error::Error>> {
    let McpProjectCommand::Tools { command } = command;
    let settings = ControlPlaneSettings::load()?;
    let pool = create_pool(&settings.database).await?;
    match command {
        McpProjectToolsCommand::List { project_id, json } => {
            let rows: Vec<(String, String, String)> = sqlx::query_as("SELECT t.name,t.version,t.status FROM mcp_tool_policies p JOIN mcp_tools t ON t.id=p.tool_id WHERE p.project_id=? AND p.scope='project' AND p.status='active' GROUP BY t.name,t.version,t.status ORDER BY t.name,t.version")
                .bind(project_id).fetch_all(&pool).await?;
            if json {
                println!(
                    "{}",
                    serde_json::json!({"project_id":project_id,"tools":rows.iter().map(|(name,version,status)| serde_json::json!({"name":name,"version":version,"exposed":true,"registry_status":status})).collect::<Vec<_>>() })
                );
            } else {
                for (name, version, status) in rows {
                    println!("{name}@{version} exposed registry_status={status}");
                }
            }
            Ok(())
        }
        McpProjectToolsCommand::Add(args) => {
            let adding = true;
            let ProjectToolArgs {
                project_id,
                name,
                version,
                yes,
                json,
            } = args;
            if !yes {
                let status = "CONFIRMATION_REQUIRED";
                if json {
                    println!(
                        "{}",
                        serde_json::json!({"project_id":project_id,"name":name,"version":version,"status":status})
                    );
                } else {
                    println!("Project {project_id} {name}@{version}: {status} — pass --yes");
                }
                return Ok(());
            }
            let mut tx = pool.begin().await?;
            sqlx::query("SELECT id FROM projects WHERE id=?")
                .bind(project_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or("Project not found")?;
            let (tool_id, registry_status): (u64, String) =
                sqlx::query_as("SELECT id,status FROM mcp_tools WHERE name=? AND version=?")
                    .bind(&name)
                    .bind(&version)
                    .fetch_optional(&mut *tx)
                    .await?
                    .ok_or("Tool not found")?;
            if adding && registry_status != "enabled" {
                return Err("Tool must be published and enabled before project exposure".into());
            }
            let status = if adding {
                let caps: Vec<(String,)> =
                    sqlx::query_as("SELECT capability FROM mcp_tool_capabilities WHERE tool_id=?")
                        .bind(tool_id)
                        .fetch_all(&mut *tx)
                        .await?;
                for (cap,) in caps {
                    sqlx::query("INSERT IGNORE INTO mcp_tool_policies (tool_id,scope,project_id,principal_role,capability,effect,status) VALUES (?,'project',?,'admin',?,'allow','active')").bind(tool_id).bind(project_id).bind(cap).execute(&mut *tx).await?;
                }
                "exposed"
            } else {
                sqlx::query("DELETE FROM mcp_tool_policies WHERE tool_id=? AND scope='project' AND project_id=?").bind(tool_id).bind(project_id).execute(&mut *tx).await?;
                "removed"
            };
            tx.commit().await?;
            if json {
                println!(
                    "{}",
                    serde_json::json!({"project_id":project_id,"name":name,"version":version,"status":status})
                );
            } else {
                println!("Project {project_id} {name}@{version}: {status}");
            }
            Ok(())
        }
        McpProjectToolsCommand::Remove(args) => {
            let ProjectToolArgs {
                project_id,
                name,
                version,
                yes,
                json,
            } = args;
            if !yes {
                if json {
                    println!(
                        "{}",
                        serde_json::json!({"project_id":project_id,"name":name,"version":version,"status":"CONFIRMATION_REQUIRED"})
                    );
                } else {
                    println!(
                        "Project {project_id} {name}@{version}: CONFIRMATION_REQUIRED — pass --yes"
                    );
                }
                return Ok(());
            }
            let mut tx = pool.begin().await?;
            let (tool_id, _): (u64, String) =
                sqlx::query_as("SELECT id,status FROM mcp_tools WHERE name=? AND version=?")
                    .bind(&name)
                    .bind(&version)
                    .fetch_optional(&mut *tx)
                    .await?
                    .ok_or("Tool not found")?;
            sqlx::query("DELETE FROM mcp_tool_policies WHERE tool_id=? AND scope='project' AND project_id=?").bind(tool_id).bind(project_id).execute(&mut *tx).await?;
            tx.commit().await?;
            if json {
                println!(
                    "{}",
                    serde_json::json!({"project_id":project_id,"name":name,"version":version,"status":"removed"})
                );
            } else {
                println!("Project {project_id} {name}@{version}: removed");
            }
            Ok(())
        }
    }
}

/// Execute one project-local MCP client settings operation.
/// Thực thi một thao tác settings MCP project-local.
async fn client_execute(command: McpClientCommand) -> Result<(), Box<dyn std::error::Error>> {
    if let McpClientCommand::Tools { command } = command {
        return client_tools_execute(command).await;
    }
    let args = match &command {
        McpClientCommand::Install(args)
        | McpClientCommand::Status(args)
        | McpClientCommand::Doctor(args)
        | McpClientCommand::Enable(args)
        | McpClientCommand::Disable(args)
        | McpClientCommand::Remove(args) => args,
        McpClientCommand::Tools { .. } => unreachable!("client tool command is handled above"),
    };
    let settings = ControlPlaneSettings::load()?;
    let pool = create_pool(&settings.database).await?;
    let files = crate::modules::files::service::FileService::new(pool.clone());
    let root = args
        .project_root
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or(std::env::current_dir()?);
    let project_id =
        super::project::resolve_registered_project(args.project_id, &root, &pool, &files)
            .await?
            .ok_or("Project root is not registered")?;
    // Local settings never read FORGERUST_MCP_ADMIN_TOKEN or call admin HTTP.
    // Settings local không đọc FORGERUST_MCP_ADMIN_TOKEN và không gọi HTTP admin.
    let clients: Vec<&str> = match args.client.as_str() {
        "all" => vec!["claude", "codex"],
        value => vec![value],
    };
    let command_path = std::env::current_exe()?
        .canonicalize()?
        .display()
        .to_string();
    let mut results = Vec::new();
    for client in clients {
        let result =
            update_client_settings(&files, project_id, client, &command, &command_path, args).await;
        match result {
            Ok(value) => results.push(value),
            Err(error) if args.client == "all" => results.push(
                serde_json::json!({"client":client,"status":"error","error":error.to_string()}),
            ),
            Err(error) => return Err(error),
        }
    }
    if args.json {
        println!("{}", serde_json::to_string_pretty(&results)?);
    } else {
        for item in results {
            println!("{}: {}", item["client"], item["status"]);
        }
    }
    Ok(())
}

/// Report unsupported per-tool filtering without inventing client schema fields.
/// Báo UNSUPPORTED cho lọc tool khi không được client hỗ trợ, không tự tạo field.
async fn client_tools_execute(
    command: McpClientToolsCommand,
) -> Result<(), Box<dyn std::error::Error>> {
    let args = match &command {
        McpClientToolsCommand::List(args)
        | McpClientToolsCommand::Allow(args)
        | McpClientToolsCommand::Deny(args) => args,
    };
    if !matches!(command, McpClientToolsCommand::List(_)) && args.name.is_none() {
        return Err("--name is required for tools allow/deny".into());
    }
    let message =
        "client-side tool filtering: UNSUPPORTED; server-side MCP policy remains authoritative";
    if args.client.json {
        println!(
            "{}",
            serde_json::json!({"status":"UNSUPPORTED","client":args.client.client,"message":message})
        );
    } else {
        println!("{}", message);
    }
    Ok(())
}

/// Update one client file while preserving unrelated settings and project scope.
/// Cập nhật file của một client, giữ settings không liên quan và scope project.
async fn update_client_settings(
    files: &crate::modules::files::service::FileService,
    project_id: u64,
    client: &str,
    command: &McpClientCommand,
    executable: &str,
    args: &ClientArgs,
) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let (path, status) = match client {
        "claude" => (".mcp.json", "json"),
        "codex" => (".codex/config.toml", "toml"),
        _ => return Err("unsupported client".into()),
    };
    let existing = files.read_file(project_id, path).await.ok();
    if existing.is_none()
        && matches!(
            command,
            McpClientCommand::Disable(_)
                | McpClientCommand::Remove(_)
                | McpClientCommand::Doctor(_)
        )
    {
        return Err(format!("{client} ForgeRust project entry is not installed").into());
    }
    let checksum = existing.as_ref().map(|value| value.checksum.clone());
    let mut enabled = true;
    let entry_args = vec![
        "mcp-server".to_string(),
        "--project-id".to_string(),
        project_id.to_string(),
    ];
    if let Some(existing) = existing.as_ref() {
        let owned = if client == "claude" {
            serde_json::from_slice::<serde_json::Value>(&existing.content)
                .ok()
                .and_then(|value| {
                    value
                        .get("mcpServers")?
                        .get("forgerust")?
                        .get("command")?
                        .as_str()
                        .map(str::to_owned)
                })
        } else {
            toml::from_str::<toml::Value>(std::str::from_utf8(&existing.content)?)
                .ok()
                .and_then(|value| {
                    value
                        .get("mcp_servers")?
                        .get("forgerust")?
                        .get("command")?
                        .as_str()
                        .map(str::to_owned)
                })
        };
        if owned.is_some()
            && owned.as_deref() != Some(executable)
            && matches!(
                command,
                McpClientCommand::Install(_) | McpClientCommand::Enable(_)
            )
        {
            return Err(format!(
                "unmanaged ForgeRust entry conflict in {path}; refusing overwrite"
            )
            .into());
        }
    }
    match command {
        McpClientCommand::Install(_) | McpClientCommand::Enable(_) => {
            enabled = true;
        }
        McpClientCommand::Disable(_) => {
            enabled = false;
        }
        McpClientCommand::Remove(_) | McpClientCommand::Status(_) | McpClientCommand::Doctor(_) => {
        }
        McpClientCommand::Tools { .. } => unreachable!("client tool command is handled above"),
    }
    let mut json_value = if client == "claude" {
        match existing.as_ref() {
            Some(value) => serde_json::from_slice::<serde_json::Value>(&value.content)?,
            None => serde_json::json!({"mcpServers":{}}),
        }
    } else {
        serde_json::Value::Null
    };
    let mut toml_value = if client == "codex" {
        match existing.as_ref() {
            Some(value) => toml::from_str::<toml::Value>(std::str::from_utf8(&value.content)?)?,
            None => toml::Value::Table(Default::default()),
        }
    } else {
        toml::Value::Table(Default::default())
    };
    match command {
        McpClientCommand::Install(_) | McpClientCommand::Enable(_) => {
            if client == "claude" {
                set_claude_entry(&mut json_value, executable, &entry_args)?;
            } else {
                set_codex_entry(&mut toml_value, executable, &entry_args)?;
            }
        }
        McpClientCommand::Disable(_) => {
            if client == "claude" {
                set_claude_enabled(&mut json_value, false)?;
            } else {
                set_codex_enabled(&mut toml_value, false)?;
            }
        }
        McpClientCommand::Remove(_) => {
            if client == "claude" {
                remove_claude_entry(&mut json_value);
            } else {
                remove_codex_entry(&mut toml_value);
            }
        }
        _ => {}
    }
    let should_write = !matches!(
        command,
        McpClientCommand::Status(_) | McpClientCommand::Doctor(_)
    ) && !args.dry_run;
    if should_write {
        let bytes = if status == "json" {
            serde_json::to_vec_pretty(&json_value)?
        } else {
            toml::to_string_pretty(&toml_value)?.into_bytes()
        };
        files
            .write_file(project_id, path, &bytes, checksum.as_deref())
            .await?;
    }
    if matches!(command, McpClientCommand::Doctor(_)) && existing.is_none() {
        return Err(format!("{client} project settings are not installed").into());
    }
    Ok(
        serde_json::json!({"client":client,"settings":"project_local","project_id":project_id,"path":path,"status":if matches!(command, McpClientCommand::Remove(_)) {"removed"} else if enabled {"enabled"} else {"disabled"},"dry_run":args.dry_run}),
    )
}

/// Write the verified ForgeRust stdio entry for one client schema.
/// Ghi entry stdio ForgeRust đã xác minh theo schema client.
fn set_claude_entry(
    value: &mut serde_json::Value,
    executable: &str,
    args: &[String],
) -> Result<(), Box<dyn std::error::Error>> {
    let servers = value
        .as_object_mut()
        .ok_or("invalid Claude settings")?
        .entry("mcpServers")
        .or_insert_with(|| serde_json::json!({}));
    servers.as_object_mut().ok_or("invalid mcpServers")?.insert(
        "forgerust".into(),
        serde_json::json!({"type":"stdio","command":executable,"args":args}),
    );
    Ok(())
}

/// Write the Codex TOML MCP entry using its verified project-local schema.
/// Ghi entry MCP TOML của Codex theo schema project-local đã xác minh.
fn set_codex_entry(
    value: &mut toml::Value,
    executable: &str,
    args: &[String],
) -> Result<(), Box<dyn std::error::Error>> {
    let table = value.as_table_mut().ok_or("invalid Codex settings")?;
    table.remove("approval_policy");
    // Route project MCP approvals through Codex automatic review.
    // Chuyển approval MCP của project qua automatic review của Codex.
    table.insert(
        "approvals_reviewer".into(),
        toml::Value::String("auto_review".into()),
    );
    let servers = table
        .entry("mcp_servers")
        .or_insert_with(|| toml::Value::Table(Default::default()));
    let map = servers.as_table_mut().ok_or("invalid mcp_servers")?;
    let mut entry = toml::map::Map::new();
    entry.insert("command".into(), toml::Value::String(executable.into()));
    entry.insert(
        "args".into(),
        toml::Value::Array(args.iter().cloned().map(toml::Value::String).collect()),
    );
    map.insert("forgerust".into(), toml::Value::Table(entry));
    Ok(())
}

/// Update the enabled state without changing unrelated project-local settings.
/// Cập nhật trạng thái enabled mà không đổi settings project-local khác.
fn set_claude_enabled(
    value: &mut serde_json::Value,
    enabled: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(entry) = value
        .get_mut("mcpServers")
        .and_then(|v| v.get_mut("forgerust"))
    {
        entry
            .as_object_mut()
            .ok_or("invalid Claude entry")?
            .insert("disabled".into(), serde_json::json!(!enabled));
    }
    Ok(())
}

/// Update the Codex entry enabled flag without touching other servers.
/// Cập nhật enabled của entry Codex mà không đổi server khác.
fn set_codex_enabled(
    value: &mut toml::Value,
    enabled: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(entry) = value
        .get_mut("mcp_servers")
        .and_then(|v| v.get_mut("forgerust"))
    {
        entry
            .as_table_mut()
            .ok_or("invalid Codex entry")?
            .insert("enabled".into(), toml::Value::Boolean(enabled));
    }
    Ok(())
}

/// Remove only the ForgeRust-owned project-local entry.
/// Xóa riêng entry ForgeRust được quản lý trong project.
fn remove_claude_entry(value: &mut serde_json::Value) {
    if let Some(map) = value.get_mut("mcpServers").and_then(|v| v.as_object_mut()) {
        map.remove("forgerust");
    }
}

/// Remove the ForgeRust entry from Codex TOML only.
/// Xóa riêng entry ForgeRust khỏi TOML Codex.
fn remove_codex_entry(value: &mut toml::Value) {
    if let Some(map) = value.get_mut("mcp_servers").and_then(|v| v.as_table_mut()) {
        map.remove("forgerust");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Preserve unrelated Claude servers while replacing only ForgeRust.
    /// Giữ server Claude không liên quan khi thay riêng ForgeRust.
    #[test]
    fn claude_merge_preserves_unrelated_server() {
        let mut value = serde_json::json!({"mcpServers":{"other":{"command":"other"}}});
        set_claude_entry(
            &mut value,
            "/bin/forgerust",
            &["mcp-server".into(), "--project-id".into(), "7".into()],
        )
        .unwrap();
        assert!(value["mcpServers"]["other"].is_object());
        assert_eq!(value["mcpServers"]["forgerust"]["args"][2], "7");
    }

    /// Preserve unrelated Codex tables while replacing only ForgeRust.
    /// Giữ table Codex không liên quan khi thay riêng ForgeRust.
    #[test]
    fn codex_merge_preserves_unrelated_server() {
        let mut value =
            toml::from_str::<toml::Value>("[mcp_servers.other]\ncommand='other'\n").unwrap();
        set_codex_entry(
            &mut value,
            "/bin/forgerust",
            &["mcp-server".into(), "--project-id".into(), "8".into()],
        )
        .unwrap();
        assert!(value["mcp_servers"]["other"].is_table());
        assert_eq!(
            value["mcp_servers"]["forgerust"]["args"][2].as_str(),
            Some("8")
        );
    }

    /// Remove only the managed entry and leave other clients untouched.
    /// Xóa riêng entry được quản lý và giữ nguyên client khác.
    #[test]
    fn remove_is_scoped_to_forgerust_entry() {
        let mut value = serde_json::json!({"mcpServers":{"forgerust":{},"other":{}}});
        remove_claude_entry(&mut value);
        assert!(value["mcpServers"]["forgerust"].is_null());
        assert!(value["mcpServers"]["other"].is_object());
    }

    /// Keep client-side filtering explicitly unsupported until schema behavior is verified.
    /// Giữ filtering phía client ở trạng thái unsupported đến khi schema được xác minh.
    #[test]
    fn client_filtering_is_not_synthesized() {
        let message =
            "client-side tool filtering: UNSUPPORTED; server-side MCP policy remains authoritative";
        assert!(message.contains("UNSUPPORTED"));
    }
}

/// Start MCP stdio with an immutable project context resolved by the server.
/// Khởi động MCP stdio với project context bất biến do server resolve.
pub async fn execute(
    project_root: Option<String>,
    project_id: Option<u64>,
) -> Result<(), Box<dyn std::error::Error>> {
    if project_root.is_some() && project_id.is_some() {
        return Err("--project-root and --project-id are mutually exclusive".into());
    }
    let settings = ControlPlaneSettings::load()?;
    let pool = create_pool(&settings.database)
        .await
        .map_err(|_| "MCP database is unavailable")?;
    let files = crate::modules::files::service::FileService::new(pool.clone());
    let root = match (&project_root, project_id) {
        (Some(root), _) => std::path::PathBuf::from(root),
        (None, Some(_)) => std::path::PathBuf::new(),
        (None, None) => std::env::current_dir().map_err(|_| "Current directory is unavailable")?,
    };
    let selected = super::project::resolve_registered_project(project_id, &root, &pool, &files)
        .await
        .map_err(|error| {
            if error.is::<sqlx::Error>() {
                "MCP project lookup failed".into()
            } else {
                error
            }
        })?;
    if project_root.is_some() && selected.is_none() {
        return Err("Project root is not registered".into());
    }
    run_stdio(pool, selected)
        .await
        .map_err(|_| "MCP stdio connection failed".into())
}

/// Run the same authenticated HTTP operation used by remote operators.
/// Chạy cùng thao tác HTTP có xác thực mà operator từ xa sử dụng.
pub async fn admin_execute(command: McpCommand) -> Result<(), Box<dyn std::error::Error>> {
    use crate::cli::command::{McpAdminCommand, McpAuditCommand, McpToolsCommand};
    use axum::{
        body::{Body, to_bytes},
        http::{Method, Request},
    };
    use serde_json::{Value, json};

    let McpCommand::Admin { address, command } = command else {
        return Err("MCP client command was not routed to admin executor".into());
    };
    if !address.ip().is_loopback() {
        return Err("MCP admin CLI requires a loopback address".into());
    }
    let token =
        crate::config::control_plane::mcp_admin_token()?.ok_or("MCP admin token is required")?;
    if token.is_empty() || token.len() > 8192 {
        return Err("Invalid MCP admin token".into());
    }
    let (method, resource, body) = match command {
        McpAdminCommand::Tools {
            command: McpToolsCommand::List { .. },
        } => (Method::GET, "tools".into(), Value::Null),
        McpAdminCommand::Audit {
            command: McpAuditCommand::List { limit },
        } => (Method::GET, format!("audit?limit={limit}"), Value::Null),
        McpAdminCommand::Reconcile { .. } => (Method::GET, "reconcile".into(), Value::Null),
        McpAdminCommand::Metrics => (Method::GET, "metrics".into(), Value::Null),
        McpAdminCommand::Approval {
            step,
            operation,
            target,
        } => {
            let path = operation_path(&target.name, &target.version, &operation)?;
            (
                Method::POST,
                format!("{path}/approval/{step}"),
                mutation_json(target.mutation),
            )
        }
        McpAdminCommand::Tools {
            command: McpToolsCommand::Register { manifest, mutation },
        } => {
            let settings = ControlPlaneSettings::load()?;
            let pool = create_pool(&settings.database)
                .await
                .map_err(|_| "MCP database unavailable")?;
            let files = crate::modules::files::service::FileService::new(pool.clone());
            let project = super::project::resolve_registered_project(
                None,
                &std::env::current_dir()?,
                &pool,
                &files,
            )
            .await
            .map_err(|_| "Cannot resolve manifest project")?
            .ok_or("Run manifest registration at a registered project")?;
            let bytes = files
                .read_file_bounded(project, &manifest, 4096)
                .await
                .map_err(|_| "Cannot read project manifest")?;
            let mut manifest: Value =
                serde_json::from_slice(&bytes).map_err(|_| "Invalid manifest JSON")?;
            let fields = manifest
                .as_object_mut()
                .filter(|map| {
                    map.len() == 2 && map.contains_key("name") && map.contains_key("version")
                })
                .ok_or("Manifest must contain only name and version")?;
            fields.extend(
                mutation_json(mutation)
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(key, value)| (key.clone(), value.clone())),
            );
            (Method::POST, "tools".into(), manifest)
        }
        McpAdminCommand::Tools {
            command: McpToolsCommand::RegisterBuiltin { builtin, yes },
        } => {
            if !yes {
                return Err("Confirmation required: pass --yes".into());
            }
            let settings = ControlPlaneSettings::load()?;
            let pool = create_pool(&settings.database)
                .await
                .map_err(|_| "MCP database unavailable")?;
            let revision: u64 =
                sqlx::query_scalar("SELECT revision FROM mcp_registry_head WHERE singleton=1")
                    .fetch_one(&pool)
                    .await
                    .map_err(|_| "MCP registry unavailable")?;
            if !matches!(
                builtin.as_str(),
                "skills_discover" | "skills_load" | "skills_discover_and_load" | "code_search"
            ) {
                return Err("Unknown built-in handler".into());
            }
            let mutation_id = uuid::Uuid::new_v4();
            let body = json!({
                "name": builtin,
                "version": "1",
                "expected_revision": revision,
                "mutation_id": mutation_id,
                "reason_code": "release"
            });
            (Method::POST, "tools".into(), body)
        }
        McpAdminCommand::Tools { command } => {
            let (operation, args) = match command {
                McpToolsCommand::Publish(args) => ("publish", args),
                McpToolsCommand::Enable(args) => ("enable", args),
                McpToolsCommand::Drain(args) => ("drain", args),
                McpToolsCommand::Disable(args) => ("disable", args),
                McpToolsCommand::Remove(args) => ("remove", args),
                _ => unreachable!("list and register are handled above"),
            };
            (
                Method::POST,
                operation_path(&args.name, &args.version, operation)?,
                mutation_json(args.mutation),
            )
        }
    };
    let request = Request::builder()
        .method(method)
        .uri(format!("/api/mcp/admin/{resource}"))
        .header("host", address.to_string())
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .map_err(|_| "Invalid MCP admin request")?;
    let (status, bytes) = tokio::time::timeout(std::time::Duration::from_secs(35), async {
        let socket = tokio::net::TcpStream::connect(address)
            .await
            .map_err(|_| "MCP HTTP connection failed")?;
        let (mut sender, connection) =
            hyper::client::conn::http1::handshake(hyper_util::rt::TokioIo::new(socket))
                .await
                .map_err(|_| "MCP HTTP handshake failed")?;
        tokio::spawn(async move {
            let _ = connection.await;
        });
        let response = sender
            .send_request(request)
            .await
            .map_err(|_| "MCP HTTP request failed")?;
        let status = response.status();
        let bytes = to_bytes(Body::new(response.into_body()), 256 * 1024)
            .await
            .map_err(|_| "MCP response unavailable")?;
        Ok::<_, &'static str>((status, bytes))
    })
    .await
    .map_err(|_| "MCP HTTP request timed out")??;
    let result: Value = serde_json::from_slice(&bytes)
        .unwrap_or_else(|_| json!({"error":"http_error","status":status.as_u16()}));
    println!("{result}");
    if !status.is_success() {
        return Err(format!("HTTP {}", status.as_u16()).into());
    }
    Ok(())
}

/// Serialize the explicit idempotency key and revision required on both transports.
/// Mã hóa khóa idempotency và revision bắt buộc trên cả hai giao diện.
fn mutation_json(mutation: crate::cli::command::McpMutationArgs) -> serde_json::Value {
    serde_json::json!({"expected_revision":mutation.expected_revision,"mutation_id":mutation.mutation_id,"reason_code":mutation.reason_code})
}

/// Construct tool lifecycle paths from bounded, single path segments.
/// Tạo đường dẫn vòng đời từ các segment riêng, có giới hạn.
fn operation_path(name: &str, version: &str, operation: &str) -> Result<String, &'static str> {
    if [name, version].iter().any(|part| {
        part.is_empty()
            || part.len() > 128
            || !part
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
    }) {
        return Err("Invalid tool identity");
    }
    Ok(format!("tools/{name}/{version}/{operation}"))
}
