//! Integration coverage for project-scoped skill search and precedence.
//! Kiểm thử integration cho skill search theo project và precedence.

use forgerust::{
    config::Settings,
    infrastructure::database::{migration::run_migrations, pool::create_pool},
    modules::{
        skills::{
            ingest::{SkillIngestRequest, SkillIngestSource, ingest},
            model::{SkillMetadata, SkillReferenceInput, SkillScope},
        },
        tools::skill_search::{SkillSearchRequest, search},
    },
};
use sqlx::MySqlPool;
use uuid::Uuid;

/// Create an isolated project for search scope assertions.
/// Tạo project cô lập cho kiểm tra search scope.
async fn project(pool: &MySqlPool) -> u64 {
    let slug = format!("skill-search-{}", Uuid::new_v4().simple());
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

/// Build a catalog request with declared language, task and reference evidence.
/// Tạo request catalog với language, task và reference evidence đã khai báo.
fn request(scope: SkillScope, slug: &str, name: &str, description: &str) -> SkillIngestRequest {
    SkillIngestRequest {
        scope,
        source: SkillIngestSource::Api,
        metadata: SkillMetadata {
            slug: slug.into(),
            name: name.into(),
            description: description.into(),
            version: "1".into(),
            languages: vec!["rust".into()],
            tasks: vec!["review".into()],
            triggers: vec!["security".into()],
            priority: 10,
            precedence: if matches!(scope, SkillScope::Global) {
                "global".into()
            } else {
                "project".into()
            },
            source_path: "test".into(),
        },
        content: format!("# {name}\n{description}"),
        references: vec![SkillReferenceInput {
            relative_path: "references/rules.md".into(),
            title: "Security Rules".into(),
            content: "security review".into(),
            content_checksum: "ignored".into(),
        }],
    }
}

/// Verify global/project visibility, override precedence and filters.
/// Kiểm tra visibility global/project, precedence override và filter.
#[tokio::test]
async fn search_is_scoped_ranked_and_bounded() -> Result<(), Box<dyn std::error::Error>> {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let project_id = project(&pool).await;
    let other_id = project(&pool).await;
    let suffix = Uuid::new_v4().simple().to_string();
    let shared = format!("shared-{suffix}");
    let global_only = format!("global-only-{suffix}");
    let other = format!("other-{suffix}");
    ingest(
        &pool,
        request(SkillScope::Global, &shared, "Global Rust", "global rules"),
    )
    .await?;
    ingest(
        &pool,
        request(
            SkillScope::Global,
            &global_only,
            "Global Review",
            "review rules",
        ),
    )
    .await?;
    ingest(
        &pool,
        request(
            SkillScope::Project(project_id),
            &shared,
            "Project Rust",
            "project override",
        ),
    )
    .await?;
    ingest(
        &pool,
        request(
            SkillScope::Project(other_id),
            &other,
            "Other Project",
            "other scope",
        ),
    )
    .await?;
    let response = search(
        &pool,
        SkillSearchRequest {
            project_id: Some(project_id),
            query: shared.clone(),
            language: Some("RUST".into()),
            task: Some("review".into()),
            limit: 10,
        },
    )
    .await?;
    assert_eq!(response.results.len(), 1);
    assert_eq!(response.results[0].project_id, Some(project_id));
    assert!(
        response.results[0]
            .matched_fields
            .iter()
            .any(|field| field == "slug")
    );
    assert_eq!(response.results[0].references[0].title, "Security Rules");
    let global = search(
        &pool,
        SkillSearchRequest {
            project_id: None,
            query: shared.clone(),
            language: None,
            task: None,
            limit: 10,
        },
    )
    .await?;
    assert_eq!(global.results.len(), 1);
    assert_eq!(global.results[0].project_id, None);
    assert!(
        search(
            &pool,
            SkillSearchRequest {
                project_id: Some(0),
                query: "x".into(),
                language: None,
                task: None,
                limit: 1
            }
        )
        .await
        .is_err()
    );
    assert!(
        search(
            &pool,
            SkillSearchRequest {
                project_id: Some(project_id),
                query: "x".into(),
                language: None,
                task: None,
                limit: 0
            }
        )
        .await
        .is_err()
    );
    sqlx::query("DELETE FROM projects WHERE id IN (?,?)")
        .bind(project_id)
        .bind(other_id)
        .execute(&pool)
        .await?;
    sqlx::query("DELETE FROM skills WHERE project_id IS NULL AND slug IN (?, ?)")
        .bind(global_only)
        .bind(shared)
        .execute(&pool)
        .await?;
    Ok(())
}

/// Verify stale, deleted, invalid and checksum-mismatched rows are excluded.
/// Kiểm tra row stale, deleted, invalid và checksum sai bị loại khỏi kết quả.
#[tokio::test]
async fn search_excludes_non_current_lifecycle_rows() -> Result<(), Box<dyn std::error::Error>> {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let stale = ingest(
        &pool,
        request(SkillScope::Global, "stale-skill", "Stale", "lifecycle"),
    )
    .await?;
    let deleted = ingest(
        &pool,
        request(SkillScope::Global, "deleted-skill", "Deleted", "lifecycle"),
    )
    .await?;
    let invalid = ingest(
        &pool,
        request(SkillScope::Global, "invalid-skill", "Invalid", "lifecycle"),
    )
    .await?;
    let mismatch = ingest(
        &pool,
        request(
            SkillScope::Global,
            "mismatch-skill",
            "Mismatch",
            "lifecycle",
        ),
    )
    .await?;
    sqlx::query("UPDATE skills SET status='stale' WHERE id=?")
        .bind(stale.skill_id)
        .execute(&pool)
        .await?;
    sqlx::query("UPDATE skills SET status='deleted' WHERE id=?")
        .bind(deleted.skill_id)
        .execute(&pool)
        .await?;
    sqlx::query("UPDATE skills SET status='invalid' WHERE id=?")
        .bind(invalid.skill_id)
        .execute(&pool)
        .await?;
    sqlx::query("UPDATE skills SET content_checksum='bad' WHERE id=?")
        .bind(mismatch.skill_id)
        .execute(&pool)
        .await?;
    let response = search(
        &pool,
        SkillSearchRequest {
            project_id: None,
            query: "lifecycle".into(),
            language: None,
            task: None,
            limit: 50,
        },
    )
    .await?;
    assert!(response.results.is_empty());
    sqlx::query("DELETE FROM skills WHERE id IN (?,?,?,?)")
        .bind(stale.skill_id)
        .bind(deleted.skill_id)
        .bind(invalid.skill_id)
        .bind(mismatch.skill_id)
        .execute(&pool)
        .await?;
    Ok(())
}
