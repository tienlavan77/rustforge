//! Disposable-schema acceptance for edit generations, durable jobs and MCP subprocess staging.
//! Nghiệm thu schema disposable cho generation edit, job bền vững và staging subprocess MCP.

#[path = "support/mcp_http.rs"]
mod support;
use forgerust::{
    modules::{
        code_index::{job_queue::IndexJobQueue, scope::CodeIndexScope},
        files::{
            error::FileServiceError, service::FileService, workspace_transaction::TransactionState,
        },
        tools::{
            code_read::{self, CodeCache, CodeCacheKey},
            code_search::{self, SearchRequest},
            edit_commit,
            edit_overlay::{EditWorkspace, StagedEntry},
        },
    },
    worker::index_worker,
};
use serde_json::{Value, json};
use std::{process::Stdio, time::Duration};
use support::{Fixture, test_tmp_root};
use tokio::{io::AsyncWriteExt, process::Command};

/// Drain production parser/index/reconciliation, without seeding current facts or relations with SQL.
/// Drain parser/index/reconciliation production, không seed fact hoặc relation current bằng SQL.
async fn drain(pool: &sqlx::MySqlPool, files: &FileService, id: u64) {
    let (_sender, mut shutdown) = tokio::sync::watch::channel(false);
    index_worker::run_until_idle(id, pool.clone(), files.clone(), &mut shutdown)
        .await
        .unwrap();
}

/// Query current production search after the worker publication boundary.
/// Query search production current sau boundary worker publication.
async fn search(pool: &sqlx::MySqlPool, id: u64, query: &str) -> code_search::SearchResponse {
    code_search::search(
        pool,
        SearchRequest {
            project_id: id,
            query: query.into(),
            language: None,
            path_prefix: None,
            kind: None,
            limit: 10,
            include_related: false,
            relation: None,
            related_limit: 5,
            include_non_resolved: false,
        },
    )
    .await
    .unwrap()
}

/// Prove a late patch error leaves the exact original generation, bytes and staged map unchanged.
/// Chứng minh patch lỗi cuối giữ nguyên generation, bytes và map staged ban đầu.
#[tokio::test]
async fn candidate_patch_is_atomic_and_base_survives_delete_recreate() {
    let mut f = Fixture::isolated().await;
    let root = test_tmp_root("edit-r8-patch");
    let id = f.project(&root).await;
    let files = &f.state.files;
    let w = EditWorkspace::new();
    let workspace = w.begin(id);
    files.write_file(id, "a.rs", b"old\n", None).await.unwrap();
    let before = w
        .write_file(files, id, &workspace, "a.rs", b"staged\n".to_vec(), None)
        .await
        .unwrap();
    let invalid = "--- a/a.rs\n+++ b/a.rs\n@@ -1 +1 @@\n-staged\n+next\n--- a/missing.rs\n+++ b/missing.rs\n@@ -1 +1 @@\n-wrong\n+bad\n";
    assert!(w.apply_patch(files, id, &workspace, invalid).await.is_err());
    assert_eq!(w.status(id, &workspace).unwrap(), before);
    let valid = "--- a/a.rs\n+++ b/a.rs\n@@ -1 +1 @@\n-staged\n+next\n--- /dev/null\n+++ b/b.rs\n@@ -0,0 +1 @@\n+created\n";
    let after = w.apply_patch(files, id, &workspace, valid).await.unwrap();
    assert_eq!(after.version, before.version + 1);
    let diff = w.diff(files, id, &workspace, Some("./a.rs")).await.unwrap();
    assert!(diff["diff"].as_str().unwrap().contains("-old\n+next\n"));
    assert_eq!(diff["paths"], json!(["a.rs"]));
    w.delete_file(files, id, &workspace, "a.rs").await.unwrap();
    w.write_file(files, id, &workspace, "a.rs", b"recreated\n".to_vec(), None)
        .await
        .unwrap();
    match &w.checked_snapshot(id, Some(&workspace)).unwrap().entries["a.rs"] {
        StagedEntry::Modified { base_sha256, .. } => assert_eq!(
            *base_sha256,
            forgerust::modules::files::checksum::calculate(b"old\n")
        ),
        _ => panic!("original base was lost"),
    }
    w.delete_file(files, id, &workspace, "b.rs").await.unwrap();
    assert!(
        !w.checked_snapshot(id, Some(&workspace))
            .unwrap()
            .entries
            .contains_key("b.rs")
    );
    let old = files.read_file(id, "a.rs").await.unwrap();
    files
        .write_file(id, "a.rs", b"external\n", Some(&old.checksum))
        .await
        .unwrap();
    assert!(w.diff(files, id, &workspace, None).await.is_err());
    assert!(w.commit(files, id, &workspace).await.is_err());
    assert_eq!(
        files.read_file(id, "a.rs").await.unwrap().content,
        b"external\n"
    );
    files.remove_project_root(id).await.unwrap();
    f.cleanup().await;
}

