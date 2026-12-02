//! Baseline latency measurements for Phase 3 search decisions.
//! Đo latency baseline cho quyết định Phase 3 search.

use forgerust::{
    config::Settings,
    infrastructure::database::{migration::run_migrations, pool::create_pool},
    modules::{
        code_index::{
            file_scanner::parse_scanned_file, index_repository::replace_file,
            parser_registry::ParserRegistry, scope::CodeIndexScope,
        },
        files::checksum,
        tools::code_search::{SearchRequest, search},
    },
};
use sqlx::MySqlPool;
use std::time::Instant;
use uuid::Uuid;

/// Measure representative bounded search shapes and print latency samples.
/// Đo các dạng search bounded tiêu biểu và in mẫu latency.
#[tokio::test]
async fn search_baseline_matrix() {
    let settings = Settings::from_env().unwrap();
    let pool = create_pool(&settings.database).await.unwrap();
    run_migrations(&pool).await.unwrap();
    let name = format!("phase3-benchmark-{}", Uuid::new_v4().simple());
    let id = sqlx::query("INSERT INTO projects(name,slug,root_path) VALUES (?,?,?)")
        .bind(&name)
        .bind(&name)
        .bind(format!("/tmp/{name}"))
        .execute(&pool)
        .await
        .unwrap()
        .last_insert_id();
    let scope = CodeIndexScope::new(id).unwrap();
    for i in 0..20 {
        let path = format!("src/module_{i}.rs");
        let source = format!("pub fn register_user_{i}() {{}}\npub fn caller_{i}() {{}}\n");
        let scanned = parse_scanned_file(
            &ParserRegistry::with_supported_languages(),
            &path,
            checksum::calculate(source.as_bytes()),
            source.as_bytes(),
        )
        .unwrap();
        replace_file(scope, &pool, &scanned).await.unwrap();
    }
    sqlx::query("UPDATE code_index_metadata SET status='ready',index_version=1 WHERE project_id=?")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    let db_version: String = sqlx::query_scalar("SELECT VERSION()")
        .fetch_one(&pool)
        .await
        .unwrap();
    println!(
        "phase3_benchmark environment=db:{} build=debug files=20 pool_env=DATABASE_URL",
        db_version
    );
    let cases = [
        ("exact", "register_user_1", false, None),
        ("vietnamese", "đăng ký user", false, None),
        ("path", "caller", false, Some("src/module_1")),
        ("language", "register", false, None),
        ("empty", "does-not-exist", false, None),
        ("related", "caller", true, None),
    ];
    for (label, query, include_related, path) in cases {
        let mut samples = Vec::new();
        let mut result_count = 0;
        let mut related_count = 0;
        for _ in 0..10 {
            let started = Instant::now();
            let response = search(
                &pool,
                SearchRequest {
                    project_id: id,
                    query: query.into(),
                    language: None,
                    path_prefix: path.map(str::to_string),
                    kind: None,
                    limit: 10,
                    include_related,
                    relation: None,
                    related_limit: 10,
                    include_non_resolved: false,
                },
            )
            .await
            .unwrap();
            samples.push(started.elapsed().as_micros());
            result_count = response.results.len();
            related_count = response
                .results
                .iter()
                .map(|r| r.related.len())
                .sum::<usize>();
        }
        samples.sort_unstable();
        let percentile = |p: usize| samples[((samples.len() - 1) * p) / 100];
        println!(
            "phase3_benchmark case={label} p50_us={} p95_us={} p99_us={} min_us={} max_us={} results={result_count} related={related_count}",
            percentile(50),
            percentile(95),
            percentile(99),
            samples[0],
            samples[samples.len() - 1]
        );
    }
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
}

/// Keep the pool type referenced in this benchmark module's public test boundary.
/// Giữ kiểu pool được tham chiếu rõ trong boundary test của benchmark.
fn _pool_type(_: &MySqlPool) {}
