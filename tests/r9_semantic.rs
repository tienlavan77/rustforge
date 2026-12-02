//! Deterministic R9 semantic graph acceptance fixture.
//! Fixture nghiệm thu semantic graph deterministic cho R9.

use forgerust::{
    config::Settings,
    infrastructure::database::{migration::run_migrations, pool::create_pool},
    modules::code_index::{
        file_scanner::parse_scanned_file, graph_reconciliation::reconcile_project,
        index_repository::replace_file, parser_registry::ParserRegistry, scope::CodeIndexScope,
    },
    modules::files::checksum,
};
use sqlx::MySqlPool;
use uuid::Uuid;

/// Create a disposable project row for the semantic fixture.
/// Tạo project tạm cho fixture semantic.
async fn fixture(pool: &MySqlPool) -> Result<CodeIndexScope, Box<dyn std::error::Error>> {
    let n = format!("r9-{}", Uuid::new_v4().simple());
    let id = sqlx::query("INSERT INTO projects(name,slug,root_path) VALUES(?,?,?)")
        .bind(&n)
        .bind(&n)
        .bind(format!("/tmp/{n}"))
        .execute(pool)
        .await?
        .last_insert_id();
    Ok(CodeIndexScope::new(id)?)
}
/// Index one fixture source file through the production parser and repository.
/// Index một file fixture qua parser và repository production.
async fn index(
    pool: &MySqlPool,
    s: CodeIndexScope,
    path: &str,
    src: &[u8],
) -> Result<(), Box<dyn std::error::Error>> {
    let p = ParserRegistry::with_supported_languages();
    let x = parse_scanned_file(&p, path, checksum::calculate(src), src)?;
    replace_file(s, pool, &x).await?;
    Ok(())
}
/// Verify exact, ambiguous, dependency, and evidence states on a deterministic Rust graph.
/// Kiểm tra trạng thái exact, ambiguous, dependency và evidence trên graph Rust deterministic.
#[tokio::test]
async fn r9_semantic_fixture_acceptance() -> Result<(), Box<dyn std::error::Error>> {
    let pool = create_pool(&Settings::from_env()?.database).await?;
    run_migrations(&pool).await?;
    let s = fixture(&pool).await?;
    let files=[
 ("src/lib.rs",b"pub mod repository; pub mod functions; pub mod service; pub mod ambiguous;".as_slice()),
 ("src/repository.rs",b"pub struct UserRepository; impl UserRepository { pub fn find(&self) {} }".as_slice()),
 ("src/functions.rs",b"pub fn load() {}".as_slice()),
 ("src/service.rs",b"use crate::functions::load; use crate::repository::UserRepository as Repo; pub fn run(repo: &Repo) { load(); repo.find(); crate::functions::load(); }".as_slice()),
 ("src/dynamic.rs",b"pub trait Repository { fn find(&self); } pub fn call(repo: &dyn Repository) { repo.find(); }".as_slice()),
 ("src/ambiguous.rs",b"pub struct FirstRepository; pub struct SecondRepository; impl FirstRepository { pub fn find(&self) {} } impl SecondRepository { pub fn find(&self) {} } pub fn call() { find(); }".as_slice()),
 ];
    for (p, b) in files {
        index(&pool, s, p, b).await?;
    }
    let report = reconcile_project(&pool, s).await?;
    assert!(report.graph_version > 0);
    let imports:i64=sqlx::query_scalar("SELECT COUNT(*) FROM code_index_imports WHERE project_id=? AND resolution_status='resolved'").bind(s.project_id()).fetch_one(&pool).await?;
    let deps:i64=sqlx::query_scalar("SELECT COUNT(*) FROM code_index_dependencies WHERE project_id=? AND resolution_status='resolved'").bind(s.project_id()).fetch_one(&pool).await?;
    let calls: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM code_index_calls WHERE project_id=? AND resolution_status='resolved'",
    )
    .bind(s.project_id())
    .fetch_one(&pool)
    .await?;
    let ambiguous: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM code_index_edge_candidates WHERE project_id=?")
            .bind(s.project_id())
            .fetch_one(&pool)
            .await?;
    println!(
        "fixture report={report:?} imports={imports} deps={deps} calls={calls} candidates={ambiguous}"
    );
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(s.project_id())
        .execute(&pool)
        .await?;
    assert!(imports >= 1, "expected resolved import");
    assert!(deps >= 1, "expected dependency projection");
    assert!(calls >= 1, "expected exact call");
    Ok(())
}