/// Force DB failure after disk commit, resume from a fresh store and prove idempotency without replay.
/// Ép lỗi DB sau disk commit, resume từ store mới và chứng minh idempotency không ghi lại disk.
#[tokio::test]
async fn committed_receipt_resumes_jobs_without_replaying_disk() {
    let mut f = Fixture::isolated().await;
    let root = test_tmp_root("edit-r8-retry");
    let id = f.project(&root).await;
    let files = &f.state.files;
    let w = EditWorkspace::new();
    let workspace = w.begin(id);
    w.write_file(
        files,
        id,
        &workspace,
        "a.rs",
        b"pub fn durable_new() {}\n".to_vec(),
        None,
    )
    .await
    .unwrap();
    let cache = CodeCache::new();
    let key = CodeCacheKey {
        project_id: id,
        normalized_relative_path: "a.rs".into(),
    };
    cache
        .insert(key.clone(), b"old cached bytes".to_vec())
        .unwrap();
    let result = w.commit(files, id, &workspace).await.unwrap();
    let receipt = result.receipt.unwrap();
    assert_eq!(receipt.state, TransactionState::Committed);
    assert!(w.status(id, &workspace).is_err());
    sqlx::query("CREATE TRIGGER fail_edit_queue BEFORE INSERT ON code_index_jobs FOR EACH ROW SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT='injected queue failure'").execute(&f.state.db).await.unwrap();
    assert!(
        edit_commit::dispatch(&f.state.db, files, Some(&cache), &receipt)
            .await
            .is_err()
    );
    assert!(cache.get(&key).is_none());
    let fingerprint = files.file_fingerprint(id, "a.rs").await.unwrap();
    sqlx::query("DROP TRIGGER fail_edit_queue")
        .execute(&f.state.db)
        .await
        .unwrap();
    let fresh_files = FileService::new(f.state.db.clone());
    assert_eq!(
        edit_commit::resume(&f.state.db, &fresh_files, Some(&cache), id)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        edit_commit::resume(&f.state.db, &fresh_files, Some(&cache), id)
            .await
            .unwrap(),
        1
    );
    // Replay the old unacknowledged copy, modelling crash after DB insert but before marker fsync.
    // Replay bản chưa ack cũ, mô phỏng crash sau DB insert nhưng trước fsync marker.
    edit_commit::dispatch(&f.state.db, &fresh_files, Some(&cache), &receipt)
        .await
        .unwrap();
    let rows: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT path,event_type,source_checksum FROM code_index_jobs WHERE project_id=?",
    )
    .bind(id)
    .fetch_all(&f.state.db)
    .await
    .unwrap();
    assert_eq!(
        rows,
        vec![(
            "a.rs".into(),
            "create".into(),
            receipt.paths[0].new_sha256.clone()
        )]
    );
    assert_eq!(
        files.file_fingerprint(id, "a.rs").await.unwrap(),
        fingerprint
    );
    drain(&f.state.db, files, id).await;
    assert!(
        search(&f.state.db, id, "durable_new")
            .await
            .results
            .iter()
            .any(|r| r.name.as_deref() == Some("durable_new"))
    );
    files.remove_project_root(id).await.unwrap();
    f.cleanup().await;
}

