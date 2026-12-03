//! Integration coverage for scoped skill document loading and evidence guards.
//! Kiểm thử integration cho tải tài liệu skill theo scope và guard evidence.

use forgerust::{
    config::Settings,
    infrastructure::database::{migration::run_migrations, pool::create_pool},
    modules::skills::{
        agent::load_selected,
        ingest::{SkillIngestRequest, SkillIngestSource, ingest},
        load::{MAX_REFERENCE_LIMIT, SkillLoadRequest},
        model::{SkillMetadata, SkillReferenceInput, SkillScope},
    },
};

/// Verify checksum, revision, reference bounds, and project visibility guards.
/// Kiểm tra guard checksum, revision, reference bounds và visibility project.
#[tokio::test]
async fn loads_skill_by_id_scope_and_evidence() -> Result<(), Box<dyn std::error::Error>> {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let project: u64 = sqlx::query("INSERT INTO projects(name,slug,root_path,is_active,status) VALUES ('load-test','load-test','/tmp/load-test',0,'stopped')").execute(&pool).await?.last_insert_id();
    let result = ingest(
        &pool,
        SkillIngestRequest {
            scope: SkillScope::Project(project),
            source: SkillIngestSource::Api,
            metadata: SkillMetadata {
                slug: "loadable".into(),
                name: "Loadable".into(),
                description: "load".into(),
                version: "1".into(),
                languages: vec![],
                tasks: vec![],
                triggers: vec![],
                priority: 1,
                precedence: "project".into(),
                source_path: "test".into(),
            },
            content: "loadable content".into(),
            references: vec![SkillReferenceInput {
                relative_path: "references/rules.md".into(),
                title: "Rules".into(),
                content: "rules".into(),
                content_checksum: "ignored".into(),
            }],
        },
    )
    .await?;
    let found: (String, Option<String>) =
        sqlx::query_as("SELECT content_checksum,source_revision FROM skills WHERE id=?")
            .bind(result.skill_id)
            .fetch_one(&pool)
            .await?;
    let loaded = load_selected(
        &pool,
        SkillLoadRequest {
            skill_id: result.skill_id,
            project_id: Some(project),
            expected_checksum: found.0.clone(),
            expected_revision: found.1.clone(),
            include_references: true,
            reference_limit: 2,
        },
    )
    .await?;
    assert_eq!(loaded.skill_id, result.skill_id);
    assert_eq!(loaded.references.len(), 1);
    assert!(
        load_selected(
            &pool,
            SkillLoadRequest {
                skill_id: result.skill_id,
                project_id: Some(project + 1),
                expected_checksum: found.0.clone(),
                expected_revision: found.1.clone(),
                include_references: false,
                reference_limit: 1
            }
        )
        .await
        .is_err()
    );
    assert!(
        load_selected(
            &pool,
            SkillLoadRequest {
                skill_id: result.skill_id,
                project_id: Some(project),
                expected_checksum: "0".repeat(64),
                expected_revision: found.1,
                include_references: false,
                reference_limit: 1
            }
        )
        .await
        .is_err()
    );
    assert!(
        load_selected(
            &pool,
            SkillLoadRequest {
                skill_id: result.skill_id,
                project_id: Some(project),
                expected_checksum: found.0,
                expected_revision: None,
                include_references: false,
                reference_limit: MAX_REFERENCE_LIMIT + 1
            }
        )
        .await
        .is_err()
    );
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(project)
        .execute(&pool)
        .await?;
    Ok(())
}
