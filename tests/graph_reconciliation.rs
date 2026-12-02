//! MariaDB acceptance tests for graph publication, lease recovery, and semantic evidence.
//! Test nghiệm thu MariaDB cho publish graph, phục hồi lease và bằng chứng semantic.

use forgerust::{
    config::Settings,
    infrastructure::database::{migration::run_migrations, pool::create_pool},
    modules::{
        code_index::{
            error::CodeIndexError,
            file_scanner::parse_scanned_file,
            graph_reconciliation::{
                claim_job, process_reconciliation_once, publish_claim, reconcile_project,
            },
            index_repository::{remove_file, replace_file},
            parser_registry::ParserRegistry,
            scope::CodeIndexScope,
        },
        files::checksum,
    },
};
use sqlx::MySqlPool;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Seed an isolated project identifier in the test database.
/// Tạo project fixture độc lập trên database test.
async fn fixture(pool: &MySqlPool) -> Result<CodeIndexScope> {
    let name = format!("r6-{}", uuid::Uuid::new_v4());
    let row = sqlx::query("INSERT INTO projects(name,slug,root_path) VALUES (?,?,?)")
        .bind(&name)
        .bind(&name)
        .bind(format!("/tmp/{name}"))
        .execute(pool)
        .await?;
    Ok(CodeIndexScope::new(row.last_insert_id())?)
}

/// Persist a checksum-backed projection using the production parser and repository.
/// Ghi projection có checksum qua parser và repository production.
async fn index(pool: &MySqlPool, scope: CodeIndexScope, path: &str, bytes: &[u8]) -> Result {
    let scanned = parse_scanned_file(
        &ParserRegistry::with_supported_languages(),
        path,
        checksum::calculate(bytes),
        bytes,
    )?;
    let mut last = None;
    for delay in [0, 50, 120, 250, 500] {
        if delay > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
        }
        match replace_file(scope, pool, &scanned).await {
            Ok(()) => return Ok(()),
            Err(error @ CodeIndexError::LockContention(_, _)) => last = Some(error),
            Err(error) => return Err(error.into()),
        }
    }
    Err(last.expect("retry loop must retain lock error").into())
}

/// Verify out-of-order publish, stale evidence, candidate lifecycle, and project isolation.
/// Kiểm tra publish lệch thứ tự, evidence stale, vòng đời candidate và cách ly project.
#[tokio::test]
async fn compare_and_publish_old_batch_rejected() -> Result {
    let pool = create_pool(&Settings::from_env()?.database).await?;
    run_migrations(&pool).await?;
    let a = fixture(&pool).await?;
    let other = fixture(&pool).await?;
    let result = exercise_publication(&pool, a, other).await;
    sqlx::query("DELETE FROM projects WHERE id IN (?,?)")
        .bind(a.project_id())
        .bind(other.project_id())
        .execute(&pool)
        .await?;
    result
}