/// A middle-path queue failure preserves per-path delivery and never acknowledges unpublished work.
/// Lỗi queue ở path giữa giữ delivery từng path và không xác nhận work chưa publication.
#[tokio::test]
async fn partial_batch_queue_delivery_retains_unpublished_receipt() {
    let mut f = Fixture::isolated().await;
    let root = test_tmp_root("edit-r9-partial");
    let id = f.project(&root).await;
    let files = &f.state.files;
    files
        .write_file(id, "a.rs", b"pub fn before_a() {}\n", None)
        .await
        .unwrap();
    files
        .write_file(id, "c.rs", b"pub fn removed_c() {}\n", None)
        .await
        .unwrap();
    let w = EditWorkspace::new();
    let workspace = w.begin(id);
    w.write_file(
        files,
        id,
        &workspace,
        "a.rs",
        b"pub fn after_a() {}\n".to_vec(),
        None,
    )
    .await
    .unwrap();
    w.write_file(
        files,
        id,
        &workspace,
        "b.rs",
        b"pub fn added_b() {}\n".to_vec(),
        None,
    )
    .await
    .unwrap();
    w.delete_file(files, id, &workspace, "c.rs").await.unwrap();
    let receipt = w
        .commit(files, id, &workspace)
        .await
        .unwrap()
        .receipt
        .unwrap();
    let before = files.file_fingerprint(id, "a.rs").await.unwrap();
    sqlx::query("CREATE TRIGGER fail_middle_path BEFORE INSERT ON code_index_jobs FOR EACH ROW BEGIN IF NEW.path='b.rs' THEN SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT='middle path fault'; END IF; END").execute(&f.state.db).await.unwrap();
    assert!(
        edit_commit::dispatch(&f.state.db, files, None, &receipt)
            .await
            .is_err()
    );
    let pending = files.recover_workspace_commits(id).await.unwrap();
    assert_eq!(pending.len(), 1);
    assert!(pending[0].paths[0].queued);
    assert!(!pending[0].paths[1].queued);
    assert!(pending[0].paths.iter().all(|p| !p.acknowledged));
    sqlx::query("DROP TRIGGER fail_middle_path")
        .execute(&f.state.db)
        .await
        .unwrap();
    edit_commit::resume(&f.state.db, files, None, id)
        .await
        .unwrap();
    let delivered = files.recover_workspace_commits(id).await.unwrap();
    assert!(
        delivered[0]
            .paths
            .iter()
            .all(|p| p.queued && !p.acknowledged)
    );
    // Replay the stale pre-ack receipt, representing a crash after INSERT but before its marker.
    // Replay receipt cũ trước ack, đại diện crash sau INSERT nhưng trước marker.
    edit_commit::dispatch(&f.state.db, files, None, &receipt)
        .await
        .unwrap();
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM code_index_jobs WHERE project_id=? AND request_key IS NOT NULL",
    )
    .bind(id)
    .fetch_one(&f.state.db)
    .await
    .unwrap();
    assert_eq!(count, 3);
    assert_eq!(files.file_fingerprint(id, "a.rs").await.unwrap(), before);
    drain(&f.state.db, files, id).await;
    assert!(
        files
            .recover_workspace_commits(id)
            .await
            .unwrap()
            .is_empty()
    );
    let publication: (u64, Option<u64>, String) = sqlx::query_as("SELECT index_version,graph_index_version,status FROM code_index_metadata WHERE project_id=?").bind(id).fetch_one(&f.state.db).await.unwrap();
    assert_eq!(publication.1, Some(publication.0));
    assert_eq!(publication.2, "ready");
    assert!(
        search(&f.state.db, id, "after_a")
            .await
            .results
            .iter()
            .any(|r| r.name.as_deref() == Some("after_a"))
    );
    assert!(
        search(&f.state.db, id, "added_b")
            .await
            .results
            .iter()
            .any(|r| r.name.as_deref() == Some("added_b"))
    );
    assert!(
        !search(&f.state.db, id, "removed_c")
            .await
            .results
            .iter()
            .any(|r| r.name.as_deref() == Some("removed_c"))
    );
    files.remove_project_root(id).await.unwrap();
    f.cleanup().await;
}

