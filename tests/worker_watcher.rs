//! Exercises filesystem events and MariaDB indexing through a real worker subprocess.
//! Kiểm tra sự kiện filesystem và việc index MariaDB qua subprocess worker thật.

#![cfg(unix)]

use std::{error::Error, io, path::Path, time::Duration};

use forgerust::{
    config::Settings,
    infrastructure::database::{migration::run_migrations, pool::create_pool},
    modules::files::{checksum, service::FileService},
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
        sqlx::query("DELETE FROM projects WHERE id=?").bind(id).execute(&pool).await?;
        result
    }.await;
    std::fs::remove_dir_all(root)?;
    result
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
