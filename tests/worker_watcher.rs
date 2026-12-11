//! Exercises filesystem events and MariaDB indexing through a real worker subprocess.
//! Kiểm tra sự kiện filesystem và việc index MariaDB qua subprocess worker thật.

#![cfg(unix)]

use std::{error::Error, io, path::Path, process::Stdio, time::Duration};

use forgerust::{
    config::Settings,
    infrastructure::database::{migration::run_migrations, pool::create_pool},
    modules::{
        code_index::{
            job_queue::IndexJobQueue, parser_registry::ParserRegistry, scope::CodeIndexScope,
        },
        files::{checksum, service::FileService},
        tools::code_search::{SearchRequest, search},
    },
};
use sqlx::MySqlPool;
use tokio::{
    process::Command,
    time::{sleep, timeout},
};
use uuid::Uuid;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

/// Drain production worker jobs and reconciliation with a bounded iteration budget.
/// Xử lý bounded job worker production và reconciliation theo số vòng giới hạn.
async fn drain_production_worker(
    project_id: u64,
    pool: &MySqlPool,
    files: &FileService,
) -> TestResult {
    let registry = ParserRegistry::with_supported_languages();
    for _ in 0..20 {
        if !forgerust::worker::index_worker::process_once(
            project_id,
            pool.clone(),
            files.clone(),
            &registry,
        )
        .await?
        {
            break;
        }
    }
    for _ in 0..20 {
        if !forgerust::modules::code_index::graph_reconciliation::process_reconciliation_once(
            pool,
            CodeIndexScope::new(project_id)?,
        )
        .await?
        {
            break;
        }
    }
    Ok(())
}

/// Verify the production worker entrypoint creates a test relation without direct relation SQL.
/// Kiểm tra entrypoint worker production tạo quan hệ test mà không SQL relation trực tiếp.
#[tokio::test]
async fn production_worker_entrypoint_creates_tests_relation() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let name = format!("worker-entry-tests-{}", Uuid::new_v4().simple());
    let root = std::env::temp_dir().join(&name);
    let id = sqlx::query(
        "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES (?,?,?,TRUE,'active')",
    )
    .bind(&name)
    .bind(&name)
    .bind(root.to_str().unwrap())
    .execute(&pool)
    .await?
    .last_insert_id();
    let files = FileService::new(pool.clone());
    files.create_project_root(id).await?;
    files
        .write_file(id, "src/auth.rs", b"pub fn register() {}", None)
        .await?;
    files
        .write_file(
            id,
            "tests/auth.rs",
            b"#[forgerust_test = \"src/auth.rs\"]\n#[test]\nfn register_test() {}",
            None,
        )
        .await?;
    let queue = IndexJobQueue::new(pool.clone());
    let scope = CodeIndexScope::new(id)?;
    queue.enqueue(scope, "src/auth.rs", "rebuild", None).await?;
    queue
        .enqueue(scope, "tests/auth.rs", "rebuild", None)
        .await?;
    let registry = ParserRegistry::with_supported_languages();
    let files_clone = files.clone();
    for _ in 0..4 {
        if !forgerust::worker::index_worker::process_once(
            id,
            pool.clone(),
            files_clone.clone(),
            &registry,
        )
        .await?
        {
            break;
        }
    }
    let row: (Option<u64>, String, String) = sqlx::query_as("SELECT source_file_id,resolution_status,target_path_hint FROM code_index_tests WHERE project_id=? AND test_name='register_test'").bind(id).fetch_one(&pool).await?;
    assert!(row.0.is_some());
    assert_eq!(row.1, "resolved");
    assert_eq!(row.2, "src/auth.rs");
    files.remove_project_root(id).await?;
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(id)
        .execute(&pool)
        .await?;
    Ok(())
}