/// Exercise reconciliation against parsed Rust projections and observe the persisted contracts.
/// Chạy reconciliation trên projection Rust và kiểm tra hợp đồng được lưu.
async fn exercise_publication(
    pool: &MySqlPool,
    a: CodeIndexScope,
    other: CodeIndexScope,
) -> Result {
    index(
        pool,
        a,
        "src/lib.rs",
        b"mod foo;\nfn run() { crate::foo::find(); }",
    )
    .await?;
    index(pool, a, "src/foo.rs", b"pub fn find() {}").await?;
    index(pool, other, "src/lib.rs", b"pub fn find() {}").await?;
    let stale = claim_job(pool, a).await?.ok_or("missing batch A")?;
    index(pool, a, "src/foo.rs", b"pub fn find() { let _ = 1; }").await?;
    let latest = claim_job(pool, a).await?.ok_or("missing batch B")?;
    assert!(latest.base_index_version > stale.base_index_version);
    assert!(matches!(
        publish_claim(pool, other, latest).await,
        Err(CodeIndexError::ScopeViolation)
    ));
    let published = publish_claim(pool, a, latest).await?;
    assert!(published.graph_version > stale.base_graph_version);
    assert_eq!(published.resolved, 2);
    assert!(matches!(
        publish_claim(pool, a, stale).await,
        Err(CodeIndexError::StaleSnapshot)
    ));
    assert_eq!(reconcile_project(pool, a).await?, published);
    let other_pending: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM code_graph_reconciliation_jobs WHERE project_id=? AND status='pending'")
        .bind(other.project_id()).fetch_one(pool).await?;
    assert_eq!(other_pending, 1);

    let before = call_target(pool, a).await?;
    assert_eq!(before.0, "resolved");
    assert_eq!(before.1.as_deref(), Some("src/foo.rs"));
    index(pool, a, "src/foo/mod.rs", b"pub fn find() {}").await?;
    assert!(process_reconciliation_once(pool, a).await?);
    assert_eq!(call_target(pool, a).await?.0, "ambiguous");
    let candidates: Vec<String> = sqlx::query_scalar("SELECT target_path_snapshot FROM code_index_edge_candidates WHERE project_id=? AND edge_type='call' ORDER BY candidate_rank")
        .bind(a.project_id()).fetch_all(pool).await?;
    assert_eq!(candidates, ["src/foo.rs", "src/foo/mod.rs"]);
    remove_file(a, pool, "src/foo/mod.rs").await?;
    assert!(process_reconciliation_once(pool, a).await?);
    assert_eq!(call_target(pool, a).await?, before);
    remove_file(a, pool, "src/foo.rs").await?;
    assert_eq!(
        call_target(pool, a).await?,
        ("stale".into(), before.1.clone(), before.2.clone())
    );
    assert!(process_reconciliation_once(pool, a).await?);
    assert_eq!(call_target(pool, a).await?.0, "stale");
    index(pool, a, "src/foo.rs", b"pub fn find() { let _ = 2; }").await?;
    assert!(process_reconciliation_once(pool, a).await?);
    let renewed = call_target(pool, a).await?;
    assert_eq!(renewed.0, "resolved");
    assert_ne!(renewed.2, before.2);
    Ok(())
}

/// Read one call's status and durable evidence snapshot.
/// Đọc trạng thái và snapshot evidence bền vững của call.
async fn call_target(
    pool: &MySqlPool,
    scope: CodeIndexScope,
) -> Result<(String, Option<String>, Option<String>)> {
    Ok(sqlx::query_as("SELECT resolution_status,target_path_snapshot,target_sha256 FROM code_index_calls WHERE project_id=?")
        .bind(scope.project_id()).fetch_one(pool).await?)
}

/// Verify claim exclusion, expired lease fencing, and final failure after exhaustion.
/// Kiểm tra loại trừ claim trùng, chặn token lease cũ và failed khi hết lượt.
#[tokio::test]
async fn reconciliation_crash_recovery() -> Result {
    let pool = create_pool(&Settings::from_env()?.database).await?;
    run_migrations(&pool).await?;
    let scope = fixture(&pool).await?;
    let result = exercise_recovery(&pool, scope).await;
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(scope.project_id())
        .execute(&pool)
        .await?;
    result
}

/// Force a deterministic lease expiry without waiting for a real process timeout.
/// Làm lease hết hạn xác định mà không phải đợi timeout thật.
async fn expire(pool: &MySqlPool, id: u64) -> Result {
    sqlx::query("UPDATE code_graph_reconciliation_jobs SET locked_at=CURRENT_TIMESTAMP(6)-INTERVAL 61 SECOND WHERE id=?")
        .bind(id).execute(pool).await?;
    Ok(())
}

/// Race two real connections and recover the winner's abandoned job.
/// Cho hai kết nối thật tranh claim và phục hồi job mà kết nối thắng bỏ lại.
async fn exercise_recovery(pool: &MySqlPool, scope: CodeIndexScope) -> Result {
    index(pool, scope, "src/lib.rs", b"fn a() {}").await?;
    let (first, second) = tokio::join!(claim_job(pool, scope), claim_job(pool, scope));
    let job = match (first?, second?) {
        (Some(job), None) | (None, Some(job)) => job,
        other => return Err(format!("expected a single winner: {other:?}").into()),
    };
    expire(pool, job.id).await?;
    let retry = claim_job(pool, scope).await?.ok_or("expired job lost")?;
    assert_eq!(retry.id, job.id);
    assert_eq!(retry.attempts, job.attempts + 1);
    assert!(matches!(
        publish_claim(pool, scope, job).await,
        Err(CodeIndexError::StaleSnapshot)
    ));
    publish_claim(pool, scope, retry).await?;
    let status: String = sqlx::query_scalar("SELECT status FROM code_graph_reconciliation_jobs WHERE id=? AND published_graph_version IS NOT NULL AND resolution_counts IS NOT NULL")
        .bind(job.id).fetch_one(pool).await?;
    assert_eq!(status, "completed");
    index(pool, scope, "src/lib.rs", b"fn b() {}").await?;
    let next = claim_job(pool, scope).await?.ok_or("missing next job")?;
    sqlx::query("UPDATE code_graph_reconciliation_jobs SET max_attempts=attempts WHERE id=?")
        .bind(next.id)
        .execute(pool)
        .await?;
    expire(pool, next.id).await?;
    assert!(claim_job(pool, scope).await?.is_none());
    let status: String = sqlx::query_scalar("SELECT status FROM code_graph_reconciliation_jobs WHERE id=? AND error_message IS NOT NULL AND completed_at IS NOT NULL")
        .bind(next.id).fetch_one(pool).await?;
    assert_eq!(status, "failed");
    Ok(())
}

