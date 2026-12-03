//! Integration tests for the shared transactional skill ingest service.
//! Kiểm thử integration cho shared skill ingest service theo transaction.

use forgerust::{
    config::Settings,
    infrastructure::database::{migration::run_migrations, pool::create_pool},
    modules::skills::{
        ingest::{SkillIngestOutcome, SkillIngestRequest, SkillIngestSource, ingest},
        model::{SkillMetadata, SkillReferenceInput, SkillScope},
    },
};
use sqlx::MySqlPool;
use uuid::Uuid;

/// Create a disposable project for scope and isolation assertions.
/// Tạo project tạm cho kiểm tra scope và isolation.
async fn project(pool: &MySqlPool) -> u64 {
    let slug = format!("skill-ingest-{}", Uuid::new_v4().simple());
    sqlx::query(
        "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES (?,?,?,FALSE,'stopped')",
    )
    .bind(&slug)
    .bind(&slug)
    .bind(format!("/tmp/{slug}"))
    .execute(pool)
    .await
    .unwrap()
    .last_insert_id()
}

/// Build one request representative of folder, CLI, or API adapters.
/// Tạo request đại diện cho adapter folder, CLI hoặc API.
fn request(
    scope: SkillScope,
    source: SkillIngestSource,
    content: &str,
    reference: &str,
) -> SkillIngestRequest {
    SkillIngestRequest {
        scope,
        source,
        metadata: SkillMetadata {
            slug: "shared-skill".into(),
            name: "Shared Skill".into(),
            description: "Shared description".into(),
            version: "1".into(),
            languages: vec!["rust".into()],
            tasks: vec!["code".into()],
            triggers: vec![],
            priority: 10,
            precedence: if matches!(scope, SkillScope::Project(_)) {
                "project".into()
            } else {
                "global".into()
            },
            source_path: "SKILL.md".into(),
        },
        content: content.into(),
        references: vec![SkillReferenceInput {
            relative_path: reference.into(),
            title: "Rules".into(),
            content: "# Rules".into(),
            content_checksum: "caller-value-ignored".into(),
        }],
    }
}

/// Verify added, unchanged, updated and reference replacement behavior.
/// Kiểm tra hành vi added, unchanged, updated và thay thế references.
#[tokio::test]
async fn ingest_is_atomic_and_scope_isolated() -> Result<(), Box<dyn std::error::Error>> {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let first = project(&pool).await;
    let second = project(&pool).await;
    let added = ingest(
        &pool,
        request(
            SkillScope::Global,
            SkillIngestSource::Folder,
            "body-1",
            "references/a.md",
        ),
    )
    .await?;
    assert_eq!(added.outcome, SkillIngestOutcome::Added);
    let unchanged = ingest(
        &pool,
        request(
            SkillScope::Global,
            SkillIngestSource::Api,
            "body-1",
            "references/a.md",
        ),
    )
    .await?;
    assert_eq!(unchanged.outcome, SkillIngestOutcome::Unchanged);
    let updated = ingest(
        &pool,
        request(
            SkillScope::Global,
            SkillIngestSource::Cli,
            "body-2",
            "references/b.md",
        ),
    )
    .await?;
    assert_eq!(updated.outcome, SkillIngestOutcome::Updated);
    assert_eq!(updated.skill_id, added.skill_id);
    let project_a = ingest(
        &pool,
        request(
            SkillScope::Project(first),
            SkillIngestSource::Folder,
            "project-a",
            "references/a.md",
        ),
    )
    .await?;
    let project_b = ingest(
        &pool,
        request(
            SkillScope::Project(second),
            SkillIngestSource::Folder,
            "project-b",
            "references/a.md",
        ),
    )
    .await?;
    assert_ne!(project_a.skill_id, project_b.skill_id);
    assert_ne!(project_a.skill_id, added.skill_id);
    let refs: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM skill_references WHERE skill_id=?")
        .bind(added.skill_id)
        .fetch_one(&pool)
        .await?;
    assert_eq!(refs, 1);
    sqlx::query("DELETE FROM projects WHERE id IN (?,?)")
        .bind(first)
        .bind(second)
        .execute(&pool)
        .await?;
    sqlx::query("DELETE FROM skills WHERE id=?")
        .bind(added.skill_id)
        .execute(&pool)
        .await?;
    Ok(())
}

/// Reject invalid input before persistence and preserve catalog state.
/// Từ chối input không hợp lệ trước persistence và giữ nguyên catalog.
#[tokio::test]
async fn ingest_rejects_invalid_reference_and_missing_project()
-> Result<(), Box<dyn std::error::Error>> {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    assert!(
        ingest(
            &pool,
            request(
                SkillScope::Project(u64::MAX),
                SkillIngestSource::Api,
                "body",
                "references/a.md"
            )
        )
        .await
        .is_err()
    );
    let invalid = request(
        SkillScope::Global,
        SkillIngestSource::Api,
        "body",
        "../secret.md",
    );
    assert!(ingest(&pool, invalid).await.is_err());
    Ok(())
}
