//! CLI workflows for registering projects, managing filesystem policies, and building code indexes.
//! Luồng CLI để đăng ký project, quản lý policy filesystem và xây dựng code index.

use std::{
    fs,
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
};

use crate::{
    cli::command::{ExcerptCommand, ExcludeCommand, IndexCommand, ProjectCommand},
    cli::project_context::{create_project_cli_pool, resolve_project_context},
    modules::{
        code_index::{
            job_queue::IndexJobQueue, parser_registry::ParserRegistry, scope::CodeIndexScope,
        },
        files::{excerpt, service::FileService},
        projects::{
            model::{CreateProjectInput, ProjectMetadata},
            service::{METADATA_PATH, create_project, validate_root_path},
        },
    },
    shared::error::AppError,
};

/// Execute the project CLI command.
/// Thực thi command quản lý project từ CLI.
pub async fn execute(command: ProjectCommand) -> Result<(), Box<dyn std::error::Error>> {
    match command {
        ProjectCommand::Activate { project_id } => {
            execute_worker_lifecycle(project_id, "activate").await
        }
        ProjectCommand::Deactivate { project_id } => {
            execute_worker_lifecycle(project_id, "deactivate").await
        }
        ProjectCommand::Restart { project_id } => {
            execute_worker_lifecycle(project_id, "restart").await
        }
        ProjectCommand::Worker { project_id } => {
            execute_worker_lifecycle(project_id, "status").await
        }
        ProjectCommand::Excerpt { command } => execute_excerpt(command).await,
        ProjectCommand::Exclude { command } => execute_exclude(command).await,
        ProjectCommand::Index { command } => execute_index(command).await,
        ProjectCommand::Search {
            project_id,
            query,
            language,
            path_prefix,
            kind,
            limit,
            json,
            include_related,
            relation,
            related_limit,
            include_non_resolved,
        } => {
            execute_search(
                project_id,
                query,
                language,
                path_prefix,
                kind,
                limit,
                json,
                include_related,
                relation,
                related_limit,
                include_non_resolved,
            )
            .await
        }
        ProjectCommand::Read {
            project_id,
            path,
            symbol,
            expected_sha256,
            json,
        } => execute_read(project_id, path, symbol, expected_sha256, json).await,
        command @ ProjectCommand::Create { .. } => execute_create(command).await,
    }
}

/// Read one indexed symbol through the bounded FileService/cache path.
/// Đọc một symbol đã index qua đường FileService/cache có giới hạn.
async fn execute_read(
    project_id: Option<u64>,
    path: String,
    symbol: String,
    expected_sha256: Option<String>,
    json: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let pool = create_project_cli_pool().await?;
    let (id, files) = resolve_project_context(project_id, &pool).await?;
    let cache = crate::modules::tools::code_read::CodeCache::new();
    let response = crate::modules::tools::code_read::read_indexed_symbol_with_cache(
        &files,
        &cache,
        id,
        &path,
        &symbol,
        expected_sha256,
    )
    .await?;
    if json {
        println!("{}", serde_json::to_string_pretty(&response)?);
    } else {
        println!(
            "Project: {}\nPath: {}\nLines: {}-{}\nSHA-256: {}\nStatus: {}\n\n{}",
            response.project_id,
            response.path,
            response.start_line,
            response.end_line,
            response.sha256,
            if response.stale_against_expected || response.stale_against_index {
                "stale"
            } else {
                "current"
            },
            response.content
        );
    }
    Ok(())
}

