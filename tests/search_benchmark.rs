//! Baseline latency measurements for Phase 3 search decisions.
//! Đo latency baseline cho quyết định Phase 3 search.

use forgerust::{
    config::Settings,
    infrastructure::database::{migration::run_migrations, pool::create_pool},
    modules::{
        code_index::{
            file_scanner::parse_scanned_file, graph_reconciliation::reconcile_project,
            index_repository::replace_file, parser_registry::ParserRegistry, scope::CodeIndexScope,
            search_repository::related_query,
        },
        files::checksum,
        tools::code_search::{SearchRequest, SearchResponse, search},
    },
};
use sqlx::{MySqlPool, Row};
use std::{
    env,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Instant,
};
use tokio::{
    sync::Semaphore,
    task::JoinSet,
    time::{Duration, timeout},
};
use uuid::Uuid;

struct InFlightGuard(Arc<AtomicUsize>);
impl Drop for InFlightGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

enum BenchmarkTask {
    Success(u128, SearchResponse),
    RequestError,
    Timeout,
}

/// Measure representative bounded search shapes and print latency samples.
/// Đo các dạng search bounded tiêu biểu và in mẫu latency.
#[tokio::test]
async fn search_baseline_matrix() {
    let settings = Settings::from_env().unwrap();
    let pool = create_pool(&settings.database).await.unwrap();
    run_migrations(&pool).await.unwrap();
    let name = format!("phase3-benchmark-{}", Uuid::new_v4().simple());
    let root: PathBuf = env::current_dir()
        .unwrap()
        .join(".forgerust/tmp")
        .join(&name);
    let id = sqlx::query("INSERT INTO projects(name,slug,root_path) VALUES (?,?,?)")
        .bind(&name)
        .bind(&name)
        .bind(root.to_string_lossy().as_ref())
        .execute(&pool)
        .await
        .unwrap()
        .last_insert_id();
    let files = forgerust::modules::files::service::FileService::new(pool.clone());
    files.create_project_root(id).await.unwrap();
    let scope = CodeIndexScope::new(id).unwrap();
    let file_count = std::env::var("SEARCH_BENCHMARK_FILES")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(20)
        .min(500);
    let repetitions = std::env::var("SEARCH_BENCHMARK_REPETITIONS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(10)
        .min(100);
    let symbols_per_file = std::env::var("SEARCH_BENCHMARK_SYMBOLS_PER_FILE")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(2)
        .clamp(1, 20);
    let concurrency = std::env::var("SEARCH_BENCHMARK_CONCURRENCY")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(1)
        .clamp(1, 16);
    for i in 0..file_count {
        let path = format!("src/module_{i}.rs");
        let source = (0..symbols_per_file)
            .map(|n| format!("pub fn register_user_{i}_{n}() {{}}\n"))
            .collect::<String>();
        let scanned = parse_scanned_file(
            &ParserRegistry::with_supported_languages(),
            &path,
            checksum::calculate(source.as_bytes()),
            source.as_bytes(),
        )
        .unwrap();
        replace_file(scope, &pool, &scanned).await.unwrap();
    }
    for (path, source) in [
        (
            "src/lib.rs",
            b"pub mod functions; pub mod service;".as_slice(),
        ),
        ("src/functions.rs", b"pub fn load() {}".as_slice()),
        (
            "src/service.rs",
            b"use crate::functions::load; pub fn run() { load(); }".as_slice(),
        ),
    ] {
        let scanned = parse_scanned_file(
            &ParserRegistry::with_supported_languages(),
            path,
            checksum::calculate(source),
            source,
        )
        .unwrap();
        replace_file(scope, &pool, &scanned).await.unwrap();
    }
    reconcile_project(&pool, scope).await.unwrap();
    let db_version: String = sqlx::query_scalar("SELECT VERSION()")
        .fetch_one(&pool)
        .await
        .unwrap();
    println!(
        "phase3_benchmark environment=db:{} build=debug files={} symbols_per_file={} repetitions={} concurrency={}",
        db_version, file_count, symbols_per_file, repetitions, concurrency
    );
    let plan = sqlx::query(
        "EXPLAIN SELECT id,path,language FROM code_index_files WHERE project_id=? AND path LIKE ? LIMIT ?",
    )
    .bind(id)
    .bind("src/%")
    .bind(10_u32)
    .fetch_all(&pool)
    .await
    .expect("shape=seed_file_access EXPLAIN must succeed");
    assert!(
        !plan.is_empty(),
        "shape=seed_file_access EXPLAIN returned no plan"
    );
    let summary = plan
        .iter()
        .map(|row| {
            (
                row.try_get::<String, _>("table").unwrap_or_default(),
                row.try_get::<String, _>("type").unwrap_or_default(),
                row.try_get::<String, _>("key").unwrap_or_default(),
                row.try_get::<u64, _>("rows").ok(),
            )
        })
        .collect::<Vec<_>>();
    println!("phase3_query_plan shape=seed_file_access summary={summary:?}");
    for relation in ["imports", "dependencies", "calls", "references", "tests"] {
        let label = format!("related_{relation}");
        let query = related_query(relation, false).expect("relation is allowlisted");
        let explain = format!("EXPLAIN {query}");
        let rows = sqlx::query(&explain)
            .bind(id)
            .bind("src/module_1.rs")
            .bind(10_u32)
            .fetch_all(&pool)
            .await
            .unwrap_or_else(|error| panic!("shape={label} EXPLAIN failed: {error}"));
        assert!(!rows.is_empty(), "shape={label} EXPLAIN returned no plan");
        let summary = rows
            .iter()
            .map(|row| {
                (
                    row.try_get::<String, _>("table").unwrap_or_default(),
                    row.try_get::<String, _>("type").unwrap_or_default(),
                    row.try_get::<String, _>("key").unwrap_or_default(),
                    row.try_get::<u64, _>("rows").ok(),
                )
            })
            .collect::<Vec<_>>();
        println!("phase3_query_plan shape={label} summary={summary:?}");
    }
    let cases = [
        ("exact", "register_user_1", false, None, None),
        ("vietnamese", "đăng ký user", false, None, None),
        ("path", "caller", false, Some("src/module_1"), None),
        ("language", "register", false, None, None),
        ("empty", "does-not-exist", false, None, None),
        ("related", "run", true, None, Some("imports")),
    ];
    for (label, query, include_related, path, relation) in cases {
        let mut samples = Vec::new();
        let mut result_count = 0;
        let mut related_count = 0;
        let mut join_errors = 0;
        let semaphore = Arc::new(Semaphore::new(concurrency));
        let in_flight = Arc::new(AtomicUsize::new(0));
        let max_in_flight = Arc::new(AtomicUsize::new(0));
        let errors = Arc::new(AtomicUsize::new(0));
        let timeouts = Arc::new(AtomicUsize::new(0));
        let mut tasks: JoinSet<Result<BenchmarkTask, String>> = JoinSet::new();
        for _ in 0..repetitions {
            let permit = semaphore.clone().acquire_owned().await.unwrap();
            let pool = pool.clone();
            let query = query.to_string();
            let path = path.map(str::to_string);
            let in_flight = in_flight.clone();
            let max_in_flight = max_in_flight.clone();
            tasks.spawn(async move {
                let _permit = permit;
                let current = in_flight.fetch_add(1, Ordering::SeqCst) + 1;
                max_in_flight.fetch_max(current, Ordering::SeqCst);
                let _guard = InFlightGuard(in_flight.clone());
                let started = Instant::now();
                let response = match timeout(
                    Duration::from_secs(30),
                    search(
                        &pool,
                        SearchRequest {
                            project_id: id,
                            query,
                            language: None,
                            path_prefix: path,
                            kind: None,
                            limit: 10,
                            include_related,
                            relation: relation.map(str::to_string),
                            related_limit: 10,
                            include_non_resolved: false,
                        },
                    ),
                )
                .await
                {
                    Err(_) => return Ok(BenchmarkTask::Timeout),
                    Ok(Err(_)) => return Ok(BenchmarkTask::RequestError),
                    Ok(Ok(response)) => response,
                };
                Ok(BenchmarkTask::Success(
                    started.elapsed().as_micros(),
                    response,
                ))
            });
        }
        while let Some(result) = tasks.join_next().await {
            match result {
                Ok(Ok(BenchmarkTask::Success(elapsed, response))) => {
                    samples.push(elapsed);
                    result_count = response.results.len();
                    related_count = response.results.iter().map(|r| r.related.len()).sum();
                }
                Ok(Ok(BenchmarkTask::RequestError)) => {
                    errors.fetch_add(1, Ordering::SeqCst);
                }
                Ok(Ok(BenchmarkTask::Timeout)) => {
                    timeouts.fetch_add(1, Ordering::SeqCst);
                }
                Ok(Err(_)) => {
                    errors.fetch_add(1, Ordering::SeqCst);
                }
                Err(_) => join_errors += 1,
            }
        }
        assert!(
            !samples.is_empty(),
            "case={label} produced no successful samples"
        );
        assert_eq!(
            errors.load(Ordering::SeqCst),
            0,
            "case={label} request errors"
        );
        assert_eq!(timeouts.load(Ordering::SeqCst), 0, "case={label} timeouts");
        assert_eq!(join_errors, 0, "case={label} join errors");
        assert_eq!(
            samples.len(),
            repetitions,
            "case={label} incomplete samples"
        );
        assert!(max_in_flight.load(Ordering::SeqCst) <= concurrency);
        if label == "related" {
            assert!(result_count > 0);
            assert!(
                related_count > 0,
                "relation fixture returned no related rows"
            );
            println!(
                "relation_fixture=production_path relation=imports relation_rows={related_count}"
            );
        }
        samples.sort_unstable();
        let percentile = |p: usize| samples[((samples.len() - 1) * p) / 100];
        println!(
            "phase3_benchmark case={label} mode=concurrent configured_concurrency={concurrency} actual_in_flight_max={} samples={} errors={} timeouts={} join_errors={} p50_us={} p95_us={} p99_us={} min_us={} max_us={} results={result_count} related={related_count}",
            max_in_flight.load(Ordering::SeqCst),
            samples.len(),
            errors.load(Ordering::SeqCst),
            timeouts.load(Ordering::SeqCst),
            join_errors,
            percentile(50),
            percentile(95),
            percentile(99),
            samples[0],
            samples[samples.len() - 1]
        );
    }
    files.remove_project_root(id).await.unwrap();
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
}

/// Keep the pool type referenced in this benchmark module's public test boundary.
/// Giữ kiểu pool được tham chiếu rõ trong boundary test của benchmark.
fn _pool_type(_: &MySqlPool) {}