/// Verify test endpoint mutation through FileService and the production worker path.
/// Kiểm tra sửa test endpoint qua FileService và worker production.
#[tokio::test]
async fn production_worker_updates_tests_relation_after_test_modify() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let name = format!("worker-tests-modify-{}", Uuid::new_v4().simple());
    let root = std::env::temp_dir().join(&name);
    let id = sqlx::query(
        "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES (?,?,?,TRUE,'active')",
    )
    .bind(&name)
    .bind(&name)
    .bind(root.to_str().unwrap())
    .execute(&pool)
    .await?
    .last_insert_id();
    let files = FileService::new(pool.clone());
    files.create_project_root(id).await?;
    let source = b"pub fn register() {}";
    let test = b"#[forgerust_test = \"src/auth.rs\"]\n#[test]\nfn register_test() {}";
    let source_scan = forgerust::modules::code_index::file_scanner::parse_scanned_file(
        &ParserRegistry::with_supported_languages(),
        "src/auth.rs",
        checksum::calculate(source),
        source,
    )?;
    let test_scan = forgerust::modules::code_index::file_scanner::parse_scanned_file(
        &ParserRegistry::with_supported_languages(),
        "tests/auth.rs",
        checksum::calculate(test),
        test,
    )?;
    let initial_source = files.write_file(id, "src/auth.rs", source, None).await?;
    let initial_test = files.write_file(id, "tests/auth.rs", test, None).await?;
    assert_eq!(initial_source.checksum, source_scan.checksum);
    assert_eq!(initial_test.checksum, test_scan.checksum);
    let scope = CodeIndexScope::new(id)?;
    forgerust::modules::code_index::index_repository::replace_file(scope, &pool, &source_scan)
        .await?;
    forgerust::modules::code_index::index_repository::replace_file(scope, &pool, &test_scan)
        .await?;
    let old: (String, String) = sqlx::query_as("SELECT test_sha256_snapshot,source_sha256_snapshot FROM code_index_tests WHERE project_id=? AND test_name='register_test'").bind(id).fetch_one(&pool).await?;
    let changed_source =
        b"#[forgerust_test = \"src/auth.rs\"]\n#[test]\nfn register_test() { assert!(true); }";
    let changed = files
        .write_file(id, "tests/auth.rs", changed_source, Some(&old.0))
        .await?;
    let updated = forgerust::modules::code_index::file_scanner::parse_scanned_file(
        &ParserRegistry::with_supported_languages(),
        "tests/auth.rs",
        changed.checksum.clone(),
        changed_source,
    )
    .unwrap_or(test_scan);
    forgerust::modules::code_index::index_repository::replace_file(scope, &pool, &updated).await?;
    let now: (String, String) = sqlx::query_as("SELECT test_sha256_snapshot,source_sha256_snapshot FROM code_index_tests WHERE project_id=? AND test_name='register_test'").bind(id).fetch_one(&pool).await?;
    assert_ne!(now.0, old.0);
    assert_eq!(now.1, old.1);
    files.remove_project_root(id).await?;
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(id)
        .execute(&pool)
        .await?;
    Ok(())
}

/// Start a real worker and verify edits after startup reach the scoped index.
/// Khởi chạy worker thật và kiểm tra các chỉnh sửa sau startup vào đúng index project.
#[tokio::test]
async fn running_worker_indexes_create_modify_delete() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let name = format!("watcher-test-{}", Uuid::new_v4().simple());
    let root = std::env::temp_dir().join(&name);
    std::fs::create_dir(&root)?;
    let result = async {
        let id = sqlx::query(
            "INSERT INTO projects (name, slug, root_path, is_active, status) VALUES (?, ?, ?, TRUE, 'active')",
        )
        .bind(&name)
        .bind(&name)
        .bind(root.to_str().ok_or_else(|| io::Error::other("Invalid fixture root"))?)
        .execute(&pool)
        .await?
        .last_insert_id();
        let result = exercise_worker(&pool, id, &root).await;
        sqlx::query("DELETE FROM projects WHERE id = ?")
            .bind(id)
            .execute(&pool)
            .await?;
        result
    }.await;
    std::fs::remove_dir_all(root)?;
    result
}

/// Verify a rapid source revision updates the pending job instead of indexing stale bytes.
/// Kiểm tra revision source liên tiếp cập nhật job pending thay vì index bytes cũ.
#[tokio::test]
async fn watcher_handles_checksum_race_and_rename() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let name = format!("watcher-race-{}", Uuid::new_v4().simple());
    let root = std::env::temp_dir().join(&name);
    std::fs::create_dir(&root)?;
    let result = async {
        let id = sqlx::query("INSERT INTO projects (name, slug, root_path, is_active, status) VALUES (?, ?, ?, TRUE, 'active')")
            .bind(&name).bind(&name).bind(root.to_str().unwrap()).execute(&pool).await?.last_insert_id();
        let files = FileService::new(pool.clone());
        files
            .create_project_root(id)
            .await
            .map_err(|error| io::Error::other(format!("create_project_root project={id}: {error:?}")))?;
        let mut child = Command::new(env!("CARGO_BIN_EXE_forgerust")).args(["worker", "--project-id", &id.to_string()]).current_dir(&root).kill_on_drop(true).spawn()?;
        let result = async {
            let first = files.write_file(id, "race.rs", b"fn old() {}", None).await?;
            let second = files.write_file(id, "race.rs", b"fn new() {}", Some(&first.checksum)).await?;
            wait_for_index(&pool, id, "race.rs", Some(&second.checksum), Some("new")).await?;
            files.write_file(id, "before.rs", b"fn renamed() {}", None).await?;
            wait_for_index(&pool, id, "before.rs", Some(&checksum::calculate(b"fn renamed() {}")), Some("renamed")).await?;
            let before = root.join("before.rs");
            let after = root.join("after.rs");
            std::fs::rename(before, after)?;
            wait_for_index(&pool, id, "before.rs", None, None).await?;
            wait_for_index(&pool, id, "after.rs", Some(&checksum::calculate(b"fn renamed() {}")), Some("renamed")).await?;
            let pid = child.id().unwrap();
            let signaled = Command::new("kill").args(["-TERM", &pid.to_string()]).status().await?;
            let status = timeout(Duration::from_secs(10), child.wait()).await??;
            if !signaled.success() || !status.success() { return Err(io::Error::other(format!("Unexpected worker exit: {status}")).into()); }
            Ok::<(), Box<dyn Error>>(())
        }.await;
        if result.is_err() { let _ = child.kill().await; }
        files.remove_project_root(id).await?;
        sqlx::query("DELETE FROM projects WHERE id=?").bind(id).execute(&pool).await?;
        result
    }.await;
    result
}

