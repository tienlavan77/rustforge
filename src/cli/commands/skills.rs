//! User-facing skill CLI adapters backed by the shared scanner and ingest service.
//! Adapter CLI skill dùng chung scanner và ingest service.

use std::io::{self, Read};

use crate::{
    cli::command::SkillsCommand,
    config::ControlPlaneSettings,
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
    let settings = ControlPlaneSettings::load()?;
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
            yes,
        } => {
            let is_global = scope.as_deref() == Some("global");
            let mut selected_project_id = project_id;
            let items = if is_global {
                let configured = settings.global_skills_root.clone().ok_or(
                    "Global skills root is not configured; set FORGERUST_GLOBAL_SKILLS_ROOT",
                )?;
                let configured = configured.canonicalize()?;
                let requested = std::path::Path::new(&root)
                    .canonicalize()
                    .unwrap_or_else(|_| configured.join(&root));
                if requested != configured && !requested.starts_with(&configured) {
                    return Err(
                        "Global scan root must be inside configured global skills root".into(),
                    );
                }
                scanner::scan_global(&requested).await?
            } else {
                let id = match selected_project_id {
                    Some(id) => id,
                    None => {
                        super::project::resolve_project_id_for_option(
                            None,
                            &pool,
                            &crate::modules::files::service::FileService::new(pool.clone()),
                        )
                        .await?
                    }
                };
                selected_project_id = Some(id);
                let files = crate::modules::files::service::FileService::new(pool.clone());
                scanner::scan_relative(&files, id, &root).await?
            };
            let mut ingested = 0usize;
            let mut added = 0usize;
            let mut updated = 0usize;
            let mut unchanged = 0usize;
            if !dry_run && is_global && !yes && json {
                return Err("Global JSON mutation requires --yes".into());
            }
            if !dry_run && is_global && !yes && !std::io::IsTerminal::is_terminal(&std::io::stdin())
            {
                return Err("Global mutation requires --yes in non-interactive mode".into());
            }
            if !dry_run && is_global && !yes && !json {
                println!(
                    "Global skill scan will update skills shared by all ForgeRust projects. Continue? [y/N]"
                );
                let mut answer = String::new();
                std::io::stdin().read_line(&mut answer)?;
                if !answer.trim().eq_ignore_ascii_case("y") {
                    return Err("Global scan cancelled".into());
                }
            }
            if !dry_run {
                for item in &items {
                    if let Some(parsed) = &item.parsed {
                        let request = request_from_parsed(
                            parsed,
                            if is_global {
                                SkillScope::Global
                            } else {
                                SkillScope::Project(selected_project_id.unwrap_or_default())
                            },
                            &item.relative_path,
                        );
                        match ingest(&pool, request).await?.outcome {
                            crate::modules::skills::ingest::SkillIngestOutcome::Added => added += 1,
                            crate::modules::skills::ingest::SkillIngestOutcome::Updated => {
                                updated += 1
                            }
                            crate::modules::skills::ingest::SkillIngestOutcome::Unchanged => {
                                unchanged += 1
                            }
                        }
                        ingested += 1;
                    }
                }
            }
            if json {
                println!(
                    "{{\"scope\":\"{}\",\"project_id\":{},\"skills\":{},\"added\":{},\"updated\":{},\"unchanged\":{},\"invalid\":{},\"deleted\":0,\"ingested\":{},\"dry_run\":{}}}",
                    if is_global { "global" } else { "project" },
                    selected_project_id.map_or("null".to_string(), |id| id.to_string()),
                    items.len(),
                    added,
                    updated,
                    unchanged,
                    items.iter().filter(|item| item.error.is_some()).count(),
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
    source_path: &str,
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
            source_path: format!("{source_path}/SKILL.md"),
        },
        content: parsed.body.clone(),
        references: parsed.references.clone(),
    }
}