/// Concurrent MariaDB receipt inserts return one scoped obligation and preserve exact checksum/event.
/// Insert receipt MariaDB đồng thời trả một obligation đúng scope và giữ checksum/event chính xác.
#[tokio::test]
async fn concurrent_receipt_insert_is_idempotent_and_project_scoped() {
    let mut f = Fixture::isolated().await;
    let root = test_tmp_root("edit-r9-concurrent");
    let other_root = test_tmp_root("edit-r9-other");
    let id = f.project(&root).await;
    let other = f.project(&other_root).await;
    let queue = IndexJobQueue::new(f.state.db.clone());
    let scope = CodeIndexScope::new(id).unwrap();
    let other_scope = CodeIndexScope::new(other).unwrap();
    let key = "receipt-concurrent-r9";
    let (a, b) = tokio::join!(
        queue.enqueue_receipt(
            scope,
            "src/a.rs",
            "modify",
            Some("sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
            key
        ),
        queue.enqueue_receipt(
            scope,
            "src/a.rs",
            "modify",
            Some("sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
            key
        ),
    );
    let first = a.unwrap();
    let second = b.unwrap();
    assert_eq!(first, second);
    let other_id = queue
        .enqueue_receipt(
            other_scope,
            "src/a.rs",
            "modify",
            Some("sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"),
            key,
        )
        .await
        .unwrap();
    assert_ne!(first, other_id);
    let rows: Vec<(u64, u64, String, String, Option<String>, Vec<u8>)> = sqlx::query_as("SELECT id,project_id,path,event_type,source_checksum,request_key FROM code_index_jobs WHERE request_key=? ORDER BY project_id").bind(key).fetch_all(&f.state.db).await.unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].2, "src/a.rs");
    assert_eq!(rows[0].3, "modify");
    assert_eq!(rows[0].5, key.as_bytes());
    f.cleanup().await;
}