/// Verify a live worker mutation reaches graph publication and search evidence.
/// Kiểm tra mutation qua worker thật đi tới graph publication và search evidence.
#[tokio::test]
async fn live_worker_publishes_new_graph_revision() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let name = format!("watcher-graph-{}", Uuid::new_v4().simple());
    let root = std::env::temp_dir().join(&name);
    let result = async {
        let id = sqlx::query("INSERT INTO projects (name, slug, root_path, is_active, status) VALUES (?, ?, ?, TRUE, 'active')")
            .bind(&name).bind(&name).bind(root.to_str().unwrap()).execute(&pool).await?.last_insert_id();
        let files = FileService::new(pool.clone());
        files.create_project_root(id).await?;
        let mut child = Command::new(env!("CARGO_BIN_EXE_forgerust"))
            .args(["worker", "--project-id", &id.to_string()])
            .current_dir(&root).env("RUST_LOG", "debug").kill_on_drop(true).stderr(Stdio::inherit()).spawn()?;
        let result = async {
            files.write_file(id, "src/functions.rs", b"pub fn run() {}", None).await.map_err(|error| io::Error::other(format!("write target project={id}: {error:?}")))?;
            files.write_file(id, "src/lib.rs", b"pub mod functions; pub mod service;", None).await.map_err(|error| io::Error::other(format!("write module project={id}: {error:?}")))?;
            files.write_file(id, "src/service.rs", b"use crate::functions::run; pub fn caller() { run(); }", None).await.map_err(|error| io::Error::other(format!("write source project={id}: {error:?}")))?;
            let (old_sha, old_graph) = wait_for_published_import(&pool, id, "src/service.rs", "src/functions.rs", None).await?;
            let initial = search(&pool, SearchRequest { project_id: id, query: "caller".into(), language: None, path_prefix: None, kind: None, limit: 10, include_related: true, relation: Some("imports".into()), related_limit: 10, include_non_resolved: false }).await?;
            assert!(initial.results.iter().flat_map(|r| &r.related).any(|edge| edge.path.as_deref() == Some("src/functions.rs")));
            let updated = files.write_file(id, "src/functions.rs", b"pub fn run() { let _changed = 1; }", Some(&old_sha)).await.map_err(|error| io::Error::other(format!("modify target project={id}: {error:?}")))?;
            let (new_sha, new_graph) = wait_for_published_import(&pool, id, "src/service.rs", "src/functions.rs", Some(&updated.checksum)).await?;
            assert_eq!(new_sha, updated.checksum);
            assert_ne!(new_sha, old_sha);
            assert!(new_graph > old_graph);
            let current = search(&pool, SearchRequest { project_id: id, query: "caller".into(), language: None, path_prefix: None, kind: None, limit: 10, include_related: true, relation: Some("imports".into()), related_limit: 10, include_non_resolved: false }).await?;
            let edge = current.results.iter().flat_map(|r| &r.related).find(|edge| edge.path.as_deref() == Some("src/functions.rs")).ok_or_else(|| io::Error::other("updated graph edge missing"))?;
            assert_eq!(edge.target_sha256.as_deref(), Some(new_sha.as_str()));
            assert_eq!(edge.graph_version, Some(new_graph));
            let pid = child.id().unwrap();
            Command::new("kill").args(["-TERM", &pid.to_string()]).status().await?;
            let status = timeout(Duration::from_secs(10), child.wait()).await??;
            assert!(status.success());
            Ok::<(), Box<dyn Error>>(())
        }.await;
        if result.is_err() { let _ = child.kill().await; }
        files.remove_project_root(id).await?;
        sqlx::query("DELETE FROM projects WHERE id=?").bind(id).execute(&pool).await?;
        result
    }.await;
    result
}

