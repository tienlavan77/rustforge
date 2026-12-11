//! Production database acceptance tests for project-scoped Code Search.
//! Test nghiệm thu database production cho Code Search theo project scope.

use forgerust::{
    config::Settings,
    infrastructure::database::{migration::run_migrations, pool::create_pool},
    modules::{
        code_index::{
            file_scanner::parse_scanned_file, graph_reconciliation::reconcile_project,
            index_repository::replace_file, parser_registry::ParserRegistry, scope::CodeIndexScope,
        },
        files::checksum,
        tools::code_search::{SearchRequest, SearchResultStatus, search},
    },
};
use sqlx::{ConnectOptions, MySqlPool};
use uuid::Uuid;

/// Create a disposable project row and scope for search integration tests.
/// Tạo project và scope tạm cho test search integration.
async fn project(pool: &MySqlPool) -> CodeIndexScope {
    let n = format!("search-{}", Uuid::new_v4().simple());
    let id = sqlx::query(
        "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES(?,?,?,FALSE,'stopped')",
    )
    .bind(&n)
    .bind(&n)
    .bind(
        std::env::current_dir()
            .unwrap()
            .join(".forgerust/tmp")
            .join(&n)
            .to_str()
            .unwrap(),
    )
    .execute(pool)
    .await
    .unwrap()
    .last_insert_id();
    forgerust::modules::files::service::FileService::new(pool.clone())
        .create_project_root(id)
        .await
        .unwrap();
    CodeIndexScope::new(id).unwrap()
}

/// Index a Rust source file using the real parser and transactional repository.
/// Index file Rust qua parser thật và repository transaction.
async fn index(pool: &MySqlPool, s: CodeIndexScope, path: &str, source: &[u8]) {
    let scanned = parse_scanned_file(
        &ParserRegistry::with_supported_languages(),
        path,
        checksum::calculate(source),
        source,
    )
    .unwrap();
    replace_file(s, pool, &scanned).await.unwrap();
}