/// Keep A processing while B commits, retry A's obligation and verify B's final published visibility.
/// Giữ A processing khi B commit, retry nghĩa vụ A và kiểm chứng B visible sau publication cuối.
#[tokio::test]
async fn processing_and_late_receipts_cannot_erase_successor_revision() {
    let mut f = Fixture::isolated().await;
    let root = test_tmp_root("edit-r8-order");
    let other_root = test_tmp_root("edit-r8-other");
    let id = f.project(&root).await;
    let other = f.project(&other_root).await;
    let files = &f.state.files;
    let queue = IndexJobQueue::new(f.state.db.clone());
    let scope = CodeIndexScope::new(id).unwrap();
    let a = files
        .write_file(id, "a.rs", b"pub fn revision_a() {}\n", None)
        .await
        .unwrap();
    queue
        .enqueue(scope, "a.rs", "create", Some(&a.checksum))
        .await
        .unwrap();
    drain(&f.state.db, files, id).await;
    let old_job = queue
        .enqueue_receipt(scope, "a.rs", "modify", Some(&a.checksum), "old-receipt:0")
        .await
        .unwrap();
    let claimed = queue.claim_next(scope).await.unwrap().unwrap();
    assert_eq!(claimed.id, old_job);
    let w = EditWorkspace::new();
    let workspace = w.begin(id);
    w.write_file(
        files,
        id,
        &workspace,
        "a.rs",
        b"pub fn revision_b() {}\n".to_vec(),
        Some(&a.checksum),
    )
    .await
    .unwrap();
    let committed = w
        .commit(files, id, &workspace)
        .await
        .unwrap()
        .receipt
        .unwrap();
    edit_commit::dispatch(&f.state.db, files, None, &committed)
        .await
        .unwrap();
    let jobs:Vec<(u64,String,Option<String>)>=sqlx::query_as("SELECT id,status,source_checksum FROM code_index_jobs WHERE project_id=? AND path='a.rs' ORDER BY id").bind(id).fetch_all(&f.state.db).await.unwrap();
    assert!(jobs.iter().any(|j| j.0 == old_job && j.1 == "processing"));
    assert!(
        jobs.iter()
            .any(|j| j.1 == "pending" && j.2 == committed.paths[0].new_sha256)
    );
    assert_eq!(
        queue
            .enqueue_receipt(scope, "a.rs", "modify", Some(&a.checksum), "old-receipt:0")
            .await
            .unwrap(),
        old_job
    );
    // Expire only the fixture's lease; the production worker reclaims and rejects stale A.
    // Chỉ làm hết lease fixture; worker production reclaim và từ chối A stale.
    sqlx::query("UPDATE code_index_jobs SET locked_at=CURRENT_TIMESTAMP(6)-INTERVAL 61 SECOND WHERE id=? AND project_id=?").bind(old_job).bind(id).execute(&f.state.db).await.unwrap();
    drain(&f.state.db, files, id).await;
    let state: String =
        sqlx::query_scalar("SELECT status FROM code_index_jobs WHERE id=? AND project_id=?")
            .bind(old_job)
            .bind(id)
            .fetch_one(&f.state.db)
            .await
            .unwrap();
    assert_eq!(state, "skipped");
    assert!(
        search(&f.state.db, id, "revision_b")
            .await
            .results
            .iter()
            .any(|r| r.name.as_deref() == Some("revision_b"))
    );
    assert!(
        !search(&f.state.db, id, "revision_a")
            .await
            .results
            .iter()
            .any(|r| r.name.as_deref() == Some("revision_a"))
    );
    let other_scope = CodeIndexScope::new(other).unwrap();
    let other_bytes = files
        .write_file(other, "a.rs", b"pub fn project_other() {}\n", None)
        .await
        .unwrap();
    queue
        .enqueue_receipt(
            other_scope,
            "a.rs",
            "create",
            Some(&other_bytes.checksum),
            "old-receipt:0",
        )
        .await
        .unwrap();
    drain(&f.state.db, files, other).await;
    assert!(
        !search(&f.state.db, id, "project_other")
            .await
            .results
            .iter()
            .any(|r| r.name.as_deref() == Some("project_other"))
    );
    let next = w.begin(id);
    w.delete_file(files, id, &next, "a.rs").await.unwrap();
    let deleted = w.commit(files, id, &next).await.unwrap().receipt.unwrap();
    edit_commit::dispatch(&f.state.db, files, None, &deleted)
        .await
        .unwrap();
    drain(&f.state.db, files, id).await;
    assert!(matches!(
        files.read_file(id, "a.rs").await,
        Err(FileServiceError::FileNotFound)
    ));
    assert!(
        !search(&f.state.db, id, "revision_b")
            .await
            .results
            .iter()
            .any(|r| r.name.as_deref() == Some("revision_b"))
    );
    files.remove_project_root(id).await.unwrap();
    files.remove_project_root(other).await.unwrap();
    f.cleanup().await;
}