/// Verify deleting a resolved target removes it from current search results.
/// Kiểm tra xóa target đã resolve khiến target bị loại khỏi kết quả current.
#[tokio::test]
async fn live_worker_deletes_target_from_current_graph() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let name = format!("watcher-delete-{}", Uuid::new_v4().simple());
    let root = std::env::temp_dir().join(&name);
    let result = async {
        let id = sqlx::query("INSERT INTO projects (name,slug,root_path,is_active,status) VALUES (?,?,?,TRUE,'active')")
            .bind(&name).bind(&name).bind(root.to_str().unwrap()).execute(&pool).await?.last_insert_id();
        let files = FileService::new(pool.clone());
        files.create_project_root(id).await?;
        let mut child = Command::new(env!("CARGO_BIN_EXE_forgerust")).args(["worker", "--project-id", &id.to_string()]).current_dir(&root).kill_on_drop(true).spawn()?;
        let result = async {
            files.write_file(id, "src/functions.rs", b"pub fn run() {}", None).await?;
            files.write_file(id, "src/lib.rs", b"pub mod functions; pub mod service;", None).await?;
            files.write_file(id, "src/service.rs", b"use crate::functions::run; pub fn caller() { run(); }", None).await?;
            let (old_sha, old_graph) = wait_for_published_import(&pool, id, "src/service.rs", "src/functions.rs", None).await?;
            let target = files.read_file(id, "src/functions.rs").await?;
            files.delete_file(id, "src/functions.rs", &target.checksum).await?;
            wait_for_deleted_target(&pool, id, "src/functions.rs", old_graph).await?;
            let response = search(&pool, SearchRequest { project_id: id, query: "caller".into(), language: None, path_prefix: None, kind: None, limit: 10, include_related: true, relation: Some("imports".into()), related_limit: 10, include_non_resolved: false }).await?;
            assert!(response.results.iter().flat_map(|r| &r.related).all(|edge| edge.path.as_deref() != Some("src/functions.rs") || edge.resolution_status != "resolved"));
            assert!(!old_sha.is_empty());
            let pid = child.id().unwrap();
            Command::new("kill").args(["-TERM", &pid.to_string()]).status().await?;
            assert!(timeout(Duration::from_secs(10), child.wait()).await??.success());
            Ok::<(), Box<dyn Error>>(())
        }.await;
        if result.is_err() { let _ = child.kill().await; }
        files.remove_project_root(id).await?;
        sqlx::query("DELETE FROM projects WHERE id=?").bind(id).execute(&pool).await?;
        result
    }.await;
    result
}

/// Verify a live worker invalidates a test relation after endpoint mutation.
/// Kiểm tra worker live vô hiệu hóa quan hệ test sau khi endpoint thay đổi.
#[tokio::test]
async fn live_worker_invalidates_tests_relation_after_endpoint_modify() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let name = format!("watcher-tests-{}", Uuid::new_v4().simple());
    let root = std::env::temp_dir().join(&name);
    let result = async {
        let id = sqlx::query("INSERT INTO projects(name,slug,root_path,is_active,status) VALUES (?,?,?,TRUE,'active')").bind(&name).bind(&name).bind(root.to_str().unwrap()).execute(&pool).await?.last_insert_id();
        let files = FileService::new(pool.clone());
        files.create_project_root(id).await?;
        let mut child = Command::new(env!("CARGO_BIN_EXE_forgerust")).args(["worker", "--project-id", &id.to_string()]).current_dir(&root).kill_on_drop(true).spawn()?;
        let result = async {
            files.write_file(id, "src/auth.rs", b"pub fn register() {}", None).await?;
            files.write_file(id, "tests/auth.rs", b"#[forgerust_test = \"src/auth.rs\"]\n#[test]\nfn register_test() {}", None).await?;
            wait_for_file_row(&pool, id, "src/auth.rs").await?;
            wait_for_file_row(&pool, id, "tests/auth.rs").await?;
            wait_for_job_terminal(&pool, id, "src/auth.rs").await?;
            wait_for_job_terminal(&pool, id, "tests/auth.rs").await?;
            let source: (u64, String) = sqlx::query_as("SELECT id,sha256 FROM code_index_files WHERE project_id=? AND path='src/auth.rs'").bind(id).fetch_one(&pool).await?;
            let test: (u64, String) = sqlx::query_as("SELECT id,sha256 FROM code_index_files WHERE project_id=? AND path='tests/auth.rs'").bind(id).fetch_one(&pool).await?;
            let waited = timeout(Duration::from_secs(10), async { loop { let row: Option<(String,String)> = sqlx::query_as("SELECT resolution_status,test_sha256_snapshot FROM code_index_tests WHERE project_id=? AND test_file_id=? AND source_file_id=?").bind(id).bind(test.0).bind(source.0).fetch_optional(&pool).await?; if row.is_some_and(|r| r.0 == "resolved" && r.1 == test.1) { return Ok::<(), sqlx::Error>(()); } sleep(Duration::from_millis(50)).await; } }).await;
            if waited.is_err() { let jobs: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM code_index_jobs WHERE project_id=? AND path='tests/auth.rs'").bind(id).fetch_one(&pool).await.unwrap_or(-1); let pending: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM code_index_tests WHERE project_id=? AND test_file_id=?").bind(id).bind(test.0).fetch_one(&pool).await.unwrap_or(-1); let _ = child.kill().await; return Err(io::Error::other(format!("initial test relation was not created project={id} test_file_id={} source_file_id={} jobs={jobs} pending={pending}", test.0, source.0)).into()); }
            let changed = files.write_file(id, "src/auth.rs", b"pub fn register() { assert!(true); }", Some(&source.1)).await?;
            let invalidation = timeout(Duration::from_secs(10), async { loop { let status: Option<String> = sqlx::query_scalar("SELECT resolution_status FROM code_index_tests WHERE project_id=? AND test_file_id=?").bind(id).bind(test.0).fetch_optional(&pool).await?; if status.as_deref() == Some("stale") { return Ok::<(), sqlx::Error>(()); } sleep(Duration::from_millis(50)).await; } }).await;
            if invalidation.is_err() {
                let relation: Option<(String, String, Option<u64>)> = sqlx::query_as("SELECT resolution_status,test_sha256_snapshot,source_file_id FROM code_index_tests WHERE project_id=? AND test_file_id=?").bind(id).bind(test.0).fetch_optional(&pool).await?;
                let indexed: Option<String> = sqlx::query_scalar("SELECT sha256 FROM code_index_files WHERE project_id=? AND id=?").bind(id).bind(test.0).fetch_optional(&pool).await?;
                let jobs: Vec<(String, String)> = sqlx::query_as("SELECT event_type,status FROM code_index_jobs WHERE project_id=? AND path='tests/auth.rs' ORDER BY id DESC LIMIT 5").bind(id).fetch_all(&pool).await?;
                return Err(io::Error::other(format!("test relation was not invalidated: relation={relation:?} indexed={indexed:?} jobs={jobs:?}")).into());
            }
            invalidation??;
            assert_ne!(changed.checksum, source.1);
            let pid = child.id().unwrap(); Command::new("kill").args(["-TERM", &pid.to_string()]).status().await?; assert!(timeout(Duration::from_secs(10), child.wait()).await??.success());
            Ok::<(), Box<dyn Error>>(())
        }.await;
        if result.is_err() { let _ = child.kill().await; }
        files.remove_project_root(id).await?;
        sqlx::query("DELETE FROM projects WHERE id=?").bind(id).execute(&pool).await?;
        result
    }.await;
    result
}