/// Execute project-scoped code search and format text or JSON output.
/// Thực thi tìm kiếm code theo project và format text hoặc JSON.
async fn execute_search(
    project_id: Option<u64>,
    query: String,
    language: Option<String>,
    path_prefix: Option<String>,
    kind: Option<String>,
    limit: u32,
    json: bool,
    include_related: bool,
    relation: Option<String>,
    related_limit: u32,
    include_non_resolved: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let pool = create_project_cli_pool().await?;
    let (id, _files) = resolve_project_context(project_id, &pool).await?;
    let response = crate::modules::tools::code_search::search(
        &pool,
        crate::modules::tools::code_search::SearchRequest {
            project_id: id,
            query,
            language,
            path_prefix,
            kind,
            limit,
            include_related,
            relation,
            related_limit,
            include_non_resolved,
        },
    )
    .await?;
    if json {
        println!("{}", serde_json::to_string_pretty(&response)?);
    } else {
        println!(
            "Query: {}\nProject: {}\nTerms: {}",
            response.query,
            response.project_id,
            response.terms.join(", ")
        );
        for (i, r) in response.results.iter().enumerate() {
            println!(
                "\n{}. {}\n   Symbol: {}\n   Kind: {}\n   Lines: {}\n   Score: {}\n   Matched: {}\n   SHA-256: {}\n   Index version: {}\n   Status: {:?}",
                i + 1,
                r.path,
                r.symbol_key.as_deref().unwrap_or("-"),
                r.kind.as_deref().unwrap_or("file"),
                match (r.start_line, r.end_line) {
                    (Some(start), Some(end)) => format!("{start}-{end}"),
                    _ => "-".to_owned(),
                },
                r.score,
                r.matched_fields
                    .iter()
                    .map(|f| format!("{f:?}"))
                    .collect::<Vec<_>>()
                    .join(", "),
                r.sha256,
                r.index_version,
                r.status
            );
        }
    }
    pool.close().await;
    Ok(())
}

/// Manage a project worker from the CLI using the current project metadata when available.
/// Quản lý worker project từ CLI và tự nhận diện metadata của project hiện tại nếu có.
async fn execute_worker_lifecycle(
    project_id: Option<u64>,
    action: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let pool = create_project_cli_pool().await?;
    // Worker status/stop must not depend on the source gate held by that same worker.
    // Status/stop worker không được phụ thuộc gate source do chính worker đó giữ.
    let project_id = if matches!(action, "deactivate" | "status") {
        crate::cli::project_context::resolve_worker_control_project(project_id, &pool).await?
    } else {
        resolve_project_context(project_id, &pool).await?.0
    };
    use crate::modules::projects::worker_manager::{read_status, request_stop, start_detached};
    match action {
        "activate" | "restart" => {
            if action == "restart" {
                request_stop(&pool, project_id).await?;
            }
            let pid = start_detached(&pool, project_id).await?;
            println!("Worker started for project {project_id}. PID: {pid}");
        }
        "deactivate" => {
            request_stop(&pool, project_id).await?;
            println!("Worker stopped for project {project_id}.");
        }
        "status" => {
            let (status, pid) = read_status(&pool, project_id).await?;
            let pid = pid.map_or_else(|| "-".into(), |pid| pid.to_string());
            println!("Project: {project_id}\nWorker: {status}\nPID: {pid}");
        }
        _ => unreachable!(),
    }
    pool.close().await;
    Ok(())
}

/// Execute code-index commands for an explicit ID or the verified current project.
/// Chạy lệnh code index cho ID chỉ định hoặc project hiện tại đã xác minh.
async fn execute_index(command: IndexCommand) -> Result<(), Box<dyn std::error::Error>> {
    let pool = create_project_cli_pool().await?;
    let files = FileService::new(pool.clone());
    match command {
        IndexCommand::Rebuild { project_id, clean } => {
            let project_id = resolve_project_id(project_id, &pool, &files).await?;
            let scope = CodeIndexScope::new(project_id).map_err(|error| error.to_string())?;
            let paths = scan_source_paths(project_id, &pool, &files).await?;
            if clean {
                crate::modules::code_index::index_repository::clear_project(scope, &pool).await?;
            }
            let queue = IndexJobQueue::new(pool.clone());
            for path in &paths {
                queue.enqueue(scope, path, "rebuild", None).await?;
            }
            let (_tx, mut shutdown) = tokio::sync::watch::channel(false);
            crate::worker::index_worker::run_until_idle(
                project_id,
                pool.clone(),
                files.clone(),
                &mut shutdown,
            )
            .await?;
            println!(
                "Index rebuild completed for project {project_id}. Files queued: {}",
                paths.len()
            );
        }
        IndexCommand::Status { project_id } => {
            let project_id = resolve_project_id(project_id, &pool, &files).await?;
            let files: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM code_index_files WHERE project_id = ?")
                    .bind(project_id)
                    .fetch_one(&pool)
                    .await?;
            let symbols: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM code_index_symbols WHERE project_id = ?")
                    .bind(project_id)
                    .fetch_one(&pool)
                    .await?;
            println!("Project: {project_id}\nFiles indexed: {files}\nSymbols indexed: {symbols}");
        }
        IndexCommand::Files { project_id } => {
            let project_id = resolve_project_id(project_id, &pool, &files).await?;
            let rows: Vec<(String, String)> = sqlx::query_as(
                "SELECT path, sha256 FROM code_index_files WHERE project_id = ? ORDER BY path",
            )
            .bind(project_id)
            .fetch_all(&pool)
            .await?;
            for (path, checksum) in rows {
                println!("{path}\t{checksum}");
            }
        }
    }
    pool.close().await;
    Ok(())
}