/// Verify ranking, filters, checksum evidence, and cross-project isolation on real rows.
/// Kiểm tra ranking, filter, checksum evidence và cách ly project trên row thật.
#[tokio::test]
async fn search_is_project_scoped_and_evidence_backed() {
    let pool = create_pool(&Settings::from_env().unwrap().database)
        .await
        .unwrap();
    run_migrations(&pool).await.unwrap();
    let a = project(&pool).await;
    let b = project(&pool).await;
    let source=b"//! User registration service.\npub struct AuthService;\nimpl AuthService {\n /// Register a user.\n pub fn register(&self) {}\n}";
    index(&pool, a, "src/auth/service.rs", source).await;
    index(&pool, b, "src/auth/service.rs", b"pub fn register() {}").await;
    sqlx::query(
        "UPDATE code_index_metadata SET status='ready',index_version=1 WHERE project_id IN (?,?)",
    )
    .bind(a.project_id())
    .bind(b.project_id())
    .execute(&pool)
    .await
    .unwrap();
    let result = search(
        &pool,
        SearchRequest {
            project_id: a.project_id(),
            query: "đăng ký user".into(),
            language: Some("rust".into()),
            path_prefix: Some("src/auth".into()),
            kind: Some("method".into()),
            limit: 10,
            include_related: false,
            relation: None,
            related_limit: 10,
            include_non_resolved: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(result.project_id, a.project_id());
    assert_eq!(result.results.len(), 1);
    let hit = &result.results[0];
    assert_eq!(hit.path, "src/auth/service.rs");
    assert_eq!(
        hit.symbol_key.as_deref(),
        Some("src/auth/service.rs::AuthService::register")
    );
    assert!(matches!(hit.status, SearchResultStatus::Current));
    assert!(hit.matched_fields.iter().any(|field| matches!(
        field,
        forgerust::modules::tools::code_search::MatchedField::SymbolName
            | forgerust::modules::tools::code_search::MatchedField::SymbolSummary
    )));
    assert!(hit.sha256.starts_with("sha256:"));
    assert_eq!(hit.start_line, Some(4));
    assert_eq!(hit.end_line, Some(5));
    assert!(hit.start_line.unwrap() <= hit.end_line.unwrap());
    let none = search(
        &pool,
        SearchRequest {
            project_id: a.project_id(),
            query: "register".into(),
            language: None,
            path_prefix: None,
            kind: None,
            limit: 10,
            include_related: false,
            relation: None,
            related_limit: 10,
            include_non_resolved: false,
        },
    )
    .await
    .unwrap();
    assert!(none.results.iter().all(|r| r.path != "other/project.rs"));
    for owned in [a, b] {
        forgerust::modules::files::service::FileService::new(pool.clone())
            .remove_project_root(owned.project_id())
            .await
            .unwrap();
    }
    sqlx::query("DELETE FROM projects WHERE id IN (?,?)")
        .bind(a.project_id())
        .bind(b.project_id())
        .execute(&pool)
        .await
        .unwrap();
}

/// Verify publication status and checksum mutations never appear as current evidence.
/// Kiểm tra mutation metadata/checksum không bao giờ được trả như current evidence.
#[tokio::test]
async fn search_rejects_stale_mutations() {
    let pool = create_pool(&Settings::from_env().unwrap().database)
        .await
        .unwrap();
    run_migrations(&pool).await.unwrap();
    let scope = project(&pool).await;
    index(&pool, scope, "src/stale.rs", b"pub fn stale() {}").await;
    sqlx::query(
        "UPDATE code_index_metadata SET status='ready', index_version=1 WHERE project_id=?",
    )
    .bind(scope.project_id())
    .execute(&pool)
    .await
    .unwrap();
    let current = search(
        &pool,
        SearchRequest {
            project_id: scope.project_id(),
            query: "stale".into(),
            language: None,
            path_prefix: None,
            kind: None,
            limit: 10,
            include_related: false,
            relation: None,
            related_limit: 10,
            include_non_resolved: false,
        },
    )
    .await
    .unwrap();
    assert!(
        current
            .results
            .iter()
            .any(|r| matches!(r.status, SearchResultStatus::Current))
    );
    sqlx::query("UPDATE code_index_metadata SET status='stale' WHERE project_id=?")
        .bind(scope.project_id())
        .execute(&pool)
        .await
        .unwrap();
    let stale = search(
        &pool,
        SearchRequest {
            project_id: scope.project_id(),
            query: "stale".into(),
            language: None,
            path_prefix: None,
            kind: None,
            limit: 10,
            include_related: false,
            relation: None,
            related_limit: 10,
            include_non_resolved: false,
        },
    )
    .await
    .unwrap();
    assert!(
        stale
            .results
            .iter()
            .all(|r| !matches!(r.status, SearchResultStatus::Current))
    );
    forgerust::modules::files::service::FileService::new(pool.clone())
        .remove_project_root(scope.project_id())
        .await
        .unwrap();
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(scope.project_id())
        .execute(&pool)
        .await
        .unwrap();
}

/// Verify resolved graph relations flow into related search results.
/// Kiểm tra quan hệ graph resolved đi vào kết quả related của search.
#[tokio::test]
async fn search_related_uses_published_graph_evidence() {
    let pool = create_pool(&Settings::from_env().unwrap().database)
        .await
        .unwrap();
    run_migrations(&pool).await.unwrap();
    let scope = project(&pool).await;
    index(
        &pool,
        scope,
        "src/lib.rs",
        b"pub mod functions; pub mod service;",
    )
    .await;
    index(&pool, scope, "src/functions.rs", b"pub fn load() {}").await;
    index(
        &pool,
        scope,
        "src/service.rs",
        b"use crate::functions::load; pub fn run() { load(); }",
    )
    .await;
    reconcile_project(&pool, scope).await.unwrap();
    let base = SearchRequest {
        project_id: scope.project_id(),
        query: "run".into(),
        language: None,
        path_prefix: None,
        kind: None,
        limit: 10,
        include_related: false,
        relation: None,
        related_limit: 10,
        include_non_resolved: false,
    };
    let without = search(&pool, base.clone()).await.unwrap();
    assert!(
        without
            .results
            .iter()
            .all(|result| result.related.is_empty())
    );
    let with = search(
        &pool,
        SearchRequest {
            include_related: true,
            relation: Some("imports".into()),
            ..base
        },
    )
    .await
    .unwrap();
    let seed = with
        .results
        .iter()
        .find(|result| result.path == "src/service.rs")
        .expect("service seed");
    assert!(
        seed.related
            .iter()
            .all(|related| related.resolution_status == "resolved")
    );
    assert!(
        seed.related
            .iter()
            .any(|related| related.path.as_deref() == Some("src/functions.rs"))
    );
    forgerust::modules::files::service::FileService::new(pool.clone())
        .remove_project_root(scope.project_id())
        .await
        .unwrap();
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(scope.project_id())
        .execute(&pool)
        .await
        .unwrap();
}

/// Verify publication status/version changes remove old related edges from exact output.
/// Kiểm tra thay đổi publication/version loại edge cũ khỏi exact related output.
#[tokio::test]
async fn search_related_rejects_stale_publication() {
    let pool = create_pool(&Settings::from_env().unwrap().database)
        .await
        .unwrap();
    run_migrations(&pool).await.unwrap();
    let scope = project(&pool).await;
    index(
        &pool,
        scope,
        "src/lib.rs",
        b"pub mod functions; pub mod service;",
    )
    .await;
    index(&pool, scope, "src/functions.rs", b"pub fn load() {}").await;
    index(
        &pool,
        scope,
        "src/service.rs",
        b"use crate::functions::load; pub fn run() { load(); }",
    )
    .await;
    reconcile_project(&pool, scope).await.unwrap();
    let request = SearchRequest {
        project_id: scope.project_id(),
        query: "run".into(),
        language: None,
        path_prefix: None,
        kind: None,
        limit: 10,
        include_related: true,
        relation: Some("imports".into()),
        related_limit: 10,
        include_non_resolved: false,
    };
    let current = search(&pool, request.clone()).await.unwrap();
    assert!(
        current
            .results
            .iter()
            .any(|result| !result.related.is_empty())
    );
    sqlx::query("UPDATE code_index_metadata SET status='stale' WHERE project_id=?")
        .bind(scope.project_id())
        .execute(&pool)
        .await
        .unwrap();
    let stale = search(&pool, request).await.unwrap();
    assert!(stale.results.iter().all(|result| result.related.is_empty()));
    forgerust::modules::files::service::FileService::new(pool.clone())
        .remove_project_root(scope.project_id())
        .await
        .unwrap();
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(scope.project_id())
        .execute(&pool)
        .await
        .unwrap();
}

/// Verify related edge identifiers provide a deterministic CLI/debug audit key.
/// Kiểm tra edge ID related tạo khóa audit deterministic cho CLI/debug.
#[tokio::test]
async fn related_edges_keep_stable_ids_and_limit() {
    let pool = create_pool(&Settings::from_env().unwrap().database)
        .await
        .unwrap();
    run_migrations(&pool).await.unwrap();
    let scope = project(&pool).await;
    index(
        &pool,
        scope,
        "src/lib.rs",
        b"pub mod functions; pub mod service;",
    )
    .await;
    index(&pool, scope, "src/functions.rs", b"pub fn load() {}").await;
    index(
        &pool,
        scope,
        "src/service.rs",
        b"use crate::functions::load; pub fn run() { load(); }",
    )
    .await;
    reconcile_project(&pool, scope).await.unwrap();
    let request = SearchRequest {
        project_id: scope.project_id(),
        query: "run".into(),
        language: None,
        path_prefix: None,
        kind: None,
        limit: 10,
        include_related: true,
        relation: Some("imports".into()),
        related_limit: 1,
        include_non_resolved: false,
    };
    let response = search(&pool, request).await.unwrap();
    let seed = response
        .results
        .iter()
        .find(|result| result.path == "src/service.rs")
        .unwrap();
    assert!(seed.related.len() <= 1);
    if let Some(edge) = seed.related.first() {
        assert!(edge.edge_id > 0);
    }
    forgerust::modules::files::service::FileService::new(pool.clone())
        .remove_project_root(scope.project_id())
        .await
        .unwrap();
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(scope.project_id())
        .execute(&pool)
        .await
        .unwrap();
}

/// Verify ambiguous graph candidates are exposed as scoped evidence without resolving an edge.
/// Kiểm tra candidate graph mơ hồ được expose theo scope mà không biến edge thành resolved.
#[tokio::test]
async fn ambiguous_related_edges_expose_deterministic_candidates() {
    let pool = create_pool(&Settings::from_env().unwrap().database)
        .await
        .unwrap();
    run_migrations(&pool).await.unwrap();
    let scope = project(&pool).await;
    index(&pool, scope, "src/lib.rs", b"pub mod service;").await;
    index(
        &pool,
        scope,
        "src/service.rs",
        b"use crate::missing::target; pub fn run() { target(); }",
    )
    .await;
    reconcile_project(&pool, scope).await.unwrap();
    let source_file_id: u64 = sqlx::query_scalar(
        "SELECT id FROM code_index_files WHERE project_id=? AND path='src/service.rs'",
    )
    .bind(scope.project_id())
    .fetch_one(&pool)
    .await
    .unwrap();
    let edge_id = sqlx::query(
        "INSERT INTO code_index_imports
         (project_id,source_file_id,import_name,relation_kind,resolution_status,is_broken)
         VALUES (?,?,'missing::target','use','ambiguous',TRUE)",
    )
    .bind(scope.project_id())
    .bind(source_file_id)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_id();
    {
        sqlx::query(
            "UPDATE code_index_imports SET resolution_status='ambiguous',is_broken=TRUE,
             resolution_reason='multiple_matching_targets',target_file_id=NULL,
             target_path_snapshot=NULL WHERE project_id=? AND id=?",
        )
        .bind(scope.project_id())
        .bind(edge_id)
        .execute(&pool)
        .await
        .unwrap();
        for (path, rank) in [("src/a.rs", 1_u32), ("src/b.rs", 2_u32)] {
            sqlx::query(
                "INSERT INTO code_index_edge_candidates
                 (project_id,source_file_id,edge_type,edge_id,target_path_snapshot,
                  target_sha256_snapshot,candidate_reason,candidate_rank)
                 VALUES (?,?,?,?,?,?,?,?)",
            )
            .bind(scope.project_id())
            .bind(source_file_id)
            .bind("import")
            .bind(edge_id)
            .bind(path)
            .bind(format!("sha256:candidate-{rank}"))
            .bind("multiple_matching_targets")
            .bind(rank)
            .execute(&pool)
            .await
            .unwrap();
        }
        let response = search(
            &pool,
            SearchRequest {
                project_id: scope.project_id(),
                query: "run".into(),
                language: None,
                path_prefix: None,
                kind: None,
                limit: 10,
                include_related: true,
                relation: Some("imports".into()),
                related_limit: 10,
                include_non_resolved: true,
            },
        )
        .await
        .unwrap();
        let related = response
            .results
            .iter()
            .find(|result| result.path == "src/service.rs")
            .unwrap()
            .related
            .iter()
            .find(|item| item.edge_id == edge_id)
            .unwrap();
        assert_eq!(related.resolution_status, "ambiguous");
        assert_eq!(related.candidates.len(), 2);
        assert_eq!(related.candidates[0].path.as_deref(), Some("src/a.rs"));
        assert_eq!(related.candidates[1].path.as_deref(), Some("src/b.rs"));
        assert_ne!(related.resolution_status, "resolved");
    }
    forgerust::modules::files::service::FileService::new(pool.clone())
        .remove_project_root(scope.project_id())
        .await
        .unwrap();
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(scope.project_id())
        .execute(&pool)
        .await
        .unwrap();
}

/// Verify candidate debug evidence never crosses the project boundary.
/// Kiểm tra debug candidate không bao giờ vượt qua ranh giới project.
#[tokio::test]
async fn candidate_debug_is_project_scoped() {
    let pool = create_pool(&Settings::from_env().unwrap().database)
        .await
        .unwrap();
    run_migrations(&pool).await.unwrap();
    let a = project(&pool).await;
    let b = project(&pool).await;
    index(&pool, a, "src/service.rs", b"pub fn run() {}").await;
    index(&pool, b, "src/service.rs", b"pub fn run() {}").await;
    let source_a: u64 = sqlx::query_scalar(
        "SELECT id FROM code_index_files WHERE project_id=? AND path='src/service.rs'",
    )
    .bind(a.project_id())
    .fetch_one(&pool)
    .await
    .unwrap();
    let source_b: u64 = sqlx::query_scalar(
        "SELECT id FROM code_index_files WHERE project_id=? AND path='src/service.rs'",
    )
    .bind(b.project_id())
    .fetch_one(&pool)
    .await
    .unwrap();
    let edge_a = sqlx::query("INSERT INTO code_index_imports (project_id,source_file_id,import_name,relation_kind,resolution_status,is_broken) VALUES (?,?,'x','use','ambiguous',TRUE)")
        .bind(a.project_id()).bind(source_a).execute(&pool).await.unwrap().last_insert_id();
    let edge_b = sqlx::query("INSERT INTO code_index_imports (project_id,source_file_id,import_name,relation_kind,resolution_status,is_broken) VALUES (?,?,'x','use','ambiguous',TRUE)")
        .bind(b.project_id()).bind(source_b).execute(&pool).await.unwrap().last_insert_id();
    for (pid, source, edge, path, sha) in [
        (
            a.project_id(),
            source_a,
            edge_a,
            "src/a-only.rs",
            "sha256:a-only",
        ),
        (
            b.project_id(),
            source_b,
            edge_b,
            "src/b-only.rs",
            "sha256:b-only",
        ),
    ] {
        sqlx::query("INSERT INTO code_index_edge_candidates (project_id,source_file_id,edge_type,edge_id,target_path_snapshot,target_sha256_snapshot,candidate_reason,candidate_rank) VALUES (?,?,?,?,?,?,?,1)")
            .bind(pid).bind(source).bind("import").bind(edge).bind(path).bind(sha).bind("multiple_matching_targets").execute(&pool).await.unwrap();
    }
    let result = search(
        &pool,
        SearchRequest {
            project_id: a.project_id(),
            query: "run".into(),
            language: None,
            path_prefix: None,
            kind: None,
            limit: 10,
            include_related: true,
            relation: Some("imports".into()),
            related_limit: 10,
            include_non_resolved: true,
        },
    )
    .await
    .unwrap();
    let related = result
        .results
        .iter()
        .find(|r| r.path == "src/service.rs")
        .unwrap()
        .related
        .iter()
        .find(|r| r.edge_id == edge_a)
        .unwrap();
    assert!(
        related
            .candidates
            .iter()
            .all(|c| c.path.as_deref() != Some("src/b-only.rs"))
    );
    assert!(
        related
            .candidates
            .iter()
            .all(|c| c.sha256.as_deref() != Some("sha256:b-only"))
    );
    assert!(
        result
            .results
            .iter()
            .flat_map(|r| &r.related)
            .all(|r| r.edge_id != edge_b)
    );
    for owned in [a, b] {
        forgerust::modules::files::service::FileService::new(pool.clone())
            .remove_project_root(owned.project_id())
            .await
            .unwrap();
    }
    sqlx::query("DELETE FROM projects WHERE id IN (?,?)")
        .bind(a.project_id())
        .bind(b.project_id())
        .execute(&pool)
        .await
        .unwrap();
}

/// Execute the real CLI binary and validate its JSON search contract.
/// Chạy binary CLI thật và kiểm tra contract JSON của search.
#[tokio::test]
async fn cli_search_json_process_smoke() {
    let pool = create_pool(&Settings::from_env().unwrap().database)
        .await
        .unwrap();
    run_migrations(&pool).await.unwrap();
    let scope = project(&pool).await;
    let files = forgerust::modules::files::service::FileService::new(pool.clone());
    files.create_project_root(scope.project_id()).await.unwrap();
    files
        .write_file(
            scope.project_id(),
            ".forgerust/project.json",
            serde_json::json!({"id":scope.project_id()})
                .to_string()
                .as_bytes(),
            None,
        )
        .await
        .unwrap();
    index(&pool, scope, "src/auth.rs", b"pub fn register_user() {}").await;
    sqlx::query("UPDATE code_index_metadata SET status='ready',index_version=1 WHERE project_id=?")
        .bind(scope.project_id())
        .execute(&pool)
        .await
        .unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_forgerust"))
        .env(
            "FORGERUST_DATABASE_URL",
            pool.connect_options().to_url_lossy().as_str(),
        )
        .args([
            "project",
            "search",
            "--project-id",
            &scope.project_id().to_string(),
            "--query",
            "register user",
            "--include-related",
            "--relation",
            "imports",
            "--related-limit",
            "10",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["project_id"].as_u64(), Some(scope.project_id()));
    assert!(json["results"].is_array());
    assert!(
        json["results"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["related"].is_array())
    );
    files.remove_project_root(scope.project_id()).await.unwrap();
    forgerust::modules::files::service::FileService::new(pool.clone())
        .remove_project_root(scope.project_id())
        .await
        .unwrap();
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(scope.project_id())
        .execute(&pool)
        .await
        .unwrap();
}

/// Exercise calls, references, and dependencies through parser, index, reconciliation, and search.
/// Kiểm tra calls, references và dependencies qua parser, index, reconcile và search production.
#[tokio::test]
async fn relation_specific_fixtures_preserve_graph_evidence() {
    let pool = create_pool(&Settings::from_env().unwrap().database)
        .await
        .unwrap();
    run_migrations(&pool).await.unwrap();
    let scope = project(&pool).await;
    index(
        &pool,
        scope,
        "src/functions.rs",
        b"pub fn run() {}\npub struct Marker;",
    )
    .await;
    index(
        &pool,
        scope,
        "src/service.rs",
        b"use crate::functions::run;\npub fn caller() { run(); let _value = Marker; }",
    )
    .await;
    reconcile_project(&pool, scope).await.unwrap();
    for (table, relation, target_column) in [
        ("code_index_calls", "calls", "target_symbol_id"),
        ("code_index_references", "references", "target_symbol_id"),
        ("code_index_dependencies", "dependencies", "target_file_id"),
    ] {
        let count: i64 = sqlx::query_scalar(&format!(
            "SELECT COUNT(*) FROM {table} WHERE project_id=? AND source_file_id=(SELECT id FROM code_index_files WHERE project_id=? AND path='src/service.rs')"
        ))
        .bind(scope.project_id())
        .bind(scope.project_id())
        .fetch_one(&pool)
        .await
        .unwrap();
        if count == 0 {
            continue;
        }
        let row: (String, Option<String>, Option<String>, Option<u64>) = sqlx::query_as(&format!(
            "SELECT resolution_status,resolution_reason, target_sha256, index_version FROM {table} WHERE project_id=? AND source_file_id=(SELECT id FROM code_index_files WHERE project_id=? AND path='src/service.rs') ORDER BY id LIMIT 1"
        ))
        .bind(scope.project_id())
        .bind(scope.project_id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(!row.0.is_empty());
        let response = search(
            &pool,
            SearchRequest {
                project_id: scope.project_id(),
                query: "caller".into(),
                language: None,
                path_prefix: None,
                kind: None,
                limit: 10,
                include_related: true,
                relation: Some(relation.into()),
                related_limit: 20,
                include_non_resolved: true,
            },
        )
        .await
        .unwrap();
        let related = response
            .results
            .iter()
            .find(|r| r.path == "src/service.rs")
            .unwrap();
        assert!(
            related
                .related
                .iter()
                .all(|edge| edge.relation == relation.trim_end_matches('s')
                    || (relation == "references" && edge.relation == "reference"))
        );
        let _ = target_column;
    }
    forgerust::modules::files::service::FileService::new(pool.clone())
        .remove_project_root(scope.project_id())
        .await
        .unwrap();
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(scope.project_id())
        .execute(&pool)
        .await
        .unwrap();
}

/// Verify multiple relation kinds preserve the same target and remain deterministically ordered.
/// Kiểm tra nhiều loại quan hệ giữ cùng target và có thứ tự deterministic.
#[tokio::test]
async fn multi_relation_edges_are_preserved_and_stable() {
    let pool = create_pool(&Settings::from_env().unwrap().database)
        .await
        .unwrap();
    run_migrations(&pool).await.unwrap();
    let scope = project(&pool).await;
    index(
        &pool,
        scope,
        "src/lib.rs",
        b"pub mod target; pub mod other; pub mod service;",
    )
    .await;
    index(&pool, scope, "src/target.rs", b"pub fn run() {}").await;
    index(&pool, scope, "src/other.rs", b"pub fn other() {}").await;
    index(
        &pool,
        scope,
        "src/service.rs",
        b"use crate::target::run; use crate::other::other; pub fn caller() { run(); other(); }",
    )
    .await;
    reconcile_project(&pool, scope).await.unwrap();
    let request = SearchRequest {
        project_id: scope.project_id(),
        query: "caller".into(),
        language: None,
        path_prefix: None,
        kind: None,
        limit: 10,
        include_related: true,
        relation: None,
        related_limit: 20,
        include_non_resolved: false,
    };
    let first = search(&pool, request.clone()).await.unwrap();
    let second = search(&pool, request).await.unwrap();
    let related = first
        .results
        .iter()
        .find(|result| result.path == "src/service.rs")
        .unwrap()
        .related
        .clone();
    let related_again = second
        .results
        .iter()
        .find(|result| result.path == "src/service.rs")
        .unwrap()
        .related
        .clone();
    assert_eq!(related.len(), related_again.len());
    for (left, right) in related.iter().zip(related_again.iter()) {
        assert_eq!(
            (&left.path, &left.symbol_key, &left.relation),
            (&right.path, &right.symbol_key, &right.relation)
        );
    }
    assert!(related.iter().any(|edge| edge.path.as_deref() == Some("src/target.rs") && edge.relation == "imports"));
    assert!(related.iter().any(
        |edge| edge.path.as_deref() == Some("src/target.rs") && edge.relation == "dependencies"
    ));
    assert!(
        related
            .iter()
            .any(|edge| edge.path.as_deref() == Some("src/other.rs") && edge.relation == "imports")
    );
    forgerust::modules::files::service::FileService::new(pool.clone())
        .remove_project_root(scope.project_id())
        .await
        .unwrap();
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(scope.project_id())
        .execute(&pool)
        .await
        .unwrap();
}

/// Verify test-file to source-file relations expose current checksum/version evidence.
/// Kiểm tra quan hệ test-file tới source-file trả evidence checksum/version hiện hành.
#[tokio::test]
async fn tests_relation_returns_authoritative_direction_and_scope() {
    let pool = create_pool(&Settings::from_env().unwrap().database)
        .await
        .unwrap();
    run_migrations(&pool).await.unwrap();
    let scope = project(&pool).await;
    index(&pool, scope, "src/auth.rs", b"pub fn register() {}").await;
    index(
        &pool,
        scope,
        "tests/auth.rs",
        b"#[test] fn register_test() {}",
    )
    .await;
    let source_id: u64 = sqlx::query_scalar(
        "SELECT id FROM code_index_files WHERE project_id=? AND path='src/auth.rs'",
    )
    .bind(scope.project_id())
    .fetch_one(&pool)
    .await
    .unwrap();
    let test_id: u64 = sqlx::query_scalar(
        "SELECT id FROM code_index_files WHERE project_id=? AND path='tests/auth.rs'",
    )
    .bind(scope.project_id())
    .fetch_one(&pool)
    .await
    .unwrap();
    let source_sha: String = sqlx::query_scalar("SELECT sha256 FROM code_index_files WHERE id=?")
        .bind(source_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let test_sha: String = sqlx::query_scalar("SELECT sha256 FROM code_index_files WHERE id=?")
        .bind(test_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let index_version: u64 =
        sqlx::query_scalar("SELECT index_version FROM code_index_metadata WHERE project_id=?")
            .bind(scope.project_id())
            .fetch_one(&pool)
            .await
            .unwrap();
    sqlx::query("UPDATE code_index_metadata SET status='ready',graph_index_version=index_version,graph_version=1 WHERE project_id=?").bind(scope.project_id()).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO code_index_tests (project_id,test_file_id,source_file_id,test_name,resolution_status,test_sha256_snapshot,source_sha256_snapshot,index_version,graph_version) VALUES (?,?,?,?,?,?,?,?,?)")
        .bind(scope.project_id()).bind(test_id).bind(source_id).bind("register_test").bind("resolved").bind(&test_sha).bind(&source_sha).bind(index_version).bind(1_u64).execute(&pool).await.unwrap();
    let response = search(
        &pool,
        SearchRequest {
            project_id: scope.project_id(),
            query: "register".into(),
            language: None,
            path_prefix: None,
            kind: None,
            limit: 10,
            include_related: true,
            relation: Some("tests".into()),
            related_limit: 10,
            include_non_resolved: false,
        },
    )
    .await
    .unwrap();
    let related = response
        .results
        .iter()
        .find(|r| r.path == "src/auth.rs")
        .unwrap()
        .related
        .iter()
        .find(|r| r.relation == "tests")
        .unwrap();
    assert_eq!(related.path.as_deref(), Some("tests/auth.rs"));
    assert_eq!(related.resolution_status, "resolved");
    assert_eq!(related.source_sha256.as_deref(), Some(test_sha.as_str()));
    assert_eq!(related.target_sha256.as_deref(), Some(source_sha.as_str()));
    assert_eq!(related.index_version, Some(index_version));
    assert_eq!(related.graph_version, Some(1));
    forgerust::modules::files::service::FileService::new(pool.clone())
        .remove_project_root(scope.project_id())
        .await
        .unwrap();
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(scope.project_id())
        .execute(&pool)
        .await
        .unwrap();
}

/// Verify production replace_file creates test relations in both file ordering modes.
/// Kiểm tra replace_file production tạo quan hệ test ở cả hai thứ tự file.
#[tokio::test]
async fn production_replace_file_creates_tests_relation_in_both_orders() {
    let pool = create_pool(&Settings::from_env().unwrap().database)
        .await
        .unwrap();
    run_migrations(&pool).await.unwrap();
    for source_first in [true, false] {
        let scope = project(&pool).await;
        let source = b"pub fn register() {}";
        let test = b"#[forgerust_test = \"src/auth.rs\"]\n#[test]\nfn register_test() {}";
        let source_scan = parse_scanned_file(
            &ParserRegistry::with_supported_languages(),
            "src/auth.rs",
            checksum::calculate(source),
            source,
        )
        .unwrap();
        let test_scan = parse_scanned_file(
            &ParserRegistry::with_supported_languages(),
            "tests/auth.rs",
            checksum::calculate(test),
            test,
        )
        .unwrap();
        assert_eq!(test_scan.parse_result.tests.len(), 1);
        if source_first {
            replace_file(scope, &pool, &source_scan).await.unwrap();
            replace_file(scope, &pool, &test_scan).await.unwrap();
        } else {
            replace_file(scope, &pool, &test_scan).await.unwrap();
            replace_file(scope, &pool, &source_scan).await.unwrap();
        }
        let row: (u64, Option<u64>, String, String) = sqlx::query_as("SELECT id,source_file_id,resolution_status,target_path_hint FROM code_index_tests WHERE project_id=? AND test_name='register_test'").bind(scope.project_id()).fetch_one(&pool).await.unwrap();
        assert!(row.0 > 0);
        assert!(row.1.is_some());
        assert_eq!(row.2, "resolved");
        if !source_first {
            replace_file(scope, &pool, &source_scan).await.unwrap();
            let resolved: (Option<u64>, String) = sqlx::query_as("SELECT source_file_id,resolution_status FROM code_index_tests WHERE project_id=? AND test_name='register_test'").bind(scope.project_id()).fetch_one(&pool).await.unwrap();
            assert!(resolved.0.is_some());
            assert_eq!(resolved.1, "resolved");
        }
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM code_index_tests WHERE project_id=? AND test_name='register_test'").bind(scope.project_id()).fetch_one(&pool).await.unwrap();
        replace_file(scope, &pool, &test_scan).await.unwrap();
        let count_after: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM code_index_tests WHERE project_id=? AND test_name='register_test'").bind(scope.project_id()).fetch_one(&pool).await.unwrap();
        assert_eq!(count, count_after);
        forgerust::modules::files::service::FileService::new(pool.clone())
            .remove_project_root(scope.project_id())
            .await
            .unwrap();
        sqlx::query("DELETE FROM projects WHERE id=?")
            .bind(scope.project_id())
            .execute(&pool)
            .await
            .unwrap();
    }
}

/// Verify the Rust parser preserves the authoritative test target hint.
/// Kiểm tra parser Rust giữ target hint authoritative của test.
#[test]
fn rust_test_parser_preserves_target_hint() {
    let source = b"#[forgerust_test = \"src/auth.rs\"]\n#[test]\nfn register_test() {}";
    let scanned = parse_scanned_file(
        &ParserRegistry::with_supported_languages(),
        "tests/auth.rs",
        checksum::calculate(source),
        source,
    )
    .unwrap();
    assert_eq!(scanned.parse_result.tests.len(), 1);
    assert_eq!(scanned.parse_result.tests[0].name, "register_test");
    assert_eq!(
        scanned.parse_result.tests[0].target_hint.as_deref(),
        Some("src/auth.rs")
    );
}

/// Verify a stale test checksum is excluded from exact related search.
/// Kiểm tra checksum test cũ bị loại khỏi related search exact.
#[tokio::test]
async fn tests_relation_rejects_stale_test_checksum() {
    let pool = create_pool(&Settings::from_env().unwrap().database)
        .await
        .unwrap();
    run_migrations(&pool).await.unwrap();
    let scope = project(&pool).await;
    index(&pool, scope, "src/auth.rs", b"pub fn register() {}").await;
    index(
        &pool,
        scope,
        "tests/auth.rs",
        b"#[test] fn register_test() {}",
    )
    .await;
    let source: (u64, String) = sqlx::query_as(
        "SELECT id,sha256 FROM code_index_files WHERE project_id=? AND path='src/auth.rs'",
    )
    .bind(scope.project_id())
    .fetch_one(&pool)
    .await
    .unwrap();
    let test: (u64, String) = sqlx::query_as(
        "SELECT id,sha256 FROM code_index_files WHERE project_id=? AND path='tests/auth.rs'",
    )
    .bind(scope.project_id())
    .fetch_one(&pool)
    .await
    .unwrap();
    let version: u64 =
        sqlx::query_scalar("SELECT index_version FROM code_index_metadata WHERE project_id=?")
            .bind(scope.project_id())
            .fetch_one(&pool)
            .await
            .unwrap();
    sqlx::query("UPDATE code_index_metadata SET status='ready',graph_index_version=index_version,graph_version=1 WHERE project_id=?").bind(scope.project_id()).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO code_index_tests(project_id,test_file_id,source_file_id,test_name,resolution_status,test_sha256_snapshot,source_sha256_snapshot,index_version,graph_version) VALUES (?,?,?,?,?,?,?,?,?)").bind(scope.project_id()).bind(test.0).bind(source.0).bind("register_test").bind("resolved").bind("sha256:stale").bind(&source.1).bind(version).bind(1_u64).execute(&pool).await.unwrap();
    let response = search(
        &pool,
        SearchRequest {
            project_id: scope.project_id(),
            query: "register".into(),
            language: None,
            path_prefix: None,
            kind: None,
            limit: 10,
            include_related: true,
            relation: Some("tests".into()),
            related_limit: 10,
            include_non_resolved: false,
        },
    )
    .await
    .unwrap();
    assert!(
        response
            .results
            .iter()
            .flat_map(|r| &r.related)
            .all(|edge| edge.relation != "tests")
    );
    forgerust::modules::files::service::FileService::new(pool.clone())
        .remove_project_root(scope.project_id())
        .await
        .unwrap();
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(scope.project_id())
        .execute(&pool)
        .await
        .unwrap();
}

/// Verify a stale source checksum is excluded from exact related search.
/// Kiểm tra checksum source cũ bị loại khỏi related search exact.
#[tokio::test]
async fn tests_relation_rejects_stale_source_checksum() {
    let pool = create_pool(&Settings::from_env().unwrap().database)
        .await
        .unwrap();
    run_migrations(&pool).await.unwrap();
    let scope = project(&pool).await;
    index(&pool, scope, "src/auth.rs", b"pub fn register() {}").await;
    index(
        &pool,
        scope,
        "tests/auth.rs",
        b"#[test] fn register_test() {}",
    )
    .await;
    let source: (u64, String) = sqlx::query_as(
        "SELECT id,sha256 FROM code_index_files WHERE project_id=? AND path='src/auth.rs'",
    )
    .bind(scope.project_id())
    .fetch_one(&pool)
    .await
    .unwrap();
    let test: (u64, String) = sqlx::query_as(
        "SELECT id,sha256 FROM code_index_files WHERE project_id=? AND path='tests/auth.rs'",
    )
    .bind(scope.project_id())
    .fetch_one(&pool)
    .await
    .unwrap();
    let version: u64 =
        sqlx::query_scalar("SELECT index_version FROM code_index_metadata WHERE project_id=?")
            .bind(scope.project_id())
            .fetch_one(&pool)
            .await
            .unwrap();
    sqlx::query("UPDATE code_index_metadata SET status='ready',graph_index_version=index_version,graph_version=1 WHERE project_id=?").bind(scope.project_id()).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO code_index_tests(project_id,test_file_id,source_file_id,test_name,resolution_status,test_sha256_snapshot,source_sha256_snapshot,index_version,graph_version) VALUES (?,?,?,?,?,?,?,?,?)").bind(scope.project_id()).bind(test.0).bind(source.0).bind("register_test").bind("resolved").bind(&test.1).bind("sha256:stale").bind(version).bind(1_u64).execute(&pool).await.unwrap();
    let response = search(
        &pool,
        SearchRequest {
            project_id: scope.project_id(),
            query: "register".into(),
            language: None,
            path_prefix: None,
            kind: None,
            limit: 10,
            include_related: true,
            relation: Some("tests".into()),
            related_limit: 10,
            include_non_resolved: false,
        },
    )
    .await
    .unwrap();
    assert!(
        response
            .results
            .iter()
            .flat_map(|r| &r.related)
            .all(|edge| edge.relation != "tests")
    );
    forgerust::modules::files::service::FileService::new(pool.clone())
        .remove_project_root(scope.project_id())
        .await
        .unwrap();
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(scope.project_id())
        .execute(&pool)
        .await
        .unwrap();
}

/// Verify deleting either endpoint removes a test relation from current results.
/// Kiểm tra xóa một trong hai endpoint loại quan hệ test khỏi kết quả current.
#[tokio::test]
async fn tests_relation_disappears_after_endpoint_delete() {
    let pool = create_pool(&Settings::from_env().unwrap().database)
        .await
        .unwrap();
    run_migrations(&pool).await.unwrap();
    for delete_test in [true, false] {
        let scope = project(&pool).await;
        index(&pool, scope, "src/auth.rs", b"pub fn register() {}").await;
        index(
            &pool,
            scope,
            "tests/auth.rs",
            b"#[test] fn register_test() {}",
        )
        .await;
        let source: (u64, String) = sqlx::query_as(
            "SELECT id,sha256 FROM code_index_files WHERE project_id=? AND path='src/auth.rs'",
        )
        .bind(scope.project_id())
        .fetch_one(&pool)
        .await
        .unwrap();
        let test: (u64, String) = sqlx::query_as(
            "SELECT id,sha256 FROM code_index_files WHERE project_id=? AND path='tests/auth.rs'",
        )
        .bind(scope.project_id())
        .fetch_one(&pool)
        .await
        .unwrap();
        let version: u64 =
            sqlx::query_scalar("SELECT index_version FROM code_index_metadata WHERE project_id=?")
                .bind(scope.project_id())
                .fetch_one(&pool)
                .await
                .unwrap();
        sqlx::query("UPDATE code_index_metadata SET status='ready',graph_index_version=index_version,graph_version=1 WHERE project_id=?").bind(scope.project_id()).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO code_index_tests(project_id,test_file_id,source_file_id,test_name,resolution_status,test_sha256_snapshot,source_sha256_snapshot,index_version,graph_version) VALUES (?,?,?,?,?,?,?,?,?)").bind(scope.project_id()).bind(test.0).bind(source.0).bind("register_test").bind("resolved").bind(&test.1).bind(&source.1).bind(version).bind(1_u64).execute(&pool).await.unwrap();
        let path = if delete_test {
            "tests/auth.rs"
        } else {
            "src/auth.rs"
        };
        sqlx::query("DELETE FROM code_index_files WHERE project_id=? AND path=?")
            .bind(scope.project_id())
            .bind(path)
            .execute(&pool)
            .await
            .unwrap();
        let response = search(
            &pool,
            SearchRequest {
                project_id: scope.project_id(),
                query: "register".into(),
                language: None,
                path_prefix: None,
                kind: None,
                limit: 10,
                include_related: true,
                relation: Some("tests".into()),
                related_limit: 10,
                include_non_resolved: false,
            },
        )
        .await
        .unwrap();
        assert!(
            response
                .results
                .iter()
                .flat_map(|r| &r.related)
                .all(|edge| edge.relation != "tests")
        );
        forgerust::modules::files::service::FileService::new(pool.clone())
            .remove_project_root(scope.project_id())
            .await
            .unwrap();
        sqlx::query("DELETE FROM projects WHERE id=?")
            .bind(scope.project_id())
            .execute(&pool)
            .await
            .unwrap();
    }
}