/// Apply and undo only R6 migrations in a disposable database, preserving legacy rows.
/// Áp dụng và hoàn tác riêng migration R6 trên database dùng một lần, giữ dữ liệu cũ.
#[tokio::test]
#[ignore = "requires R6_ISOLATED_DATABASE_URL pointing to a fresh disposable database"]
async fn migration_up_down_and_atomic_retry() -> Result {
    let url = std::env::var("R6_ISOLATED_DATABASE_URL")?;
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await?;
    let occupied: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM information_schema.TABLES WHERE TABLE_SCHEMA=DATABASE()",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        occupied, 0,
        "R6 migration acceptance requires an empty database"
    );
    let migrator = sqlx::migrate!("./migrations");
    migrator.run(&pool).await?;
    migrator.undo(&pool, 20261201001100).await?;
    let scope = fixture(&pool).await?;
    sqlx::query("INSERT INTO code_index_files (project_id,path,sha256,size_bytes,indexed_at,index_version) VALUES (?,'legacy.rs',?,1,CURRENT_TIMESTAMP(6),1)")
        .bind(scope.project_id()).bind(checksum::calculate(b"legacy")).execute(&pool).await?;
    let file_id: u64 = sqlx::query_scalar(
        "SELECT id FROM code_index_files WHERE project_id=? AND path='legacy.rs'",
    )
    .bind(scope.project_id())
    .fetch_one(&pool)
    .await?;
    let target = sqlx::query("INSERT INTO code_index_symbols(project_id,file_id,symbol_key,name,kind) VALUES (?,?,'legacy.rs::old','old','function')")
        .bind(scope.project_id()).bind(file_id).execute(&pool).await?.last_insert_id();
    sqlx::query("INSERT INTO code_index_calls(project_id,source_file_id,target_symbol_id,resolution_status) VALUES (?,?,?,'resolved')")
        .bind(scope.project_id()).bind(file_id).bind(target).execute(&pool).await?;
    migrator.run(&pool).await?;
    let foreign_keys: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.REFERENTIAL_CONSTRAINTS WHERE CONSTRAINT_SCHEMA=DATABASE() AND TABLE_NAME='code_index_edge_candidates'")
        .fetch_one(&pool).await?;
    assert_eq!(foreign_keys, 4);
    assert_eq!(call_target(&pool, scope).await?.0, "resolved");
    reconcile_project(&pool, scope).await?;
    assert_eq!(call_target(&pool, scope).await?.0, "unresolved");
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(scope.project_id())
        .execute(&pool)
        .await?;
    let fault_scope = fixture(&pool).await?;
    bounded_deadlock_retry(&pool, fault_scope).await?;
    migrator.undo(&pool, 20261201001100).await?;
    let candidates_exist: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.TABLES WHERE TABLE_SCHEMA=DATABASE() AND TABLE_NAME='code_index_edge_candidates'")
        .fetch_one(&pool).await?;
    assert_eq!(candidates_exist, 0);
    let facts: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM code_index_files WHERE project_id=?")
        .bind(fault_scope.project_id())
        .fetch_one(&pool)
        .await?;
    assert_eq!(facts, 2);
    migrator.run(&pool).await?;
    Ok(())
}