/// Collect supported source files through FileService without descending into excluded directories.
/// Gom file source được hỗ trợ qua FileService, bỏ qua nhánh thư mục bị loại trừ.
pub(super) async fn scan_source_paths(
    project_id: u64,
    pool: &sqlx::MySqlPool,
    files: &FileService,
) -> Result<Vec<String>, AppError> {
    let source_folder: Option<String> =
        sqlx::query_scalar("SELECT source_folder FROM projects WHERE id = ?")
            .bind(project_id)
            .fetch_optional(pool)
            .await
            .map_err(|error| {
                AppError::InternalServerError(format!("Source folder lookup failed: {error}"))
            })?
            .ok_or(AppError::NotFound)?;
    let excludes = files.read_excludes(project_id).await?;
    let parsers = ParserRegistry::with_supported_languages();
    let mut pending = vec![source_folder.unwrap_or_default()];
    let mut paths = Vec::new();
    while let Some(directory) = pending.pop() {
        if excerpt::matches(&excludes, &directory) {
            continue;
        }
        for entry in files.list_directory(project_id, &directory).await? {
            if entry.path == ".forgerust"
                || entry.path.starts_with(".forgerust/")
                || excerpt::matches(&excludes, &entry.path)
            {
                continue;
            }
            if entry.is_directory {
                pending.push(entry.path);
            } else if parsers.supports(&entry.path) {
                paths.push(entry.path);
            }
        }
    }
    paths.sort_unstable();
    Ok(paths)
}

/// Resolve the project ID explicitly or from the current registered project metadata.
/// Resolve project ID được chỉ định hoặc từ metadata của project hiện tại.
/// The metadata file is read through FileService after matching the current root in MariaDB.
/// File metadata được đọc qua FileService sau khi đối chiếu root hiện tại trong MariaDB.
async fn resolve_project_id(
    project_id: Option<u64>,
    pool: &sqlx::MySqlPool,
    files: &FileService,
) -> Result<u64, Box<dyn std::error::Error>> {
    if let Some(project_id) = project_id {
        return Ok(project_id);
    }
    resolve_registered_project(None, &std::env::current_dir()?, pool, files)
        .await?
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound,
            "Project ID is missing; run from the root of a registered project or pass --project-id").into())
}

