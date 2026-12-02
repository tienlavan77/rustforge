//! R14 candidate lifecycle and project-scope acceptance tests.
//! Test nghiệm thu vòng đời candidate và scope project của R14.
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
/// Create a temporary project scope for lifecycle tests.
/// Tạo scope project tạm cho test lifecycle.
async fn project(pool: &MySqlPool) -> CodeIndexScope {
    let n = format!("r14-{}", Uuid::new_v4().simple());
    let id = sqlx::query("INSERT INTO projects(name,slug,root_path) VALUES(?,?,?)")
        .bind(&n)
        .bind(&n)
        .bind(format!("/tmp/{n}"))
        .execute(pool)
        .await
        .unwrap()
        .last_insert_id();
    CodeIndexScope::new(id).unwrap()
}
/// Index fixture source through the real parser and repository.
/// Index source fixture qua parser và repository thật.
async fn index(pool: &MySqlPool, s: CodeIndexScope, path: &str, b: &[u8]) {
    let x = parse_scanned_file(
        &ParserRegistry::with_supported_languages(),
        path,
        checksum::calculate(b),
        b,
    )
    .unwrap();
    replace_file(s, pool, &x).await.unwrap();
}
/// Verify idempotent candidates and cross-project edge isolation.
/// Kiểm tra candidate idempotent và cách ly edge giữa các project.
#[tokio::test]
async fn candidate_lifecycle_and_cross_project_scope() {
    let pool = create_pool(&Settings::from_env().unwrap().database)
        .await
        .unwrap();
    run_migrations(&pool).await.unwrap();
    let a = project(&pool).await;
    let b = project(&pool).await;
    let lib = b"pub mod x;";
    let src=b"pub struct A; pub struct B; impl A { pub fn find(&self){} } impl B { pub fn find(&self){} } pub fn call(repo: &dyn R){repo.find();}";
    for s in [a, b] {
        index(&pool, s, "src/lib.rs", lib).await;
        index(&pool, s, "src/x.rs", src).await;
        reconcile_project(&pool, s).await.unwrap();
    }
    let count_a: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM code_index_edge_candidates WHERE project_id=?")
            .bind(a.project_id())
            .fetch_one(&pool)
            .await
            .unwrap();
    let before: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM code_index_edge_candidates WHERE project_id=?")
            .bind(a.project_id())
            .fetch_one(&pool)
            .await
            .unwrap();
    index(&pool, a, "src/x.rs", src).await;
    reconcile_project(&pool, a).await.unwrap();
    let after: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM code_index_edge_candidates WHERE project_id=?")
            .bind(a.project_id())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(count_a, before);
    assert_eq!(before, after);
    let edge_b: u64 = sqlx::query_scalar(
        "SELECT edge_id FROM code_index_edge_candidates WHERE project_id=? LIMIT 1",
    )
    .bind(b.project_id())
    .fetch_one(&pool)
    .await
    .unwrap();
    let leak: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM code_index_edge_candidates WHERE project_id=? AND edge_id=?",
    )
    .bind(a.project_id())
    .bind(edge_b)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(leak, 0);
    sqlx::query("DELETE FROM projects WHERE id IN (?,?)")
        .bind(a.project_id())
        .bind(b.project_id())
        .execute(&pool)
        .await
        .unwrap();
}
