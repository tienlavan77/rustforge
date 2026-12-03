//! Agent adapter parity and project-context binding tests.
//! Kiểm thử parity adapter agent và binding project context.

use forgerust::{
    config::Settings,
    infrastructure::database::{migration::run_migrations, pool::create_pool},
    modules::{
        skills::{
            agent::{AgentSkillDiscoveryRequest, discover, discover_and_load},
            ingest::{SkillIngestRequest, SkillIngestSource, ingest},
            model::{SkillMetadata, SkillScope},
        },
        tools::skill_search::{SkillSearchRequest, search},
    },
};
use uuid::Uuid;

/// Keep the agent adapter contract explicit and server-bound.
/// Giữ contract agent rõ ràng và gắn với context do server bind.
#[test]
fn agent_adapter_is_exposed() {
    let _ = discover;
}

/// Verify a server-bound None context is global-only, never all-project access.
/// Kiểm tra context None do server bind chỉ thấy global, không đọc mọi project.
#[tokio::test]
async fn agent_none_context_does_not_read_project_skill() {
    let settings = Settings::from_env().unwrap();
    let pool = create_pool(&settings.database).await.unwrap();
    run_migrations(&pool).await.unwrap();
    let suffix = Uuid::new_v4().simple().to_string();
    let project = sqlx::query(
        "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES (?,?,?,0,'stopped')",
    )
    .bind(format!("agent-scope-{suffix}"))
    .bind(format!("agent-scope-{suffix}"))
    .bind(format!("/tmp/agent-scope-{suffix}"))
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_id();
    let skill = SkillIngestRequest {
        scope: SkillScope::Project(project),
        source: SkillIngestSource::Api,
        metadata: SkillMetadata {
            slug: "private-agent".into(),
            name: "Private Agent".into(),
            description: "private".into(),
            version: "1".into(),
            languages: vec![],
            tasks: vec![],
            triggers: vec![],
            priority: 1,
            precedence: "project".into(),
            source_path: "test".into(),
        },
        content: "private-agent".into(),
        references: vec![],
    };
    ingest(&pool, skill).await.unwrap();
    let response = discover(&pool, None, "private-agent".into(), None, None, 10)
        .await
        .unwrap();
    assert!(response.results.is_empty());
    let _ = SkillSearchRequest {
        project_id: None,
        query: "private-agent".into(),
        language: None,
        task: None,
        limit: 10,
    };
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(project)
        .execute(&pool)
        .await
        .unwrap();
}

/// Verify the agent adapter preserves the shared domain result semantics.
/// Kiểm tra agent adapter giữ nguyên semantics kết quả domain dùng chung.
#[tokio::test]
async fn agent_result_matches_shared_domain() -> Result<(), Box<dyn std::error::Error>> {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let suffix = Uuid::new_v4().simple().to_string();
    let project = sqlx::query(
        "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES (?,?,?,0,'stopped')",
    )
    .bind(format!("agent-parity-{suffix}"))
    .bind(format!("agent-parity-{suffix}"))
    .bind(format!("/tmp/agent-parity-{suffix}"))
    .execute(&pool)
    .await?
    .last_insert_id();
    let skill = SkillIngestRequest {
        scope: SkillScope::Project(project),
        source: SkillIngestSource::Api,
        metadata: SkillMetadata {
            slug: "agent-parity".into(),
            name: "Agent Parity".into(),
            description: "parity".into(),
            version: "1".into(),
            languages: vec!["rust".into()],
            tasks: vec!["review".into()],
            triggers: vec![],
            priority: 1,
            precedence: "project".into(),
            source_path: "test".into(),
        },
        content: "agent-parity".into(),
        references: vec![],
    };
    ingest(&pool, skill).await?;
    let request = SkillSearchRequest {
        project_id: Some(project),
        query: "agent-parity".into(),
        language: None,
        task: None,
        limit: 10,
    };
    let domain = search(&pool, request.clone()).await?;
    let agent = discover(
        &pool,
        request.project_id,
        request.query,
        request.language,
        request.task,
        request.limit,
    )
    .await?;
    assert_eq!(
        domain
            .results
            .iter()
            .map(|item| item.skill_id)
            .collect::<Vec<_>>(),
        agent
            .results
            .iter()
            .map(|item| item.skill_id)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        domain.results[0].content_checksum,
        agent.results[0].content_checksum
    );
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(project)
        .execute(&pool)
        .await?;
    Ok(())
}

/// Verify production domain search-to-load preserves selected identity and evidence.
/// Kiểm tra domain production search-to-load giữ identity và evidence đã chọn.
#[tokio::test]
async fn agent_discovery_workflow_searches_then_loads_selected_skill()
-> Result<(), Box<dyn std::error::Error>> {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let suffix = Uuid::new_v4().simple().to_string();
    let project = sqlx::query(
        "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES (?,?,?,0,'stopped')",
    )
    .bind(format!("agent-flow-{suffix}"))
    .bind(format!("agent-flow-{suffix}"))
    .bind(format!("/tmp/agent-flow-{suffix}"))
    .execute(&pool)
    .await?
    .last_insert_id();
    let result = ingest(
        &pool,
        SkillIngestRequest {
            scope: SkillScope::Project(project),
            source: SkillIngestSource::Api,
            metadata: SkillMetadata {
                slug: "flow-skill".into(),
                name: "Flow Skill".into(),
                description: "workflow".into(),
                version: "1".into(),
                languages: vec![],
                tasks: vec![],
                triggers: vec![],
                priority: 1,
                precedence: "project".into(),
                source_path: "test".into(),
            },
            content: "flow content".into(),
            references: vec![],
        },
    )
    .await?;
    let document = discover_and_load(
        &pool,
        AgentSkillDiscoveryRequest {
            project_id: Some(project),
            query: "flow-skill".into(),
            language: None,
            task: None,
            limit: 10,
            include_references: false,
            reference_limit: 0,
        },
        result.skill_id,
    )
    .await?;
    assert_eq!(document.skill_id, result.skill_id);
    assert_eq!(document.scope.project_id, Some(project));
    assert_eq!(document.checksum, result.content_checksum);
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(project)
        .execute(&pool)
        .await?;
    Ok(())
}