/// Resolve and verify an exact root or explicit ID; only an unmatched root returns None.
/// Resolve và xác minh root chính xác hoặc ID; chỉ root chưa đăng ký mới trả None.
pub(super) async fn resolve_registered_project(
    id: Option<u64>,
    root: &Path,
    pool: &sqlx::MySqlPool,
    files: &FileService,
) -> Result<Option<u64>, Box<dyn std::error::Error>> {
    let (project_id, registered_root): (u64, String) = if let Some(id) = id {
        sqlx::query_as("SELECT id, root_path FROM projects WHERE id = ?")
            .bind(id)
            .fetch_optional(pool)
            .await?
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("Project ID {id} was not found"),
                )
            })?
    } else {
        let canonical = fs::canonicalize(root).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "Project root cannot be resolved",
            )
        })?;
        let rows: Vec<(u64, String)> = sqlx::query_as(
            "SELECT id, root_path FROM projects WHERE CAST(root_path AS BINARY) = ? LIMIT 2",
        )
        .bind(canonical.as_os_str().as_encoded_bytes())
        .fetch_all(pool)
        .await?;
        match rows.as_slice() {
            [] => return Ok(None),
            [row] => row.clone(),
            _ => return Err("Multiple projects share this root; pass --project-id".into()),
        }
    };
    let metadata = files
        .read_project_metadata(project_id)
        .await
        .map_err(|_| "Project metadata is unavailable")?;
    let metadata: ProjectMetadata =
        serde_json::from_slice(&metadata.content).map_err(|_| "Project metadata is invalid")?;
    if metadata.id != project_id || metadata.root_path != registered_root {
        return Err("Project metadata ID or root does not match the database record".into());
    }
    Ok(Some(project_id))
}

/// Resolve the current registered project ID for other CLI subcommands.
/// Resolve project ID hiện tại đã đăng ký cho các CLI subcommand khác.
pub async fn resolve_project_id_for_cli(
    pool: &sqlx::MySqlPool,
    files: &FileService,
) -> Result<u64, Box<dyn std::error::Error>> {
    resolve_project_id(None, pool, files).await
}

/// Resolve an explicitly selected project or the registered project at the current root.
/// Resolve project được chọn hoặc project đăng ký tại root hiện tại.
pub async fn resolve_project_id_for_option(
    project_id: Option<u64>,
    pool: &sqlx::MySqlPool,
    files: &FileService,
) -> Result<u64, Box<dyn std::error::Error>> {
    resolve_project_id(project_id, pool, files).await
}

/// Execute watcher/index exclusion management through FileService.
/// Thực thi quản lý loại trừ watcher/index thông qua FileService.
async fn execute_exclude(command: ExcludeCommand) -> Result<(), Box<dyn std::error::Error>> {
    let pool = create_project_cli_pool().await?;
    let files = crate::modules::files::service::FileService::new(pool.clone());
    let requested_id = match &command {
        ExcludeCommand::List { project_id }
        | ExcludeCommand::Add { project_id, .. }
        | ExcludeCommand::Remove { project_id, .. }
        | ExcludeCommand::Clear { project_id, .. } => *project_id,
    };
    let (project_id, _) = resolve_project_context(requested_id, &pool).await?;
    let result: Result<(), crate::modules::files::error::FileServiceError> = match command {
        ExcludeCommand::List { .. } => {
            for pattern in files.read_excludes(project_id).await? {
                println!("{}", pattern.pattern);
            }
            Ok(())
        }
        ExcludeCommand::Add { path, .. } => {
            let patterns = files.add_exclude(project_id, &path).await?;
            println!("Exclude added. Total paths: {}", patterns.len());
            Ok(())
        }
        ExcludeCommand::Remove { path, .. } => {
            let patterns = files.remove_exclude(project_id, &path).await?;
            println!("Exclude removed. Total paths: {}", patterns.len());
            Ok(())
        }
        ExcludeCommand::Clear { yes, .. } => {
            if !yes {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "Use --yes to clear project excludes",
                )
                .into());
            }
            files.clear_excludes(project_id).await?;
            println!("Project excludes cleared.");
            Ok(())
        }
    };
    pool.close().await;
    result.map_err(Into::into)
}