/// Inject server errors after edge writes and metadata update, immediately before receipt/commit.
/// Chèn lỗi MariaDB sau khi ghi edge và metadata, ngay trước khi ghi receipt/commit.
async fn bounded_deadlock_retry(pool: &MySqlPool, scope: CodeIndexScope) -> Result {
    index(
        pool,
        scope,
        "src/lib.rs",
        b"mod foo;\nfn run() { crate::foo::find(); }",
    )
    .await?;
    index(pool, scope, "src/foo.rs", b"pub fn find() {}").await?;
    sqlx::query(
        "CREATE TABLE r6_fault (attempts INT NOT NULL, permanent BOOLEAN NOT NULL) ENGINE=MyISAM",
    )
    .execute(pool)
    .await?;
    sqlx::query("INSERT INTO r6_fault VALUES(0,FALSE)")
        .execute(pool)
        .await?;
    sqlx::raw_sql("CREATE TRIGGER r6_fail_receipt BEFORE UPDATE ON code_graph_reconciliation_jobs FOR EACH ROW
        BEGIN
          DECLARE n INT;
          DECLARE permanent_error BOOLEAN;
          IF NEW.status='completed' THEN
            UPDATE r6_fault SET attempts=attempts+1;
            SELECT attempts, permanent INTO n, permanent_error FROM r6_fault;
            IF permanent_error THEN SIGNAL SQLSTATE '23000' SET MYSQL_ERRNO=1452,MESSAGE_TEXT='r6 permanent';
            ELSEIF MOD(n,2)=1 THEN SIGNAL SQLSTATE '40001' SET MYSQL_ERRNO=1213,MESSAGE_TEXT='r6 lock deadlock';
            ELSE SIGNAL SQLSTATE 'HY000' SET MYSQL_ERRNO=1205,MESSAGE_TEXT='r6 lock timeout';
            END IF;
          END IF;
        END").execute(pool).await?;
    let start = tokio::time::Instant::now();
    let (outcome, available) = tokio::join!(process_reconciliation_once(pool, scope), async {
        // With a pool of one, obtaining a connection before retry returns proves backoff releases it.
        tokio::time::sleep(std::time::Duration::from_millis(60)).await;
        tokio::time::timeout(std::time::Duration::from_millis(250), pool.acquire())
            .await
            .is_ok_and(|res| res.is_ok())
    });
    assert!(available, "publish backoff kept the only connection");
    assert!(matches!(
        outcome,
        Err(CodeIndexError::LockContention(1205, _))
    ));
    assert!(start.elapsed().as_millis() >= 850);
    let attempts: i32 = sqlx::query_scalar("SELECT attempts FROM r6_fault")
        .fetch_one(pool)
        .await?;
    assert_eq!(attempts, 4);
    let version: u64 =
        sqlx::query_scalar("SELECT graph_version FROM code_index_metadata WHERE project_id=?")
            .bind(scope.project_id())
            .fetch_one(pool)
            .await?;
    assert_eq!(version, 0, "metadata update must roll back");
    assert_eq!(
        call_target(pool, scope).await?.0,
        "unresolved",
        "edge update must roll back"
    );
    let receipt: String = sqlx::query_scalar("SELECT error_message FROM code_graph_reconciliation_jobs WHERE project_id=? AND status='failed' AND locked_at IS NULL AND completed_at IS NOT NULL AND published_graph_version IS NULL")
        .bind(scope.project_id()).fetch_one(pool).await?;
    assert!(receipt.contains("r6 lock timeout"));
    sqlx::query("UPDATE r6_fault SET attempts=0,permanent=TRUE")
        .execute(pool)
        .await?;
    index(pool, scope, "src/foo.rs", b"pub fn find() { let _ = 1; }").await?;
    assert!(matches!(
        process_reconciliation_once(pool, scope).await,
        Err(CodeIndexError::Database(_))
    ));
    let attempts: i32 = sqlx::query_scalar("SELECT attempts FROM r6_fault")
        .fetch_one(pool)
        .await?;
    assert_eq!(attempts, 1, "permanent errors must not retry");
    sqlx::query("DROP TRIGGER r6_fail_receipt")
        .execute(pool)
        .await?;
    sqlx::query("DROP TABLE r6_fault").execute(pool).await?;
    assert_eq!(reconcile_project(pool, scope).await?.graph_version, 1);
    assert_eq!(call_target(pool, scope).await?.0, "resolved");
    Ok(())
}
