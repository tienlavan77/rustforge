//! User-facing skill CLI adapters backed by the shared scanner and ingest service.
//! Adapter CLI skill dùng chung scanner và ingest service.

use std::io::{self, Read};

use crate::{
    cli::command::SkillsCommand,
    config::Settings,
    infrastructure::database::{migration::run_migrations, pool::create_pool},
    modules::skills::{
        ingest::{SkillIngestRequest, SkillIngestSource, ingest},
        model::{SkillMetadata, SkillScope},
        scanner,
    },
    modules::tools::skill_search::{SkillSearchRequest, search},
};

/// Execute a skill CLI command through the shared scanner/ingest boundary.
/// Thực thi command skill qua boundary scanner/ingest dùng chung.
pub async fn execute(command: SkillsCommand) -> Result<(), Box<dyn std::error::Error>> {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    match command {
        SkillsCommand::Search {
            scope,
            project_id,
            query,
            language,
            task,
            limit,
            json,
        } => {
            let selected = match (scope.as_deref(), project_id) {
                (Some("global"), None) => None,
                (None, Some(id)) if id > 0 => Some(id),
                _ => return Err("provide exactly one of --scope global or --project-id".into()),
            };
            let response = search(
                &pool,
                SkillSearchRequest {
                    project_id: selected,
                    query,
                    language,
                    task,
                    limit,
                },
            )
            .await?;
            if json {
                println!("{}", serde_json::to_string(&response)?);
            } else {
                for item in response.results {
                    println!(
                        "{} [{}] score={} checksum={}",
                        item.slug, item.name, item.score, item.content_checksum
                    );
                }
            }
        }
        SkillsCommand::Scan {
            root,
            scope,
            project_id,
            dry_run,
            json,
        } => {
            let id = project_id
                .ok_or("skills scan requires --project-id for a project-scoped FileService root")?;
            if scope.as_deref().is_some_and(|value| value != "global") {
                return Err("--scope must be global when supplied".into());
            }
            let files = crate::modules::files::service::FileService::new(pool.clone());
            let root_path = files.directory_path(id, "").await?;
            let items = scanner::scan_relative(&files, id, &root).await?;
            let mut ingested = 0usize;
            if !dry_run {
                for item in &items {
                    if let Some(parsed) = &item.parsed {
                        let request = request_from_parsed(parsed, SkillScope::Project(id));
                        ingest(&pool, request).await?;
                        ingested += 1;
                    }
                }
            }
            if json {
                println!(
                    "{{\"skills\":{},\"ingested\":{},\"dry_run\":{}}}",
                    items.len(),
                    ingested,
                    dry_run
                );
            } else {
                println!(
                    "Skills scanned: {}\nIngested: {}\nDry run: {}",
                    items.len(),
                    ingested,
                    dry_run
                );
            }
            let _ = root_path;
        }
        SkillsCommand::Add {
            scope,
            project_id,
            slug,
            name,
            description,
            version,
            content_file,
            dry_run,
            json,
        } => {
            let scope = resolve_scope(scope, project_id)?;
            let content = read_content(
                scope,
                content_file,
                &crate::modules::files::service::FileService::new(pool.clone()),
            )
            .await?;
            let request = SkillIngestRequest {
                scope,
                source: SkillIngestSource::Cli,
                metadata: SkillMetadata {
                    slug,
                    name,
                    description,
                    version,
                    languages: vec![],
                    tasks: vec![],
                    triggers: vec![],
                    priority: 0,
                    precedence: if matches!(scope, SkillScope::Global) {
                        "global".into()
                    } else {
                        "project".into()
                    },
                    source_path: "cli".into(),
                },
                content,
                references: vec![],
            };
            if dry_run {
                if json {
                    println!("{{\"dry_run\":true}}");
                } else {
                    println!("Dry run: valid skill request; database unchanged");
                }
            } else {
                let result = ingest(&pool, request).await?;
                if json {
                    println!(
                        "{{\"outcome\":\"{:?}\",\"skill_id\":{},\"checksum\":\"{}\"}}",
                        result.outcome, result.skill_id, result.content_checksum
                    );
                } else {
                    println!(
                        "Outcome: {:?}\nSkill ID: {}\nChecksum: {}",
                        result.outcome, result.skill_id, result.content_checksum
                    );
                }
            }
        }
    }
    Ok(())
}

/// Resolve explicit global or project scope without implicit current-project behavior.
/// Xác định scope global hoặc project rõ ràng, không dùng project ngầm định.
fn resolve_scope(
    scope: Option<String>,
    project_id: Option<u64>,
) -> Result<SkillScope, Box<dyn std::error::Error>> {
    match (scope.as_deref(), project_id) {
        (Some("global"), None) => Ok(SkillScope::Global),
        (None, Some(id)) if id > 0 => Ok(SkillScope::Project(id)),
        _ => Err("provide exactly one of --scope global or --project-id".into()),
    }
}

/// Read CLI content from a project file through FileService or stdin.
/// Đọc content CLI từ file project qua FileService hoặc từ stdin.
async fn read_content(
    scope: SkillScope,
    content_file: Option<String>,
    files: &crate::modules::files::service::FileService,
) -> Result<String, Box<dyn std::error::Error>> {
    if let Some(path) = content_file {
        let SkillScope::Project(id) = scope else {
            return Err("global --content-file requires project scope".into());
        };
        return Ok(String::from_utf8(
            files.read_file(id, &path).await?.content,
        )?);
    }
    let mut content = String::new();
    io::stdin().read_to_string(&mut content)?;
    if content.is_empty() {
        return Err("content is required via --content-file or stdin".into());
    }
    Ok(content)
}

/// Convert parsed scanner output into the shared ingest request model.
/// Chuyển output scanner thành model request ingest dùng chung.
fn request_from_parsed(
    parsed: &crate::modules::skills::model::ParsedSkill,
    scope: SkillScope,
) -> SkillIngestRequest {
    SkillIngestRequest {
        scope,
        source: SkillIngestSource::Folder,
        metadata: SkillMetadata {
            slug: parsed.slug.clone(),
            name: parsed.name.clone(),
            description: parsed.description.clone(),
            version: parsed.version.clone(),
            languages: parsed.languages.clone(),
            tasks: parsed.tasks.clone(),
            triggers: parsed.triggers.clone(),
            priority: parsed.priority,
            precedence: parsed.precedence.clone(),
            source_path: "SKILL.md".into(),
        },
        content: parsed.body.clone(),
        references: parsed.references.clone(),
    }
}
