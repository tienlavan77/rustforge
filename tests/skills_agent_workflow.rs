//! Production-domain search-to-load workflow tests for global and project skills.
//! Kiểm thử workflow search-to-load production domain cho skill global và project.

use forgerust::{
    config::Settings,
    infrastructure::database::{migration::run_migrations, pool::create_pool},
    modules::files::service::FileService,
    modules::skills::{
        agent::{AgentSkillDiscoveryRequest, discover_and_load},
        ingest::{SkillIngestRequest, SkillIngestSource, ingest},
        model::{SkillMetadata, SkillScope},
    },
};
use std::fs;
use uuid::Uuid;

/// Verify global and project source files are selected and loaded through the production workflow.
/// Kiểm tra source file global/project được chọn và tải qua workflow production.
#[tokio::test]
async fn search_select_load_uses_scoped_source_boundaries() -> Result<(), Box<dyn std::error::Error>>
{
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let suffix = Uuid::new_v4().simple().to_string();
    let project = sqlx::query(
        "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES (?,?,?,0,'stopped')",
    )
    .bind(format!("workflow-{suffix}"))
    .bind(format!("workflow-{suffix}"))
    .bind(format!("/tmp/workflow-{suffix}"))
    .execute(&pool)
    .await?
    .last_insert_id();
    let global_root = std::env::temp_dir().join(format!("global-workflow-{suffix}"));
    fs::create_dir_all(global_root.join("demo")).unwrap();
    fs::write(global_root.join("demo/SKILL.md"), b"global source workflow").unwrap();
    let previous = std::env::var_os("FORGERUST_GLOBAL_SKILLS_ROOT");
    unsafe {
        std::env::set_var("FORGERUST_GLOBAL_SKILLS_ROOT", &global_root);
    }
    let mut global_meta = SkillMetadata {
        slug: "global-workflow".into(),
        name: "Global Workflow".into(),
        description: "global workflow".into(),
        version: "1".into(),
        languages: vec![],
        tasks: vec!["workflow".into()],
        triggers: vec![],
        priority: 1,
        precedence: "global".into(),
        source_path: "demo/SKILL.md".into(),
    };
    let global = ingest(
        &pool,
        SkillIngestRequest {
            scope: SkillScope::Global,
            source: SkillIngestSource::Folder,
            metadata: global_meta.clone(),
            content: "global source workflow".into(),
            references: vec![],
        },
    )
    .await?;
    let files = FileService::new(pool.clone());
    files.create_project_root(project).await?;
    files
        .write_file(
            project,
            "project/SKILL.md",
            b"project source workflow",
            None,
        )
        .await?;
    let project_meta = SkillMetadata {
        slug: "project-workflow".into(),
        name: "Project Workflow".into(),
        description: "project workflow".into(),
        version: "1".into(),
        languages: vec![],
        tasks: vec!["workflow".into()],
        triggers: vec![],
        priority: 1,
        precedence: "project".into(),
        source_path: "project/SKILL.md".into(),
    };
    let project_skill = ingest(
        &pool,
        SkillIngestRequest {
            scope: SkillScope::Project(project),
            source: SkillIngestSource::Folder,
            metadata: project_meta,
            content: "project source workflow".into(),
            references: vec![],
        },
    )
    .await?;
    let global_doc = discover_and_load(
        &pool,
        AgentSkillDiscoveryRequest {
            project_id: Some(project),
            query: "global-workflow".into(),
            language: None,
            task: Some("workflow".into()),
            limit: 10,
            include_references: false,
            reference_limit: 0,
        },
        global.skill_id,
    )
    .await?;
    assert_eq!(global_doc.content, "global source workflow");
    assert_eq!(global_doc.scope.project_id, None);
    let project_doc = discover_and_load(
        &pool,
        AgentSkillDiscoveryRequest {
            project_id: Some(project),
            query: "project-workflow".into(),
            language: None,
            task: Some("workflow".into()),
            limit: 10,
            include_references: false,
            reference_limit: 0,
        },
        project_skill.skill_id,
    )
    .await?;
    assert_eq!(project_doc.content, "project source workflow");
    assert_eq!(project_doc.scope.project_id, Some(project));
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(project)
        .execute(&pool)
        .await?;
    fs::remove_dir_all(global_root).ok();
    unsafe {
        match previous {
            Some(value) => std::env::set_var("FORGERUST_GLOBAL_SKILLS_ROOT", value),
            None => std::env::remove_var("FORGERUST_GLOBAL_SKILLS_ROOT"),
        }
    }
    Ok(())
}
