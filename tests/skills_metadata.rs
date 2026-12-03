//! Database acceptance tests for global/project skill catalog persistence.
//! Kiểm thử database cho persistence catalog skill global/project.

use forgerust::{
    config::Settings,
    infrastructure::database::{migration::run_migrations, pool::create_pool},
    modules::skills::{model::SkillScope, repository},
};
use sqlx::MySqlPool;
use uuid::Uuid;

/// Create a disposable project row for skill scope tests.
/// Tạo project tạm cho kiểm thử skill scope.
async fn project(pool: &MySqlPool) -> u64 {
    let name = format!("skill-meta-{}", Uuid::new_v4().simple());
    sqlx::query(
        "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES (?,?,?,FALSE,'stopped')",
    )
    .bind(&name)
    .bind(&name)
    .bind(format!("/tmp/{name}"))
    .execute(pool)
    .await
    .unwrap()
    .last_insert_id()
}

/// Verify global/project uniqueness, visibility, isolation, and cascade behavior.
/// Kiểm tra uniqueness, visibility, isolation và cascade global/project.
#[tokio::test]
async fn skills_metadata_scope_and_cascade() {
    let pool = create_pool(&Settings::from_env().unwrap().database)
        .await
        .unwrap();
    run_migrations(&pool).await.unwrap();
    let a = project(&pool).await;
    let b = project(&pool).await;
    let slug = format!("coder-{}", Uuid::new_v4().simple());
    let global = repository::insert_skill(
        &pool,
        SkillScope::Global,
        &slug,
        "Coder",
        "Global",
        ".agents/skills/coder/SKILL.md",
        "1",
        "content",
        "sha-global",
    )
    .await
    .unwrap();
    let project_a = repository::insert_skill(
        &pool,
        SkillScope::Project(a),
        &slug,
        "Project Coder",
        "Project",
        ".agents/skills/coder/SKILL.md",
        "1",
        "project",
        "sha-project",
    )
    .await
    .unwrap();
    assert!(
        repository::find_by_scope_slug_version(&pool, SkillScope::Global, &slug, "1")
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        repository::find_by_scope_slug_version(&pool, SkillScope::Project(a), &slug, "1")
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        repository::find_by_scope_slug_version(&pool, SkillScope::Project(b), &slug, "1")
            .await
            .unwrap()
            .is_none()
    );
    let visible = repository::find_visible_for_project(&pool, a)
        .await
        .unwrap();
    assert!(
        visible
            .iter()
            .any(|skill| skill.project_id.is_none() && skill.slug == slug)
    );
    assert!(
        visible
            .iter()
            .any(|skill| skill.project_id == Some(a) && skill.slug == slug)
    );
    assert!(
        repository::insert_skill(
            &pool,
            SkillScope::Global,
            "coder",
            "Duplicate",
            "",
            "x",
            "1",
            "x",
            "x"
        )
        .await
        .is_err()
    );
    sqlx::query("INSERT INTO skill_references(skill_id,relative_path,title,content,content_checksum) VALUES (?,?,?,?,?)").bind(project_a).bind("references/rules.md").bind("Rules").bind("rules").bind("sha-ref").execute(&pool).await.unwrap();
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(a)
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        repository::find_by_scope_slug_version(&pool, SkillScope::Project(a), "coder", "1")
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        repository::find_by_scope_slug_version(&pool, SkillScope::Global, "coder", "1")
            .await
            .unwrap()
            .is_some()
    );
    let refs: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM skill_references WHERE skill_id=?")
        .bind(project_a)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(refs, 0);
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(b)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM skills WHERE id=?")
        .bind(global)
        .execute(&pool)
        .await
        .unwrap();
}
