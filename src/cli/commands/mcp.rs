//! CLI adapter for the local MCP stdio skill server.
//! Adapter CLI cho MCP stdio skill server cục bộ.

use crate::{
    cli::command::McpCommand, config::Settings, infrastructure::database::pool::create_pool,
    modules::mcp::server::run_stdio,
};

/// Start MCP stdio with an immutable project context resolved by the server.
/// Khởi động MCP stdio với project context bất biến do server resolve.
pub async fn execute(
    project_root: Option<String>,
    project_id: Option<u64>,
) -> Result<(), Box<dyn std::error::Error>> {
    if project_root.is_some() && project_id.is_some() {
        return Err("--project-root and --project-id are mutually exclusive".into());
    }
    let settings = Settings::from_env().map_err(|_| "MCP configuration is invalid")?;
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

    let McpCommand::Admin { address, command } = command;
    if !address.ip().is_loopback() {
        return Err("MCP admin CLI requires a loopback address".into());
    }
    let token =
        std::env::var("FORGERUST_MCP_ADMIN_TOKEN").map_err(|_| "MCP admin token is required")?;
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
            let settings = Settings::from_env().map_err(|_| "MCP configuration is invalid")?;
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
