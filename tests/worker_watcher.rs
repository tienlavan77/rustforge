//! Exercises filesystem events and MariaDB indexing through a real worker subprocess.
//! Kiểm tra sự kiện filesystem và việc index MariaDB qua subprocess worker thật.

#![cfg(unix)]

use std::{error::Error, io, path::Path, time::Duration};

use forgerust::{
    config::Settings,
    infrastructure::database::{migration::run_migrations, pool::create_pool},
    modules::{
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
            .current_dir(&root).kill_on_drop(true).spawn()?;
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