/// Run actual stdio begin/stage/patch/diff/read/grep/commit/discard and verify terminal binding/EOF.
/// Chạy stdio thật begin/stage/patch/diff/read/grep/commit/discard, kiểm binding terminal và EOF.
#[tokio::test]
async fn mcp_stdio_edit_lifecycle_uses_durable_production_boundary() {
    let mut f = Fixture::isolated().await;
    let root = test_tmp_root("edit-r8-stdio");
    let id = f.project(&root).await;
    let (name, slug): (String, String) =
        sqlx::query_as("SELECT name,slug FROM projects WHERE id=?")
            .bind(id)
            .fetch_one(&f.state.db)
            .await
            .unwrap();
    f.state
        .files
        .write_file(
            id,
            ".forgerust/project.json",
            &serde_json::to_vec(&json!({"id":id,"name":name,"slug":slug,"root_path":root}))
                .unwrap(),
            None,
        )
        .await
        .unwrap();
    f.state
        .files
        .write_file(id, "a.rs", b"pub fn before() {}\n", None)
        .await
        .unwrap();
    let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}});
    let call = |id: u64, name: &str, args: Value| json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":args}});
    let requests = vec![
        init,
        call(2, "edit_begin", json!({})),
        call(3, "edit_begin", json!({})),
        call(
            4,
            "write_file",
            json!({"path":"a.rs","content":"pub fn after() {}\n"}),
        ),
        call(5, "code_read", json!({"path":"./a.rs","symbol":"before"})),
        call(
            6,
            "apply_patch",
            json!({"patch":"--- /dev/null\n+++ b/b.rs\n@@ -0,0 +1 @@\n+pub fn staged_new() {}\n"}),
        ),
        call(7, "edit_diff", json!({})),
        call(8, "code_grep", json!({"pattern":"staged_new"})),
        call(9, "edit_commit", json!({})),
        call(10, "edit_status", json!({})),
        call(11, "edit_begin", json!({})),
        call(12, "delete_file", json!({"path":"b.rs"})),
        call(
            13,
            "code_read",
            json!({"path":"./b.rs","symbol":"staged_new"}),
        ),
        call(14, "edit_discard", json!({})),
        call(15, "code_grep", json!({"pattern":"staged_new"})),
    ];
    let mut child = Command::new(env!("CARGO_BIN_EXE_forgerust"))
        .args(["mcp-server", "--project-id", &id.to_string()])
        .current_dir(&root)
        .env("FORGERUST_DATABASE_URL", &f.settings.database.url)
        .env("FORGERUST_GLOBAL_SKILLS_ROOT", &root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let input = requests
        .iter()
        .map(|r| format!("{r}\n"))
        .collect::<String>();
    let (output, _) = tokio::time::timeout(Duration::from_secs(30), async {
        tokio::join!(child.wait_with_output(), async move {
            stdin.write_all(input.as_bytes()).await.unwrap();
            drop(stdin);
        })
    })
    .await
    .expect("MCP must exit on EOF");
    let output = output.unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let responses: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    let response = |id: u64| responses.iter().find(|r| r["id"] == id).unwrap();
    assert_eq!(response(3)["error"]["message"], "workspace_already_active");
    assert_eq!(response(5)["error"]["message"], "staged_file_unindexed");
    assert!(
        response(7)["result"]["structuredContent"]["diff"]
            .as_str()
            .unwrap()
            .contains("@@")
    );
    assert_eq!(
        response(8)["result"]["structuredContent"]["matches"][0]["source"],
        "edit_overlay"
    );
    assert_eq!(
        response(9)["result"]["structuredContent"]["receipt"]["state"],
        "committed"
    );
    assert_eq!(
        response(9)["result"]["structuredContent"]["post_processing_pending"],
        false
    );
    assert_eq!(response(10)["error"]["message"], "workspace_required");
    assert_eq!(response(13)["error"]["message"], "file_not_found");
    assert_eq!(
        response(15)["result"]["structuredContent"]["matches"][0]["source"],
        "disk"
    );
    assert_eq!(
        f.state.files.read_file(id, "a.rs").await.unwrap().content,
        b"pub fn after() {}\n"
    );
    drain(&f.state.db, &f.state.files, id).await;
    let response = code_read::read_indexed_symbol_with_cache(
        &f.state.files,
        &CodeCache::new(),
        id,
        "a.rs",
        "after",
        None,
    )
    .await
    .unwrap();
    assert!(response.content.contains("after"));
    f.state.files.remove_project_root(id).await.unwrap();
    f.cleanup().await;
}