/// Execute project creation through the CLI and project service.
/// Thực thi tạo project qua CLI và project service.
async fn execute_create(command: ProjectCommand) -> Result<(), Box<dyn std::error::Error>> {
    let mut input = read_input(command)?;
    // Check the filesystem before loading database settings so path errors are
    // reported even when DATABASE_URL is missing or invalid.
    input.root_path = validate_root_path(&input.root_path)?;
    let pool = create_project_cli_pool()
        .await
        .map_err(|_| io::Error::other("Could not connect to the project database"))?;
    let result = create_project(&pool, input).await;
    pool.close().await;
    let project = result?;

    println!("Project created successfully.");
    println!("ID: {}", project.id);
    println!("Name: {}", project.name);
    println!("Slug: {}", project.slug);
    println!("Root: {}", project.root_path);
    println!(
        "Metadata: {}",
        Path::new(&project.root_path).join(METADATA_PATH).display()
    );
    Ok(())
}

/// Execute an excerpt policy CLI operation through the shared FileService.
/// Thực thi thao tác excerpt qua FileService dùng chung.
async fn execute_excerpt(command: ExcerptCommand) -> Result<(), Box<dyn std::error::Error>> {
    let pool = create_project_cli_pool().await?;
    let files = crate::modules::files::service::FileService::new(pool.clone());
    let requested_id = match &command {
        ExcerptCommand::List { project_id }
        | ExcerptCommand::Add { project_id, .. }
        | ExcerptCommand::Remove { project_id, .. } => *project_id,
    };
    let (project_id, _) = resolve_project_context(requested_id, &pool).await?;
    let result: Result<(), crate::modules::files::error::FileServiceError> = match command {
        ExcerptCommand::List { .. } => {
            let patterns = files.read_excerpt(project_id).await?;
            for pattern in patterns {
                println!("{}", pattern.pattern);
            }
            Ok(())
        }
        ExcerptCommand::Add {
            project_id: _,
            pattern,
        } => {
            let patterns = files.add_excerpt_pattern(project_id, &pattern).await?;
            println!("Excerpt pattern added. Total patterns: {}", patterns.len());
            Ok(())
        }
        ExcerptCommand::Remove {
            project_id: _,
            pattern,
        } => {
            let patterns = files.remove_excerpt_pattern(project_id, &pattern).await?;
            println!(
                "Excerpt pattern removed. Total patterns: {}",
                patterns.len()
            );
            Ok(())
        }
    };
    pool.close().await;
    result.map_err(Into::into)
}

/// Collect project metadata from command options or interactive prompts.
/// Thu thập metadata project từ option hoặc prompt tương tác.
fn read_input(command: ProjectCommand) -> io::Result<CreateProjectInput> {
    let ProjectCommand::Create {
        name,
        slug,
        root_path,
        git_repository_url,
        description,
        language,
    } = command
    else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected project create command",
        ));
    };
    let mut stdin = io::stdin().lock();
    let mut stderr = io::stderr().lock();
    let mut prompt =
        |value, label, required| read_field(value, label, required, &mut stdin, &mut stderr);
    let name = prompt(name, "Project name", true)?;
    let slug = prompt(slug, "Slug (optional; blank to generate)", false)?;
    let root_path = match root_path {
        Some(path) if !path.trim().is_empty() => PathBuf::from(path),
        Some(_) | None => std::env::current_dir()?,
    };
    let git_repository_url = prompt(git_repository_url, "Git repository URL (optional)", false)?;
    let description = prompt(description, "Description (optional)", false)?;
    let language = prompt(language, "Language (optional)", false)?;
    Ok(CreateProjectInput {
        name,
        root_path,
        slug: Some(slug),
        git_repository_url: Some(git_repository_url),
        description: Some(description),
        language: Some(language),
    })
}

/// Read one required or optional value from an option or standard input.
/// Đọc một giá trị bắt buộc hoặc tùy chọn từ option hay stdin.
fn read_field(
    value: Option<String>,
    label: &str,
    required: bool,
    input: &mut impl BufRead,
    output: &mut impl Write,
) -> io::Result<String> {
    let value = match value {
        Some(value) => value,
        None => {
            write!(output, "{label}: ")?;
            output.flush()?;
            let mut value = String::new();
            input.read_line(&mut value)?;
            value.trim_end_matches(['\n', '\r']).to_owned()
        }
    };
    if required && value.trim().is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{label} is required"),
        ));
    }
    Ok(value)
}