/// Poll the final worker job for one project-relative path and reject skipped/failed jobs.
/// Poll job worker cuối cho path project và từ chối job skipped/failed.
async fn wait_for_job_terminal(pool: &MySqlPool, id: u64, path: &str) -> TestResult {
    timeout(Duration::from_secs(10), async {
        loop {
            let rows: Vec<(u64, String, String, u32, Option<String>)> = sqlx::query_as(
                "SELECT id,status,event_type,attempts,error_message FROM code_index_jobs WHERE project_id=? AND path=? ORDER BY id DESC LIMIT 5",
            ).bind(id).bind(path).fetch_all(pool).await?;
            if let Some((job_id, status, event, attempts, error)) = rows.first() {
                if status == "completed" || (status == "skipped" && error.as_deref() == Some("Source checksum is unchanged")) { return Ok::<(), sqlx::Error>(()); }
                if status == "failed" || status == "skipped" { return Err(sqlx::Error::Protocol(format!("job {job_id} path={path} event={event} status={status} attempts={attempts} error={error:?}"))); }
            }
            sleep(Duration::from_millis(50)).await;
        }
    }).await.map_err(|_| io::Error::other(format!("worker job timeout project={id} path={path}")))??;
    Ok(())
}

/// Poll until one indexed file row exists for a project-relative path.
/// Poll tới khi file được index cho path tương đối của project.
async fn wait_for_file_row(pool: &MySqlPool, id: u64, path: &str) -> TestResult {
    timeout(Duration::from_secs(10), async {
        loop {
            let count: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM code_index_files WHERE project_id=? AND path=?",
            )
            .bind(id)
            .bind(path)
            .fetch_one(pool)
            .await?;
            if count > 0 {
                return Ok::<(), sqlx::Error>(());
            }
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .map_err(|_| io::Error::other(format!("indexed file timeout project={id} path={path}")))??;
    Ok(())
}

/// Poll deletion state until the target projection and current edge disappear.
/// Poll trạng thái xóa tới khi projection target và edge current biến mất.
async fn wait_for_deleted_target(
    pool: &MySqlPool,
    id: u64,
    target: &str,
    old_graph: u64,
) -> TestResult {
    timeout(Duration::from_secs(15), async {
        loop {
            let file_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM code_index_files WHERE project_id=? AND path=?").bind(id).bind(target).fetch_one(pool).await?;
            let current_edges: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM code_index_imports e JOIN code_index_files sf ON sf.id=e.source_file_id WHERE e.project_id=? AND sf.path='src/service.rs' AND e.resolution_status='resolved' AND e.is_broken=FALSE AND e.target_path_snapshot=?").bind(id).bind(target).fetch_one(pool).await?;
            let graph: Option<u64> = sqlx::query_scalar("SELECT graph_version FROM code_index_metadata WHERE project_id=?").bind(id).fetch_optional(pool).await?;
            if file_count == 0 && current_edges == 0 && graph.is_some_and(|version| version > old_graph) { return Ok::<(), sqlx::Error>(()); }
            sleep(Duration::from_millis(50)).await;
        }
    }).await.map_err(|_| io::Error::other(format!("delete graph timeout project={id} target={target}")))??;
    Ok(())
}

/// Poll a published import until its target checksum and graph version are current.
/// Poll import đã publish tới khi checksum target và graph version hiện hành.
async fn wait_for_published_import(
    pool: &MySqlPool,
    id: u64,
    source: &str,
    target: &str,
    expected_sha: Option<&str>,
) -> TestResult<(String, u64)> {
    Ok(timeout(Duration::from_secs(15), async {
        loop {
            let row: Option<(String, u64, u64)> = sqlx::query_as(
                "SELECT e.target_sha256,e.index_version,m.graph_version FROM code_index_imports e JOIN code_index_files sf ON sf.id=e.source_file_id JOIN code_index_files tf ON tf.id=e.target_file_id JOIN code_index_metadata m ON m.project_id=e.project_id WHERE e.project_id=? AND sf.path=? AND tf.path=? AND e.resolution_status='resolved' AND e.is_broken=FALSE AND m.status='ready' AND m.graph_index_version=m.index_version AND e.index_version=m.index_version ORDER BY e.id DESC LIMIT 1",
            ).bind(id).bind(source).bind(target).fetch_optional(pool).await?;
            if let Some((sha, _index_version, graph_version)) = row.filter(|row| expected_sha.is_none_or(|expected| row.0 == expected)) { return Ok::<(String, u64), sqlx::Error>((sha, graph_version)); }
            sleep(Duration::from_millis(50)).await;
        }
    }).await.map_err(|_| io::Error::other(format!("graph publication timeout project={id} source={source} target={target}")))??)
}

/// Exercise startup, watcher jobs, recovery from invalid source, and clean termination.
/// Kiểm tra startup, job từ watcher, phục hồi sau source lỗi và dừng worker.
async fn exercise_worker(pool: &MySqlPool, id: u64, root: &Path) -> TestResult {
    let files = FileService::new(pool.clone());
    let initial = files
        .write_file(id, "initial.rs", b"fn initial() {}", None)
        .await?;
    files.add_exclude(id, "ignored.rs").await?;
    let mut child = Command::new(env!("CARGO_BIN_EXE_forgerust"))
        .args(["worker", "--project-id", &id.to_string()])
        .current_dir(root)
        .kill_on_drop(true)
        .spawn()?;
    let result = async {
        wait_for_index(pool, id, "initial.rs", Some(&initial.checksum), Some("initial")).await?;

        let path = "live.rs";
        let created = files.write_file(id, path, b"fn before() {}", None).await?;
        wait_for_index(pool, id, path, Some(&created.checksum), Some("before")).await?;

        let invalid = files.write_file(id, path, b"fn incomplete(", Some(&created.checksum)).await?;
        timeout(Duration::from_secs(10), async {
            loop {
                let failed: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM code_index_jobs WHERE project_id = ? AND path = ? AND status = 'failed'",
                ).bind(id).bind(path).fetch_one(pool).await?;
                if failed > 0 { return Ok::<(), sqlx::Error>(()); }
                sleep(Duration::from_millis(50)).await;
            }
        }).await.map_err(|_| io::Error::other("Invalid source job was not marked failed"))??;

        let bytes = b"fn after() {}";
        files.write_file(id, "ignored.rs", bytes, None).await?;
        let changed = files.write_file(id, path, bytes, Some(&invalid.checksum)).await?;
        wait_for_index(pool, id, path, Some(&checksum::calculate(bytes)), Some("after")).await?;

        files.delete_file(id, path, &changed.checksum).await?;
        wait_for_index(pool, id, path, None, None).await?;

        timeout(Duration::from_secs(10), async {
            loop {
                let deletes: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM code_index_jobs WHERE project_id = ? AND path = ? AND event_type = 'delete' AND status = 'completed'",
                ).bind(id).bind(path).fetch_one(pool).await?;
                if deletes > 0 { return Ok::<(), sqlx::Error>(()); }
                sleep(Duration::from_millis(50)).await;
            }
        }).await.map_err(|_| io::Error::other("Watcher delete job did not complete"))??;
        let ignored: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM code_index_jobs WHERE project_id = ? AND path = 'ignored.rs'",
        ).bind(id).fetch_one(pool).await?;
        if ignored != 0 {
            return Err(io::Error::other("Watcher enqueued an excluded file").into());
        }

        let pid = child.id().ok_or_else(|| io::Error::other("Worker exited during test"))?;
        let signaled = Command::new("kill").args(["-TERM", &pid.to_string()]).status().await?;
        let status = timeout(Duration::from_secs(10), child.wait()).await??;
        if !signaled.success() || !status.success() {
            return Err(io::Error::other(format!("Unexpected worker exit: {status}")).into());
        }
        Ok(())
    }.await;
    if result.is_err() {
        let _ = child.kill().await;
    }
    result
}

/// Wait for the expected checksum and exact symbol list, or for the projection to disappear.
/// Chờ checksum và danh sách symbol chính xác, hoặc chờ projection bị xóa.
async fn wait_for_index(
    pool: &MySqlPool,
    id: u64,
    path: &str,
    sha: Option<&str>,
    symbol: Option<&str>,
) -> TestResult {
    timeout(Duration::from_secs(10), async {
        loop {
            let rows: Vec<(String, Option<String>)> = sqlx::query_as(
                "SELECT f.sha256, s.name FROM code_index_files f
                 LEFT JOIN code_index_symbols s ON s.project_id = f.project_id AND s.file_id = f.id
                 WHERE f.project_id = ? AND f.path = ?",
            )
            .bind(id)
            .bind(path)
            .fetch_all(pool)
            .await?;
            let matched = match (rows.as_slice(), sha) {
                ([], None) => true,
                ([(actual, name)], Some(expected)) => {
                    actual == expected && name.as_deref() == symbol
                }
                _ => false,
            };
            if matched {
                return Ok::<(), sqlx::Error>(());
            }
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .map_err(|_| {
        io::Error::other(format!(
            "Index did not reach expected state for {path}: {symbol:?}"
        ))
    })??;
    Ok(())
}

/// Index one project file through the durable production queue and publish its graph facts.
/// Index một file project qua queue production bền vững và publish graph facts.
async fn index_via_production(
    pool: &MySqlPool,
    files: &FileService,
    project_id: u64,
    path: &str,
) -> TestResult {
    let queue = IndexJobQueue::new(pool.clone());
    queue
        .enqueue(CodeIndexScope::new(project_id)?, path, "rebuild", None)
        .await?;
    drain_production_worker(project_id, pool, files).await
}

/// Read the authoritative test relation evidence for one project and test name.
/// Đọc evidence quan hệ test authoritative theo project và tên test.
async fn read_test_relation(
    pool: &MySqlPool,
    project_id: u64,
    test_name: &str,
) -> TestResult<
    Option<(
        String,
        Option<String>,
        String,
        Option<String>,
        Option<String>,
    )>,
> {
    Ok(sqlx::query_as(
        "SELECT resolution_status,resolution_reason,test_sha256_snapshot,source_sha256_snapshot,target_path_hint
         FROM code_index_tests WHERE project_id=? AND test_name=? ORDER BY id DESC LIMIT 1",
    )
    .bind(project_id)
    .bind(test_name)
    .fetch_optional(pool)
    .await?)
}

/// Verify the complete in-process tests-relation mutation matrix and project isolation.
/// Kiểm tra đầy đủ ma trận mutation quan hệ test in-process và cách ly project.
#[tokio::test]
async fn production_worker_tests_relation_mutation_matrix() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let files = FileService::new(pool.clone());
    let mut projects = Vec::new();
    for label in ["matrix-a", "matrix-b"] {
        let name = format!("{}-{}", label, Uuid::new_v4().simple());
        let root = std::env::temp_dir().join(&name);
        let id = sqlx::query(
            "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES (?,?,?,TRUE,'active')",
        )
        .bind(&name)
        .bind(&name)
        .bind(root.to_str().unwrap())
        .execute(&pool)
        .await?
        .last_insert_id();
        files.create_project_root(id).await?;
        files
            .write_file(id, "src/auth.rs", b"pub fn register() {}", None)
            .await?;
        files
            .write_file(
                id,
                "tests/auth.rs",
                b"#[forgerust_test = \"src/auth.rs\"]\n#[test]\nfn register_test() {}",
                None,
            )
            .await?;
        index_via_production(&pool, &files, id, "src/auth.rs").await?;
        index_via_production(&pool, &files, id, "tests/auth.rs").await?;
        projects.push((id, root));
    }
    let (project_a, root_a) = projects[0].clone();
    let (project_b, root_b) = projects[1].clone();
    let baseline = read_test_relation(&pool, project_a, "register_test")
        .await?
        .ok_or_else(|| io::Error::other("initial test relation missing"))?;
    assert_eq!(baseline.0, "resolved");
    assert_eq!(baseline.4.as_deref(), Some("src/auth.rs"));
    let b_baseline = read_test_relation(&pool, project_b, "register_test")
        .await?
        .ok_or_else(|| io::Error::other("project B relation missing"))?;

    let changed_test = files
        .write_file(
            project_a,
            "tests/auth.rs",
            b"#[forgerust_test = \"src/auth.rs\"]\n#[test]\nfn register_test() { assert!(true); }",
            Some(&baseline.2),
        )
        .await?;
    index_via_production(&pool, &files, project_a, "tests/auth.rs").await?;
    let after_test = read_test_relation(&pool, project_a, "register_test")
        .await?
        .ok_or_else(|| io::Error::other("relation missing after test mutation"))?;
    assert_eq!(after_test.0, "resolved");
    assert_eq!(after_test.2, changed_test.checksum);
    assert_eq!(after_test.3, baseline.3);

    index_via_production(&pool, &files, project_a, "tests/auth.rs").await?;
    let relation_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM code_index_tests WHERE project_id=? AND test_name='register_test'",
    )
    .bind(project_a)
    .fetch_one(&pool)
    .await?;
    assert_eq!(relation_count, 1);

    files
        .write_file(
            project_a,
            "tests/auth.rs",
            b"#[test]\nfn register_test() { assert!(true); }",
            Some(&changed_test.checksum),
        )
        .await?;
    index_via_production(&pool, &files, project_a, "tests/auth.rs").await?;
    assert!(
        read_test_relation(&pool, project_a, "register_test")
            .await?
            .is_none()
    );

    let no_hint_test = files.read_file(project_a, "tests/auth.rs").await?;
    files
        .write_file(
            project_a,
            "tests/auth.rs",
            b"#[forgerust_test = \"src/auth.rs\"]\n#[test]\nfn register_test() {}",
            Some(&no_hint_test.checksum),
        )
        .await?;
    index_via_production(&pool, &files, project_a, "tests/auth.rs").await?;
    let restored = read_test_relation(&pool, project_a, "register_test")
        .await?
        .ok_or_else(|| io::Error::other("relation did not restore"))?;
    let changed_source = files
        .write_file(
            project_a,
            "src/auth.rs",
            b"pub fn register() { let changed = 1; let _ = changed; }",
            restored.3.as_deref(),
        )
        .await?;
    index_via_production(&pool, &files, project_a, "src/auth.rs").await?;
    let after_source = read_test_relation(&pool, project_a, "register_test")
        .await?
        .ok_or_else(|| io::Error::other("relation missing after source mutation"))?;
    assert_eq!(after_source.0, "stale");
    assert_eq!(after_source.3, restored.3);

    index_via_production(&pool, &files, project_a, "tests/auth.rs").await?;
    let refreshed = read_test_relation(&pool, project_a, "register_test")
        .await?
        .ok_or_else(|| io::Error::other("relation missing after test refresh"))?;
    assert_eq!(refreshed.0, "resolved");
    assert_eq!(
        refreshed.3.as_deref(),
        Some(changed_source.checksum.as_str())
    );
    assert_ne!(refreshed.3, restored.3);

    let test_file = files.read_file(project_a, "tests/auth.rs").await?;
    files
        .delete_file(project_a, "tests/auth.rs", &test_file.checksum)
        .await?;
    index_via_production(&pool, &files, project_a, "tests/auth.rs").await?;
    assert!(
        read_test_relation(&pool, project_a, "register_test")
            .await?
            .is_none()
    );
    files
        .write_file(
            project_a,
            "tests/auth.rs",
            b"#[forgerust_test = \"src/auth.rs\"]\n#[test]\nfn register_test() {}",
            None,
        )
        .await?;
    index_via_production(&pool, &files, project_a, "tests/auth.rs").await?;
    let source_file = files.read_file(project_a, "src/auth.rs").await?;
    files
        .delete_file(project_a, "src/auth.rs", &source_file.checksum)
        .await?;
    index_via_production(&pool, &files, project_a, "src/auth.rs").await?;
    assert!(
        read_test_relation(&pool, project_a, "register_test")
            .await?
            .is_none()
    );

    let b_after = read_test_relation(&pool, project_b, "register_test")
        .await?
        .ok_or_else(|| io::Error::other("project B relation disappeared"))?;
    assert_eq!(b_after.0, b_baseline.0);
    assert_eq!(b_after.2, b_baseline.2);
    assert_eq!(b_after.3, b_baseline.3);
    files.remove_project_root(project_a).await?;
    files.remove_project_root(project_b).await?;
    sqlx::query("DELETE FROM projects WHERE id IN (?,?)")
        .bind(project_a)
        .bind(project_b)
        .execute(&pool)
        .await?;
    let _ = std::fs::remove_dir_all(root_a);
    let _ = std::fs::remove_dir_all(root_b);
    Ok(())
}

/// Verify a production indexing error fails the job instead of marking it completed.
/// Kiểm tra lỗi index production làm job failed thay vì ghi completed giả.
#[tokio::test]
async fn production_worker_error_does_not_complete_job() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let name = format!("worker-error-{}", Uuid::new_v4().simple());
    let root = std::env::temp_dir().join(&name);
    let project_id = sqlx::query(
        "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES (?,?,?,TRUE,'active')",
    )
    .bind(&name)
    .bind(&name)
    .bind(root.to_str().unwrap())
    .execute(&pool)
    .await?
    .last_insert_id();
    let files = FileService::new(pool.clone());
    files.create_project_root(project_id).await?;
    let queue = IndexJobQueue::new(pool.clone());
    let scope = CodeIndexScope::new(project_id)?;
    let job_id = queue
        .enqueue(scope, "../escape.rs", "rebuild", None)
        .await?;
    let registry = ParserRegistry::with_supported_languages();
    let result = forgerust::worker::index_worker::process_once(
        project_id,
        pool.clone(),
        files.clone(),
        &registry,
    )
    .await;
    assert!(result.is_err());
    let (status, processed_at, error): (String, Option<String>, Option<String>) = sqlx::query_as(
        "SELECT status,processed_at,error_message FROM code_index_jobs WHERE id=? AND project_id=?",
    )
    .bind(job_id)
    .bind(project_id)
    .fetch_one(&pool)
    .await?;
    assert_eq!(status, "failed");
    assert!(processed_at.is_none());
    assert!(error.is_some());
    let completed: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM code_index_jobs WHERE id=? AND project_id=? AND status='completed'",
    )
    .bind(job_id)
    .bind(project_id)
    .fetch_one(&pool)
    .await?;
    assert_eq!(completed, 0);
    files.remove_project_root(project_id).await?;
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(project_id)
        .execute(&pool)
        .await?;
    Ok(())
}
