//! Local MCP registry mutation boundary and `code_search` lifecycle tests.
//! Kiểm thử ranh giới mutation registry MCP local và vòng đời `code_search`.

#[path = "support/mcp_http.rs"]
mod support;

use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Output, Stdio},
    time::Duration,
};

use forgerust::modules::code_index::{
    file_scanner::parse_scanned_file, graph_reconciliation::reconcile_project,
    index_repository::replace_file, parser_registry::ParserRegistry, scope::CodeIndexScope,
};
use serde_json::{Value, json};
use support::{Fixture, Http, test_tmp_root};
use uuid::Uuid;

/// Ensure local tool commands are routed without the HTTP admin executor.
/// Đảm bảo lệnh tool local không đi qua HTTP admin executor.
#[test]
fn local_tools_are_not_routed_to_admin_executor() {
    let source = include_str!("../src/cli/commands/mcp.rs");
    let start = source.find("McpCommand::Tools { command }").unwrap();
    let end = source[start..].find("McpCommand::Project").unwrap() + start;
    let local = &source[start..end];
    assert!(local.contains("local_tools_execute(command).await"));
    assert!(!local.contains("admin_execute(McpCommand::Admin"));
}

/// Keep the remote admin executor token check intact.
/// Giữ nguyên kiểm tra token của executor admin từ xa.
#[test]
fn admin_boundary_still_requires_token() {
    let source = include_str!("../src/cli/commands/mcp.rs");
    assert!(source.contains("MCP admin token is required"));
}

/// Explain fresh versus replay UUIDs while retaining explicit mutation IDs on both CLI surfaces.
/// Giải thích UUID mới và replay, vẫn bắt buộc mutation ID tường minh ở cả hai giao diện CLI.
#[test]
fn lifecycle_help_preserves_explicit_mutation_ids() {
    for prefix in [vec!["mcp", "tools"], vec!["mcp", "admin", "tools"]] {
        let help = Command::new(env!("CARGO_BIN_EXE_forgerust"))
            .args(&prefix)
            .args(["publish", "--help"])
            .output()
            .unwrap();
        assert!(help.status.success());
        let text = String::from_utf8(help.stdout).unwrap();
        assert!(text.contains("Fresh UUID for each lifecycle step"));
        assert!(text.contains("exact retry"));
        let missing = Command::new(env!("CARGO_BIN_EXE_forgerust"))
            .args(&prefix)
            .args([
                "publish",
                "--name",
                "code_search",
                "--version",
                "1",
                "--expected-revision",
                "2",
            ])
            .output()
            .unwrap();
        assert_eq!(missing.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&missing.stderr).contains("--mutation-id"));
    }
}

/// Verify legacy registration, publish, enable, default stdio search and project isolation.
/// Xác minh register legacy, publish, enable, tìm stdio mặc định và cách ly project.
#[tokio::test]
async fn local_cli_code_search_lifecycle_and_stdio_execution() {
    let mut fixture = Fixture::isolated().await;
    initialize_legacy_registry(&fixture).await;

    // Without an active admin user, registration must fail cleanly via MCP CLI error prefix.
    let missing_actor = run_cli(
        &fixture,
        &[
            "mcp",
            "tools",
            "register-builtin",
            "--builtin",
            "code_search",
            "--yes",
        ],
    );
    assert!(!missing_actor.status.success());
    let stderr = String::from_utf8_lossy(&missing_actor.stderr);
    assert!(stderr.contains("MCP CLI command failed"), "stderr={stderr}");
    assert!(
        !stderr.contains("MCP admin command failed"),
        "stderr={stderr}"
    );
    assert!(
        !stderr.contains(&fixture.settings.database.url),
        "stderr leaked DATABASE_URL"
    );
    assert!(
        !stderr.contains(&fixture.settings.auth.jwt_secret),
        "stderr leaked AUTH_JWT_SECRET"
    );

    // Seed active admin actor and one legacy audit row (NULL digests) to verify legacy compatibility.
    let admin_id = fixture.user(true).await;
    sqlx::query(
        "INSERT INTO mcp_audit_events (mutation_id,actor_id,action,resource_type,resource_id,outcome,reason_code,registry_revision,correlation_id,previous_digest,event_digest) VALUES (?,?,'register','mcp_tool','legacy:1','committed','release',1,'legacy-seed',NULL,NULL)",
    )
    .bind(Uuid::new_v4().to_string())
    .bind(admin_id)
    .execute(&fixture.state.db)
    .await
    .unwrap();

    let rev_before: u64 =
        sqlx::query_scalar("SELECT revision FROM mcp_registry_head WHERE singleton=1")
            .fetch_one(&fixture.state.db)
            .await
            .unwrap();

    // 1. Register code_search builtin -> draft.
    let register = run_cli(
        &fixture,
        &[
            "mcp",
            "tools",
            "register-builtin",
            "--builtin",
            "code_search",
            "--yes",
        ],
    );
    assert!(
        register.status.success(),
        "register failed: {}",
        String::from_utf8_lossy(&register.stderr)
    );
    let reg_json: Value = serde_json::from_slice(&register.stdout).unwrap();
    assert_eq!(reg_json["name"], "code_search");
    assert_eq!(reg_json["version"], "1");
    assert_eq!(reg_json["status"], "draft");
    assert!(!String::from_utf8_lossy(&register.stderr).contains("MCP admin command failed"));
    let persisted: (String, String) = sqlx::query_as(
        "SELECT t.handler_key,c.capability FROM mcp_tools t JOIN mcp_tool_capabilities c ON c.tool_id=t.id WHERE t.name='code_search' AND t.version='1'",
    ).fetch_one(&fixture.state.db).await.unwrap();
    assert_eq!(persisted, ("code_search".into(), "CodeSearch".into()));
    let rev_after_register = reg_json["revision"].as_u64().unwrap();
    assert_eq!(rev_after_register, rev_before + 1);

    let audit_after_register: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mcp_audit_events")
        .fetch_one(&fixture.state.db)
        .await
        .unwrap();
    let policy_count_after_register: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM mcp_tool_policies p JOIN mcp_tools t ON t.id=p.tool_id WHERE t.name='code_search'",
    )
    .fetch_one(&fixture.state.db)
    .await
    .unwrap();
    assert_eq!(
        policy_count_after_register, 1,
        "register must seed only the default wildcard project policy for code_search"
    );

    // 2. Register again -> idempotent, no revision or audit bump.
    let register_again = run_cli(
        &fixture,
        &[
            "mcp",
            "tools",
            "register-builtin",
            "--builtin",
            "code_search",
            "--yes",
        ],
    );
    assert!(
        register_again.status.success(),
        "idempotent register failed: {}",
        String::from_utf8_lossy(&register_again.stderr)
    );
    let reg_again_json: Value = serde_json::from_slice(&register_again.stdout).unwrap();
    assert_eq!(reg_again_json["idempotent"], true);
    assert_eq!(reg_again_json["status"], "draft");
    let rev_check: u64 =
        sqlx::query_scalar("SELECT revision FROM mcp_registry_head WHERE singleton=1")
            .fetch_one(&fixture.state.db)
            .await
            .unwrap();
    assert_eq!(rev_check, rev_after_register);
    let audit_check: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mcp_audit_events")
        .fetch_one(&fixture.state.db)
        .await
        .unwrap();
    assert_eq!(audit_check, audit_after_register);

    // 3. Stale revision on publish -> conflict, revision unchanged.
    let stale_publish = run_cli(
        &fixture,
        &[
            "mcp",
            "tools",
            "publish",
            "--name",
            "code_search",
            "--version",
            "1",
            "--expected-revision",
            &rev_before.to_string(),
            "--mutation-id",
            &Uuid::new_v4().to_string(),
            "--reason-code",
            "release",
        ],
    );
    assert!(!stale_publish.status.success());
    let stale_err = String::from_utf8_lossy(&stale_publish.stderr);
    assert!(
        stale_err.contains("registry_revision_conflict"),
        "stderr={stale_err}"
    );

    // 4. Publish with exact revision and mutation ID.
    let publish_mutation_id = Uuid::new_v4().to_string();
    let publish = run_cli(
        &fixture,
        &[
            "mcp",
            "tools",
            "publish",
            "--name",
            "code_search",
            "--version",
            "1",
            "--expected-revision",
            &rev_after_register.to_string(),
            "--mutation-id",
            &publish_mutation_id,
            "--reason-code",
            "release",
        ],
    );
    assert!(
        publish.status.success(),
        "publish failed: {}",
        String::from_utf8_lossy(&publish.stderr)
    );
    let pub_json: Value = serde_json::from_slice(&publish.stdout).unwrap();
    assert_eq!(pub_json["name"], "code_search");
    assert_eq!(pub_json["version"], "1");
    assert_eq!(pub_json["mutation_id"], publish_mutation_id);
    assert_eq!(pub_json["status"], "published");
    let rev_after_publish = pub_json["revision"].as_u64().unwrap();
    assert_eq!(rev_after_publish, rev_after_register + 1);

    // Replay same publish mutation ID + payload -> returns same receipt, no revision bump.
    let publish_replay = run_cli(
        &fixture,
        &[
            "mcp",
            "tools",
            "publish",
            "--name",
            "code_search",
            "--version",
            "1",
            "--expected-revision",
            &rev_after_register.to_string(),
            "--mutation-id",
            &publish_mutation_id,
            "--reason-code",
            "release",
        ],
    );
    assert!(
        publish_replay.status.success(),
        "publish replay failed: {}",
        String::from_utf8_lossy(&publish_replay.stderr)
    );
    let pub_replay_json: Value = serde_json::from_slice(&publish_replay.stdout).unwrap();
    assert_eq!(pub_replay_json["revision"], rev_after_publish);

    // Same mutation ID with different payload -> mutation_id_conflict.
    let publish_conflict = run_cli(
        &fixture,
        &[
            "mcp",
            "tools",
            "enable",
            "--name",
            "code_search",
            "--version",
            "1",
            "--expected-revision",
            &rev_after_publish.to_string(),
            "--mutation-id",
            &publish_mutation_id,
            "--reason-code",
            "release",
        ],
    );
    assert!(!publish_conflict.status.success());
    assert!(String::from_utf8_lossy(&publish_conflict.stderr).contains("mutation_id_conflict"));

    // 5. Enable code_search with fresh revision and mutation ID.
    let enable_mutation_id = Uuid::new_v4().to_string();
    let enable_args = [
        "mcp",
        "tools",
        "enable",
        "--name",
        "code_search",
        "--version",
        "1",
        "--expected-revision",
        &rev_after_publish.to_string(),
        "--mutation-id",
        &enable_mutation_id,
        "--reason-code",
        "release",
    ];
    let enable = run_cli(&fixture, &enable_args);
    assert!(
        enable.status.success(),
        "enable failed: {}",
        String::from_utf8_lossy(&enable.stderr)
    );
    let enable_json: Value = serde_json::from_slice(&enable.stdout).unwrap();
    assert_eq!(enable_json["status"], "enabled");
    let rev_after_enable = enable_json["revision"].as_u64().unwrap();
    assert_eq!(rev_after_enable, rev_after_publish + 1);
    let before_replay = registry_counts(&fixture).await;
    let replay = run_cli(&fixture, &enable_args);
    assert!(replay.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&replay.stdout).unwrap(),
        enable_json
    );
    assert_eq!(registry_counts(&fixture).await, before_replay);

    // 6. Reload/restart registry and audit verification must succeed after legacy + chained events.
    fixture
        .state
        .mcp_http
        .sync_persistent(&fixture.state.db)
        .await
        .expect("registry projection must reload cleanly after code_search lifecycle");
    fixture
        .state
        .mcp_http
        .check_persistent(&fixture.state.db)
        .await
        .expect("audit integrity must remain valid after legacy + chained events");

    // 7. Create projects A and B, index distinct Rust symbols via production path.
    let root_a = test_tmp_root("mcp-code-search-a");
    let root_b = test_tmp_root("mcp-code-search-b");
    let project_a = fixture.project(&root_a).await;
    let project_b = fixture.project(&root_b).await;
    for (id, root, name) in [
        (project_a, &root_a, "search-a"),
        (project_b, &root_b, "search-b"),
    ] {
        let metadata = json!({"id":id,"name":name,"slug":name,"root_path":root.to_string_lossy(),"git_repository_url":null,"description":null,"language":"rust"});
        fixture
            .state
            .files
            .write_file(
                id,
                ".forgerust/project.json",
                serde_json::to_string(&metadata).unwrap().as_bytes(),
                None,
            )
            .await
            .unwrap();
    }

    index_rust_file(
        &fixture,
        project_a,
        "src/auth_register.rs",
        "pub fn register_account_alpha(name: &str) -> bool { !name.is_empty() }\n",
    )
    .await;
    index_rust_file(
        &fixture,
        project_b,
        "src/billing_beta.rs",
        "pub fn register_invoice_beta(amount: u64) -> u64 { amount }\n",
    )
    .await;

    // Wildcard project policy makes CodeSearch immediately available after legacy enable.
    // Policy project wildcard cho phép dùng CodeSearch ngay sau enable legacy.
    let global_list = spawn_stdio(
        &fixture,
        None,
        &[
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
        ],
    );
    assert!(
        !tool_names(&global_list[1]).contains(&"code_search"),
        "global session must not see code_search"
    );

    // A fresh HTTP process projection must never expose the stdio-only handler.
    // Projection HTTP mới không được expose handler chỉ dành cho stdio.
    let fresh = forgerust::app_state::AppState::new(
        fixture.state.db.clone(),
        fixture.settings.auth.clone(),
    );
    fresh
        .mcp_http
        .initialize_persistent(&fresh.db)
        .await
        .unwrap();
    fresh.mcp_http.check_persistent(&fresh.db).await.unwrap();
    let token = fixture.token(admin_id, false);
    let http = Http::serve(fresh).await;
    for project in [None, Some(project_a), Some(project_b)] {
        let session = http.open(&token, project).await;
        assert_eq!(http.init(&token, &session).await, rev_after_enable);
        let (_, list) = http.rpc(&token, &session, "tools/list", json!({})).await;
        assert!(!tool_names(&list).contains(&"code_search"));
        let (_, call) = http
            .tool(&token, &session, "code_search", json!({"query":"register"}))
            .await;
        assert_eq!(call["error"]["message"], "tool_not_allowed");
    }
    let (verified_status, verified) = http
        .json(
            axum::http::Method::GET,
            "/api/mcp/admin/v1/audit/verify",
            Some(&token),
            Value::Null,
        )
        .await;
    assert_eq!(verified_status, axum::http::StatusCode::OK, "{verified}");
    assert_eq!(
        verified["events"].as_i64().unwrap(),
        registry_counts(&fixture).await[5]
    );

    // 9. Call tools/list and tools/call code_search on project A, plus negative guards.
    let a_exchange = spawn_stdio(
        &fixture,
        Some(project_a),
        &[
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"code_search","arguments":{"query":"register","limit":10}}}),
            json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"code_search","arguments":{"project_id":project_b,"query":"register"}}}),
            json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"code_search","arguments":{"query":"register","limit":51}}}),
            json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"code_search","arguments":{"query":""}}}),
            json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"code_search","arguments":{"query":"register","relation":"arbitrary"}}}),
        ],
    );
    assert!(
        tool_names(&a_exchange[1]).contains(&"code_search"),
        "project A must see code_search without explicit exposure"
    );
    let search_content = &a_exchange[2]["result"]["structuredContent"];
    assert_eq!(search_content["project_id"], project_a);
    assert!(search_content["index_version"].as_u64().unwrap() > 0);
    let results = search_content["results"].as_array().unwrap();
    assert!(!results.is_empty(), "expected at least one code_search hit");
    for item in results {
        assert!(
            item["symbol_key"]
                .as_str()
                .is_some_and(|key| key.contains("register_account_alpha"))
        );
        assert!(item["score"].as_i64().unwrap() > 0);
        assert!(!item["matched_fields"].as_array().unwrap().is_empty());
        assert!(item["sha256"].as_str().unwrap().starts_with("sha256:"));
        assert!(item["index_version"].as_u64().unwrap() > 0);
        assert!(item.get("source").is_none() && item.get("content").is_none());
    }
    assert!(!a_exchange[2].to_string().contains("!name.is_empty()"));
    assert!(
        results
            .iter()
            .any(|item| item["path"] == "src/auth_register.rs"
                && item["name"] == "register_account_alpha"),
        "results={results:?}"
    );
    assert!(
        results
            .iter()
            .all(|item| item["path"] != "src/billing_beta.rs"),
        "project A leaked project B symbol"
    );
    assert_eq!(
        a_exchange[3]["error"]["message"],
        "project_context_mismatch"
    );
    assert_eq!(a_exchange[4]["error"]["message"], "invalid_request");
    assert_eq!(a_exchange[5]["error"]["message"], "invalid_request");
    assert_eq!(a_exchange[6]["error"]["message"], "invalid_request");

    // Project B also uses the default policy without explicit exposure, with isolated results.
    // Project B cũng dùng policy mặc định không cần expose, kết quả vẫn được cách ly.
    let b_exposed = spawn_stdio(
        &fixture,
        Some(project_b),
        &[
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"code_search","arguments":{"query":"register","limit":10}}}),
        ],
    );
    let b_content = &b_exposed[1]["result"]["structuredContent"];
    assert_eq!(b_content["project_id"], project_b);
    let b_results = b_content["results"].as_array().unwrap();
    assert!(b_results.iter().any(
        |item| item["path"] == "src/billing_beta.rs" && item["name"] == "register_invoice_beta"
    ));
    assert!(
        b_results
            .iter()
            .all(|item| item["path"] != "src/auth_register.rs"),
        "project B leaked project A symbol"
    );

    println!(
        "code_search_lifecycle_evidence schema={} project_a={} project_b={} rev_before={} rev_after_register={} rev_after_publish={} rev_after_enable={} project_a_results={} top_path={} top_symbol={} top_score={} index_version={} matched_fields={} sha256={} project_b_results={} audit_events={} http_visible=false",
        url::Url::parse(&fixture.settings.database.url)
            .unwrap()
            .path(),
        project_a,
        project_b,
        rev_before,
        rev_after_register,
        rev_after_publish,
        rev_after_enable,
        results.len(),
        results[0]["path"].as_str().unwrap_or(""),
        results[0]["name"].as_str().unwrap_or(""),
        results[0]["score"].as_i64().unwrap_or(0),
        search_content["index_version"].as_u64().unwrap_or(0),
        results[0]["matched_fields"],
        results[0]["sha256"],
        b_results.len(),
        verified["events"],
    );
    drop(http);
    for project in [project_a, project_b] {
        fixture
            .state
            .files
            .remove_project_root(project)
            .await
            .unwrap();
    }
    fixture.cleanup().await;
}

/// Verify the current builtin catalog and default CodeSearch exposure without an add command.
/// Kiểm tra catalog builtin hiện tại và exposure CodeSearch mặc định không cần lệnh add.
#[tokio::test]
async fn fresh_registry_code_search_is_default_project_tool() {
    let mut fixture = Fixture::isolated().await;
    fixture
        .state
        .mcp_http
        .initialize_persistent(&fixture.state.db)
        .await
        .unwrap();
    let seeded = registry_counts(&fixture).await;
    let names: Vec<String> = sqlx::query_scalar("SELECT name FROM mcp_tools ORDER BY name")
        .fetch_all(&fixture.state.db)
        .await
        .unwrap();
    assert_eq!(
        names,
        [
            "apply_patch",
            "cargo",
            "code_grep",
            "code_read",
            "code_search",
            "delete_file",
            "edit_begin",
            "edit_commit",
            "edit_diff",
            "edit_discard",
            "edit_file",
            "edit_review",
            "edit_status",
            "file_read",
            "git",
            "node",
            "npm",
            "session_read",
            "session_search",
            "skills_discover",
            "skills_discover_and_load",
            "skills_load",
            "write_file"
        ]
    );
    assert_eq!(seeded, [1, 23, 25, 30, 0, 0]);
    let policies: Vec<(String, Option<u64>, String, String, String)> = sqlx::query_as(
        "SELECT p.scope,p.project_id,p.principal_role,p.capability,p.effect FROM mcp_tool_policies p JOIN mcp_tools t ON t.id=p.tool_id WHERE t.name='code_search'",
    ).fetch_all(&fixture.state.db).await.unwrap();
    assert_eq!(
        policies,
        vec![(
            "project".into(),
            None,
            "admin".into(),
            "CodeSearch".into(),
            "allow".into()
        )]
    );
    fixture
        .state
        .mcp_http
        .initialize_persistent(&fixture.state.db)
        .await
        .unwrap();
    assert_eq!(
        registry_counts(&fixture).await,
        seeded,
        "bootstrap replay must not duplicate policy"
    );
    let a = stdio_project(&mut fixture, "mcp-default-a").await;
    let b = stdio_project(&mut fixture, "mcp-default-b").await;
    index_rust_file(
        &fixture,
        a,
        "src/alpha.rs",
        "pub fn alpha_register() -> bool { true }\n",
    )
    .await;
    index_rust_file(
        &fixture,
        b,
        "src/beta.rs",
        "pub fn beta_register() -> bool { true }\n",
    )
    .await;
    for (id, path, symbol) in [
        (a, "src/alpha.rs", "alpha_register"),
        (b, "src/beta.rs", "beta_register"),
    ] {
        let exchange = code_search_exchange(&fixture, Some(id));
        assert!(tool_names(&exchange[1]).contains(&"code_search"));
        let content = &exchange[2]["result"]["structuredContent"];
        assert_eq!(content["project_id"], id);
        let results = content["results"].as_array().unwrap();
        assert_eq!(
            results.len(),
            1,
            "default search must have a real indexed hit: {content}"
        );
        assert_eq!(results[0]["path"], path);
        assert_eq!(results[0]["name"], symbol);
        assert!(results[0]["score"].as_i64().unwrap() > 0);
        assert!(results[0]["index_version"].as_u64().unwrap() > 0);
        assert!(
            results[0]["sha256"]
                .as_str()
                .unwrap()
                .starts_with("sha256:")
        );
        assert_eq!(results[0]["start_line"], 1);
        assert_eq!(results[0]["end_line"], 1);
    }
    let global = code_search_exchange(&fixture, None);
    assert!(!tool_names(&global[1]).contains(&"code_search"));
    assert_eq!(global[2]["error"]["message"], "tool_not_allowed");
    let overridden = spawn_stdio(
        &fixture,
        Some(a),
        &[
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"code_search","arguments":{"project_id":b,"query":"register"}}}),
        ],
    );
    assert_eq!(
        overridden[1]["error"]["message"],
        "project_context_mismatch"
    );
    let actor = fixture.user(true).await;
    let token = fixture.token(actor, false);
    let http = Http::serve(fixture.state.clone()).await;
    for project in [None, Some(a), Some(b)] {
        let session = http.open(&token, project).await;
        http.init(&token, &session).await;
        let (_, list) = http.rpc(&token, &session, "tools/list", json!({})).await;
        assert!(!tool_names(&list).contains(&"code_search"));
        let (_, call) = http
            .tool(&token, &session, "code_search", json!({"query":"register"}))
            .await;
        assert_eq!(call["error"]["message"], "tool_not_allowed");
    }
    println!(
        "r3_default_evidence schema={} seeded=enabled wildcard_project_policies=1 global_policies=0 explicit_add=false project_a_hits=1 project_b_hits=1 global_call_denied=true override_denied=true http_hidden=true",
        url::Url::parse(&fixture.settings.database.url)
            .unwrap()
            .path()
    );
    drop(http);
    for project in [a, b] {
        fixture
            .state
            .files
            .remove_project_root(project)
            .await
            .unwrap();
    }
    fixture.cleanup().await;
}

/// Repair legacy published/enabled rows with durable receipts, rollback and deny protection.
/// Sửa bản ghi legacy published/enabled với receipt bền vững, rollback và bảo vệ deny.
#[tokio::test]
async fn enable_repairs_legacy_code_search_policy_without_overriding_deny() {
    let mut fixture = Fixture::isolated().await;
    initialize_legacy_registry(&fixture).await;
    fixture.user(true).await;
    // Advance the old catalog through a real mutation before registering CodeSearch.
    // Tăng revision catalog cũ qua mutation thật trước khi register CodeSearch.
    let preview = run_cli(
        &fixture,
        &[
            "mcp",
            "tools",
            "register-builtin",
            "--builtin",
            "skills_discover_preview",
            "--yes",
        ],
    );
    assert!(preview.status.success());
    assert_eq!(registry_counts(&fixture).await[0], 2);
    let registered = register_cli(&fixture);
    assert!(registered.status.success());
    assert_eq!(registry_counts(&fixture).await[0], 3);
    assert_eq!(code_search_wildcard_allows(&fixture).await, 1);
    let a = stdio_project(&mut fixture, "mcp-legacy-a").await;
    let b = stdio_project(&mut fixture, "mcp-legacy-b").await;
    sqlx::query("DELETE p FROM mcp_tool_policies p JOIN mcp_tools t ON t.id=p.tool_id WHERE t.name='code_search'")
        .execute(&fixture.state.db).await.unwrap();
    let published = transition_cli(&fixture, "publish", 3, Uuid::new_v4());
    assert!(published.status.success());
    let enable_id = Uuid::new_v4();
    let enabled = transition_cli(&fixture, "enable", 4, enable_id);
    assert!(
        enabled.status.success(),
        "{}",
        String::from_utf8_lossy(&enabled.stderr)
    );
    assert_eq!(code_search_wildcard_allows(&fixture).await, 1);
    assert!(tool_names(&code_search_exchange(&fixture, Some(a))[1]).contains(&"code_search"));
    // Reproduce an already-enabled legacy installation with no wildcard policy.
    // Tái hiện bản cũ đã enabled nhưng không có policy wildcard.
    sqlx::query("DELETE p FROM mcp_tool_policies p JOIN mcp_tools t ON t.id=p.tool_id WHERE t.name='code_search'")
        .execute(&fixture.state.db).await.unwrap();
    let before = registry_counts(&fixture).await;
    assert!(!tool_names(&code_search_exchange(&fixture, Some(a))[1]).contains(&"code_search"));
    let replay = transition_cli(&fixture, "enable", 4, enable_id);
    assert_eq!(replay.stdout, enabled.stdout);
    assert_eq!(
        registry_counts(&fixture).await,
        before,
        "exact replay must never silently repair policy"
    );
    let repair_id = Uuid::new_v4();
    sqlx::query("CREATE TRIGGER fixture_repair_audit_failure BEFORE INSERT ON mcp_audit_events FOR EACH ROW SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT='secret_sql_payload_must_not_escape'")
        .execute(&fixture.state.db).await.unwrap();
    let failed = transition_cli(&fixture, "enable", 5, repair_id);
    assert_cli_failure(&fixture, &failed, "database_constraint_or_storage");
    assert_eq!(
        registry_counts(&fixture).await,
        before,
        "failed audit must roll back policy repair too"
    );
    sqlx::query("DROP TRIGGER fixture_repair_audit_failure")
        .execute(&fixture.state.db)
        .await
        .unwrap();
    let repaired = transition_cli(&fixture, "enable", 5, repair_id);
    assert!(
        repaired.status.success(),
        "{}",
        String::from_utf8_lossy(&repaired.stderr)
    );
    assert_eq!(code_search_wildcard_allows(&fixture).await, 1);
    let after = registry_counts(&fixture).await;
    assert_eq!(
        after,
        [
            before[0] + 1,
            before[1],
            before[2],
            before[3] + 1,
            before[4] + 1,
            before[5] + 1
        ]
    );
    assert_eq!(
        transition_cli(&fixture, "enable", 5, repair_id).stdout,
        repaired.stdout
    );
    assert_eq!(registry_counts(&fixture).await, after);
    // An exact project deny survives repair and only blocks its own bound context.
    // Deny project cụ thể còn nguyên sau repair và chỉ chặn context đã bind tương ứng.
    let tool: u64 = sqlx::query_scalar("SELECT id FROM mcp_tools WHERE name='code_search'")
        .fetch_one(&fixture.state.db)
        .await
        .unwrap();
    sqlx::query("INSERT INTO mcp_tool_policies (tool_id,scope,project_id,principal_role,capability,effect) VALUES (?,'project',?,'admin','CodeSearch','deny')")
        .bind(tool).bind(a).execute(&fixture.state.db).await.unwrap();
    assert!(
        transition_cli(&fixture, "enable", 6, Uuid::new_v4())
            .status
            .success()
    );
    let denied_a = code_search_exchange(&fixture, Some(a));
    assert!(!tool_names(&denied_a[1]).contains(&"code_search"));
    assert_eq!(denied_a[2]["error"]["message"], "tool_not_allowed");
    assert!(tool_names(&code_search_exchange(&fixture, Some(b))[1]).contains(&"code_search"));
    // A wildcard deny prevents automatic allow repair even when exact project allow exists.
    // Deny wildcard ngăn sửa allow tự động kể cả khi có allow project cụ thể.
    sqlx::query("DELETE FROM mcp_tool_policies WHERE tool_id=?")
        .bind(tool)
        .execute(&fixture.state.db)
        .await
        .unwrap();
    sqlx::query("INSERT INTO mcp_tool_policies (tool_id,scope,project_id,principal_role,capability,effect) VALUES (?,'project',NULL,'admin','CodeSearch','deny'),(?,'project',?,'admin','CodeSearch','allow')")
        .bind(tool).bind(tool).bind(b).execute(&fixture.state.db).await.unwrap();
    assert!(
        transition_cli(&fixture, "enable", 7, Uuid::new_v4())
            .status
            .success()
    );
    assert_eq!(code_search_wildcard_allows(&fixture).await, 0);
    for project in [a, b] {
        let denied = code_search_exchange(&fixture, Some(project));
        assert!(!tool_names(&denied[1]).contains(&"code_search"));
        assert_eq!(denied[2]["error"]["message"], "tool_not_allowed");
    }
    let fresh = forgerust::app_state::AppState::new(
        fixture.state.db.clone(),
        fixture.settings.auth.clone(),
    );
    fresh
        .mcp_http
        .initialize_persistent(&fresh.db)
        .await
        .unwrap();
    fresh.mcp_http.check_persistent(&fresh.db).await.unwrap();
    println!(
        "r3_repair_evidence schema={} existing_revision_register=true published_repair=true enabled_repair=true audit_failure_rollback=true exact_replay_no_writes=true exact_project_deny=true wildcard_deny=true final_revision=8 audit_restart=true",
        url::Url::parse(&fixture.settings.database.url)
            .unwrap()
            .path()
    );
    for project in [a, b] {
        fixture
            .state
            .files
            .remove_project_root(project)
            .await
            .unwrap();
    }
    fixture.cleanup().await;
}

/// Register a confined stdio fixture project and write metadata through FileService.
/// Đăng ký project fixture stdio giới hạn root và ghi metadata qua FileService.
async fn stdio_project(fixture: &mut Fixture, name: &str) -> u64 {
    let root = test_tmp_root(name);
    let id = fixture.project(&root).await;
    let metadata = json!({"id":id,"name":name,"slug":name,"root_path":root.to_string_lossy(),"git_repository_url":null,"description":null,"language":"rust"});
    fixture
        .state
        .files
        .write_file(
            id,
            ".forgerust/project.json",
            serde_json::to_string(&metadata).unwrap().as_bytes(),
            None,
        )
        .await
        .unwrap();
    id
}

/// Exchange list/call frames on a real stdio process to test both visibility and admission.
/// Trao đổi frame list/call trên tiến trình stdio thật để kiểm tra hiển thị và quyền gọi.
fn code_search_exchange(fixture: &Fixture, project: Option<u64>) -> Vec<Value> {
    spawn_stdio(
        fixture,
        project,
        &[
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"code_search","arguments":{"query":"register"}}}),
        ],
    )
}

/// Run a lifecycle transition with explicit UUID and revision on the real CLI.
/// Chạy transition lifecycle với UUID và revision tường minh trên CLI thật.
fn transition_cli(fixture: &Fixture, action: &str, revision: u64, id: Uuid) -> Output {
    run_cli(
        fixture,
        &[
            "mcp",
            "tools",
            action,
            "--name",
            "code_search",
            "--version",
            "1",
            "--expected-revision",
            &revision.to_string(),
            "--mutation-id",
            &id.to_string(),
            "--reason-code",
            "maintenance",
        ],
    )
}

/// Count active wildcard CodeSearch allows without counting project overrides or global rows.
/// Đếm allow CodeSearch wildcard active, không tính override project hoặc bản ghi global.
async fn code_search_wildcard_allows(fixture: &Fixture) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM mcp_tool_policies p JOIN mcp_tools t ON t.id=p.tool_id WHERE t.name='code_search' AND p.scope='project' AND p.project_id IS NULL AND p.principal_role='admin' AND p.capability='CodeSearch' AND p.effect='allow' AND p.status='active'")
        .fetch_one(&fixture.state.db).await.unwrap()
}

/// Verify registry loader rejects more than 5 persisted tools (overflow guard).
/// Xác minh loader registry từ chối khi có hơn 5 tool đã lưu (bảo vệ overflow).
#[tokio::test]
async fn registry_loader_rejects_catalog_overflow() {
    let fixture = Fixture::isolated().await;
    fixture
        .state
        .mcp_http
        .initialize_persistent(&fixture.state.db)
        .await
        .unwrap();
    for (name, handler) in [
        ("skills_discover_preview", "skills_discover"),
        ("overflow_extra", "skills_discover"),
    ] {
        sqlx::query(
            "INSERT INTO mcp_tools (name,version,description,input_schema,schema_hash,handler,handler_key,status) VALUES (?,'1','overflow','{}',?,'skills_discover',?,'draft')",
        )
        .bind(name)
        .bind("sha256:0000000000000000000000000000000000000000000000000000000000000000")
        .bind(handler)
        .execute(&fixture.state.db)
        .await
        .unwrap();
    }
    let result = fixture
        .state
        .mcp_http
        .sync_persistent(&fixture.state.db)
        .await;
    assert!(result.is_err(), "expected overflow beyond 5 tools to fail");
    fixture.cleanup().await;
}

/// Keep local lifecycle failures bounded and preserve registry state on rejected transitions.
/// Giữ lỗi lifecycle local trong nhóm giới hạn và bảo toàn registry khi transition bị từ chối.
#[tokio::test]
async fn local_cli_reports_failure_categories_without_partial_commit() {
    let mut fixture = Fixture::isolated().await;
    initialize_legacy_registry(&fixture).await;

    let missing_actor = run_cli(
        &fixture,
        &[
            "mcp",
            "tools",
            "register-builtin",
            "--builtin",
            "code_search",
            "--yes",
        ],
    );
    assert!(!missing_actor.status.success());
    assert!(String::from_utf8_lossy(&missing_actor.stderr).contains("actor_missing"));

    fixture.user(true).await;
    let registered = run_cli(
        &fixture,
        &[
            "mcp",
            "tools",
            "register-builtin",
            "--builtin",
            "code_search",
            "--yes",
        ],
    );
    assert!(registered.status.success());
    let before: u64 =
        sqlx::query_scalar("SELECT revision FROM mcp_registry_head WHERE singleton=1")
            .fetch_one(&fixture.state.db)
            .await
            .unwrap();
    let invalid = run_cli(
        &fixture,
        &[
            "mcp",
            "tools",
            "enable",
            "--name",
            "code_search",
            "--version",
            "1",
            "--expected-revision",
            &before.to_string(),
            "--mutation-id",
            &Uuid::new_v4().to_string(),
            "--reason-code",
            "release",
        ],
    );
    assert!(!invalid.status.success());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("invalid_transition"));
    let after: u64 = sqlx::query_scalar("SELECT revision FROM mcp_registry_head WHERE singleton=1")
        .fetch_one(&fixture.state.db)
        .await
        .unwrap();
    assert_eq!(
        after, before,
        "rejected transition must not publish a revision"
    );
    let status: String =
        sqlx::query_scalar("SELECT status FROM mcp_tools WHERE name='code_search'")
            .fetch_one(&fixture.state.db)
            .await
            .unwrap();
    assert_eq!(status, "draft");

    sqlx::query("DELETE FROM mcp_registry_head WHERE singleton=1")
        .execute(&fixture.state.db)
        .await
        .unwrap();
    sqlx::query("DELETE FROM mcp_tools WHERE name='code_search' AND version='1'")
        .execute(&fixture.state.db)
        .await
        .unwrap();
    let missing_head = run_cli(
        &fixture,
        &[
            "mcp",
            "tools",
            "register-builtin",
            "--builtin",
            "code_search",
            "--yes",
        ],
    );
    assert!(!missing_head.status.success());
    assert!(String::from_utf8_lossy(&missing_head.stderr).contains("registry_head_missing"));
    let missing_list = run_cli(&fixture, &["mcp", "tools", "list", "--json"]);
    assert_cli_failure(&fixture, &missing_list, "registry_head_missing");
    fixture.cleanup().await;
}

/// Preserve reason-code payloads, exact replay receipts, and mutation-id conflict guidance.
/// Bảo toàn reason-code, receipt replay chính xác và hướng dẫn lỗi mutation-id conflict.
#[tokio::test]
async fn local_cli_reason_code_and_mutation_id_contract() {
    let mut fixture = Fixture::isolated().await;
    initialize_legacy_registry(&fixture).await;
    fixture.user(true).await;

    let register = register_cli(&fixture);
    assert!(
        register.status.success(),
        "{}",
        String::from_utf8_lossy(&register.stderr)
    );
    let register_receipt: Value = serde_json::from_slice(&register.stdout).unwrap();
    let register_id = register_receipt["mutation_id"].as_str().unwrap().to_owned();
    let revision = register_receipt["revision"].as_u64().unwrap();

    let list = run_cli(&fixture, &["mcp", "tools", "list", "--json"]);
    assert!(
        list.status.success(),
        "{}",
        String::from_utf8_lossy(&list.stderr)
    );
    let list_json: Value = serde_json::from_slice(&list.stdout).unwrap();
    assert_eq!(list_json["revision"], revision);
    assert_eq!(list_json["transport"], "local");
    assert!(
        list_json["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["name"] == "code_search"
                && tool["status"] == "draft"
                && tool["handler"] == "code_search")
    );
    let text_list = run_cli(&fixture, &["mcp", "tools", "list"]);
    assert!(text_list.status.success());
    let text = String::from_utf8(text_list.stdout).unwrap();
    assert!(
        text.lines()
            .any(|line| line == format!("registry revision={revision}"))
    );
    assert!(
        text.lines()
            .any(|line| line == "code_search@1 code_search draft")
    );

    let registered = registry_counts(&fixture).await;
    let reused_register_id = run_cli(
        &fixture,
        &[
            "mcp",
            "tools",
            "publish",
            "--name",
            "code_search",
            "--version",
            "1",
            "--expected-revision",
            &revision.to_string(),
            "--mutation-id",
            &register_id,
            "--reason-code",
            "release",
        ],
    );
    assert_cli_failure(&fixture, &reused_register_id, "mutation_id_conflict");
    assert!(String::from_utf8_lossy(&reused_register_id.stderr).contains("exact same arguments"));
    assert_eq!(registry_counts(&fixture).await, registered);
    let unchanged: String =
        sqlx::query_scalar("SELECT status FROM mcp_tools WHERE name='code_search' AND version='1'")
            .fetch_one(&fixture.state.db)
            .await
            .unwrap();
    assert_eq!(unchanged, "draft");

    let publish_id = Uuid::new_v4().to_string();
    let publish_args = [
        "mcp",
        "tools",
        "publish",
        "--name",
        "code_search",
        "--version",
        "1",
        "--expected-revision",
        &revision.to_string(),
        "--mutation-id",
        &publish_id,
        "--reason-code",
        "maintenance",
    ];
    let publish = run_cli(&fixture, &publish_args);
    assert!(
        publish.status.success(),
        "{}",
        String::from_utf8_lossy(&publish.stderr)
    );
    let receipt: Value = serde_json::from_slice(&publish.stdout).unwrap();
    assert_eq!(receipt["revision"], revision + 1);
    let reason: String = sqlx::query_scalar(
        "SELECT reason_code FROM mcp_audit_events WHERE mutation_id=? AND outcome='committed'",
    )
    .bind(&publish_id)
    .fetch_one(&fixture.state.db)
    .await
    .unwrap();
    assert_eq!(reason, "maintenance");

    let committed = registry_counts(&fixture).await;
    let replay = run_cli(&fixture, &publish_args);
    assert!(
        replay.status.success(),
        "{}",
        String::from_utf8_lossy(&replay.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&replay.stdout).unwrap(),
        receipt
    );
    assert_eq!(registry_counts(&fixture).await, committed);

    let changed_reason_args = [
        "mcp",
        "tools",
        "publish",
        "--name",
        "code_search",
        "--version",
        "1",
        "--expected-revision",
        &revision.to_string(),
        "--mutation-id",
        &publish_id,
        "--reason-code",
        "release",
    ];
    let changed_reason = run_cli(&fixture, &changed_reason_args);
    assert_cli_failure(&fixture, &changed_reason, "mutation_id_conflict");
    let changed_stderr = String::from_utf8_lossy(&changed_reason.stderr);
    assert!(changed_stderr.contains("mutation_id_conflict"));
    assert!(changed_stderr.contains("new UUID for each lifecycle step"));
    assert!(!changed_stderr.contains(&fixture.settings.database.url));
    assert!(!changed_stderr.contains(&fixture.settings.auth.jwt_secret));
    assert_eq!(registry_counts(&fixture).await, committed);

    let reused = [
        "mcp",
        "tools",
        "publish",
        "--name",
        "code_search",
        "--version",
        "1",
        "--expected-revision",
        &revision.to_string(),
        "--mutation-id",
        &register_id,
        "--reason-code",
        "release",
    ];
    let reused_output = run_cli(&fixture, &reused);
    assert_cli_failure(&fixture, &reused_output, "mutation_id_conflict");
    let reused_stderr = String::from_utf8_lossy(&reused_output.stderr);
    assert!(reused_stderr.contains("mutation_id_conflict"));
    assert!(reused_stderr.contains("new UUID"));
    let status: String =
        sqlx::query_scalar("SELECT status FROM mcp_tools WHERE name='code_search' AND version='1'")
            .fetch_one(&fixture.state.db)
            .await
            .unwrap();
    assert_eq!(status, "published");
    let current: u64 =
        sqlx::query_scalar("SELECT revision FROM mcp_registry_head WHERE singleton=1")
            .fetch_one(&fixture.state.db)
            .await
            .unwrap();
    assert_eq!(current, revision + 1);
    let stale = run_cli(
        &fixture,
        &[
            "mcp",
            "tools",
            "enable",
            "--name",
            "code_search",
            "--version",
            "1",
            "--expected-revision",
            &revision.to_string(),
            "--mutation-id",
            &Uuid::new_v4().to_string(),
        ],
    );
    assert_cli_failure(&fixture, &stale, "registry_revision_conflict");
    assert!(String::from_utf8_lossy(&stale.stderr).contains("mcp tools list"));
    let counts = registry_counts(&fixture).await;
    assert_eq!(counts[..5], committed[..5]);
    assert_eq!(
        counts[5],
        committed[5] + 1,
        "only a rejected audit may be appended"
    );
    println!(
        "r3_cli_evidence schema={} revision_register={revision} revision_publish={current} reason=maintenance exact_replay=true changed_reason_conflict=true register_uuid_reuse_rejected=true list_json_text_revision=true stale_revision_hint=true",
        url::Url::parse(&fixture.settings.database.url)
            .unwrap()
            .path()
    );
    fixture.cleanup().await;
}

/// Preserve the default and explicit reasons across CLI/HTTP replay without weakening two-admin approval.
/// Giữ reason mặc định và tường minh qua replay CLI/HTTP, không nới lỏng duyệt hai Admin.
#[tokio::test]
async fn local_cli_reasons_match_http_payloads_and_approved_disable() {
    use axum::http::{Method, StatusCode};
    let mut fixture = Fixture::isolated().await;
    initialize_legacy_registry(&fixture).await;
    let actor = fixture.user(true).await;
    let approver = fixture.user(true).await;
    let token = fixture.token(actor, false);
    let approving_token = fixture.token(approver, false);
    let http = Http::serve(fixture.state.clone()).await;
    assert!(register_cli(&fixture).status.success());
    let publish_id = Uuid::new_v4().to_string();
    let publish = run_cli(
        &fixture,
        &[
            "mcp",
            "tools",
            "publish",
            "--name",
            "code_search",
            "--version",
            "1",
            "--expected-revision",
            "2",
            "--mutation-id",
            &publish_id,
        ],
    );
    assert!(
        publish.status.success(),
        "{}",
        String::from_utf8_lossy(&publish.stderr)
    );
    let publish_receipt: Value = serde_json::from_slice(&publish.stdout).unwrap();
    let publish_body =
        json!({"expected_revision":2,"mutation_id":publish_id,"reason_code":"maintenance"});
    let publish_route = "/api/mcp/admin/tools/code_search/1/publish";
    let replay = http
        .json(
            Method::POST,
            publish_route,
            Some(&token),
            publish_body.clone(),
        )
        .await;
    assert_eq!(replay.0, StatusCode::OK, "{replay:?}");
    assert_eq!(replay.1["receipt"], publish_receipt);
    let mut different = publish_body;
    different["reason_code"] = json!("release");
    let conflict = http
        .json(Method::POST, publish_route, Some(&token), different)
        .await;
    assert_eq!(conflict.0, StatusCode::CONFLICT);
    assert_eq!(conflict.1["error"], "mutation_id_conflict");
    assert!(
        conflict
            .1
            .as_object()
            .unwrap()
            .keys()
            .all(|key| matches!(key.as_str(), "error" | "request_id"))
    );
    assert!(Uuid::parse_str(conflict.1["request_id"].as_str().unwrap()).is_ok());

    let enable_id = Uuid::new_v4().to_string();
    let enabled = http
        .json(
            Method::POST,
            "/api/mcp/admin/tools/code_search/1/enable",
            Some(&token),
            json!({"expected_revision":3,"mutation_id":enable_id,"reason_code":"validation"}),
        )
        .await;
    assert_eq!(enabled.0, StatusCode::OK, "{enabled:?}");
    let before_replay = registry_counts(&fixture).await;
    let enable_replay = run_cli(
        &fixture,
        &[
            "mcp",
            "tools",
            "enable",
            "--name",
            "code_search",
            "--version",
            "1",
            "--expected-revision",
            "3",
            "--mutation-id",
            &enable_id,
            "--reason-code",
            "validation",
        ],
    );
    assert!(
        enable_replay.status.success(),
        "{}",
        String::from_utf8_lossy(&enable_replay.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&enable_replay.stdout).unwrap(),
        enabled.1["receipt"]
    );
    assert_eq!(registry_counts(&fixture).await, before_replay);

    for (operation, revision) in [("drain", 4), ("disable", 5)] {
        let id = Uuid::new_v4().to_string();
        let body =
            json!({"expected_revision":revision,"mutation_id":id,"reason_code":"validation"});
        let route = format!("/api/mcp/admin/tools/code_search/1/{operation}");
        let asked = http
            .json(
                Method::POST,
                &format!("{route}/approval/request"),
                Some(&token),
                body.clone(),
            )
            .await;
        assert_eq!(asked.0, StatusCode::OK, "{asked:?}");
        let granted = http
            .json(
                Method::POST,
                &format!("{route}/approval/grant"),
                Some(&approving_token),
                body.clone(),
            )
            .await;
        assert_eq!(granted.0, StatusCode::OK, "{granted:?}");
        if operation == "disable" {
            let disabled = run_cli(
                &fixture,
                &[
                    "mcp",
                    "tools",
                    "disable",
                    "--name",
                    "code_search",
                    "--version",
                    "1",
                    "--expected-revision",
                    "5",
                    "--mutation-id",
                    &id,
                    "--reason-code",
                    "validation",
                ],
            );
            assert!(
                disabled.status.success(),
                "{}",
                String::from_utf8_lossy(&disabled.stderr)
            );
            let receipt: Value = serde_json::from_slice(&disabled.stdout).unwrap();
            assert_eq!(receipt["revision"], 6);
            assert_eq!(receipt["status"], "disabled");
            let replay = http.json(Method::POST, &route, Some(&token), body).await;
            assert_eq!(replay.0, StatusCode::OK, "{replay:?}");
            assert_eq!(replay.1["receipt"], receipt);
        } else {
            let drained = http.json(Method::POST, &route, Some(&token), body).await;
            assert_eq!(drained.0, StatusCode::OK, "{drained:?}");
        }
    }
    let reasons: Vec<(String,String)> = sqlx::query_as(
        "SELECT action,reason_code FROM mcp_audit_events WHERE outcome='committed' ORDER BY event_id",
    ).fetch_all(&fixture.state.db).await.unwrap();
    assert_eq!(
        reasons,
        vec![
            ("register".into(), "release".into()),
            ("publish".into(), "maintenance".into()),
            ("enable".into(), "validation".into()),
            ("drain".into(), "validation".into()),
            ("disable".into(), "validation".into())
        ]
    );
    let fresh = forgerust::app_state::AppState::new(
        fixture.state.db.clone(),
        fixture.settings.auth.clone(),
    );
    fresh
        .mcp_http
        .initialize_persistent(&fresh.db)
        .await
        .unwrap();
    fresh.mcp_http.check_persistent(&fresh.db).await.unwrap();
    println!(
        "r3_transport_evidence schema={} default_publish_reason=maintenance cli_to_http_replay=true http_to_cli_validation_replay=true http_conflict_redacted=true approved_cli_disable_reason=validation revision=6 audit_restart=true",
        url::Url::parse(&fixture.settings.database.url)
            .unwrap()
            .path()
    );
    drop(http);
    fixture.cleanup().await;
}

/// Roll back both early capability conflicts and late audit failures in the real CLI transaction.
/// Rollback cả lỗi capability sớm và lỗi audit muộn trong transaction CLI thật.
#[tokio::test]
async fn local_registration_rolls_back_all_durable_effects() {
    let mut fixture = Fixture::isolated().await;
    initialize_legacy_registry(&fixture).await;
    fixture.user(true).await;
    let before = registry_counts(&fixture).await;
    // A real unique constraint fails after inserting the manifest, before capabilities commit.
    // Constraint unique thật lỗi sau khi insert manifest, trước khi commit capability.
    sqlx::query("CREATE TRIGGER fixture_capability_conflict BEFORE INSERT ON mcp_tool_capabilities FOR EACH ROW INSERT INTO mcp_registry_head(singleton,revision) VALUES(1,1)")
        .execute(&fixture.state.db).await.unwrap();
    let conflict = register_cli(&fixture);
    assert_cli_failure(&fixture, &conflict, "database_unique_conflict");
    assert_eq!(registry_counts(&fixture).await, before);
    sqlx::query("DROP TRIGGER fixture_capability_conflict")
        .execute(&fixture.state.db)
        .await
        .unwrap();

    // Fail only after manifest/capability/receipt/head writes, testing the entire rollback boundary.
    // Chỉ lỗi sau các ghi manifest/capability/receipt/head để kiểm tra toàn bộ ranh giới rollback.
    sqlx::query("CREATE TRIGGER fixture_audit_failure BEFORE INSERT ON mcp_audit_events FOR EACH ROW SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT='secret_sql_payload_must_not_escape'")
        .execute(&fixture.state.db).await.unwrap();
    let audit_failure = register_cli(&fixture);
    assert_cli_failure(&fixture, &audit_failure, "database_constraint_or_storage");
    assert_eq!(registry_counts(&fixture).await, before);
    sqlx::query("DROP TRIGGER fixture_audit_failure")
        .execute(&fixture.state.db)
        .await
        .unwrap();
    let retry = register_cli(&fixture);
    assert!(
        retry.status.success(),
        "{}",
        String::from_utf8_lossy(&retry.stderr)
    );
    let committed = registry_counts(&fixture).await;
    assert_eq!(
        committed,
        [
            before[0] + 1,
            before[1] + 1,
            before[2] + 1,
            before[3] + 1,
            before[4] + 1,
            before[5] + 1
        ]
    );
    fixture
        .state
        .mcp_http
        .check_persistent(&fixture.state.db)
        .await
        .unwrap();
    println!(
        "rollback_evidence early_unique=true late_audit=true before={before:?} after_failures={before:?} retry={committed:?}"
    );
    fixture.cleanup().await;
}

/// Distinguish missing columns and incompatible decoded types without exposing SQL or credentials.
/// Phân biệt cột thiếu và kiểu decode không tương thích mà không lộ SQL hay thông tin xác thực.
#[tokio::test]
async fn local_cli_redacts_schema_and_decode_failures() {
    let mut fixture = Fixture::isolated().await;
    initialize_legacy_registry(&fixture).await;
    fixture.user(true).await;
    sqlx::query("ALTER TABLE mcp_tools RENAME COLUMN handler_key TO fixture_handler_key")
        .execute(&fixture.state.db)
        .await
        .unwrap();
    assert_cli_failure(&fixture, &register_cli(&fixture), "database_schema");
    sqlx::query("ALTER TABLE mcp_tools RENAME COLUMN fixture_handler_key TO handler_key")
        .execute(&fixture.state.db)
        .await
        .unwrap();
    sqlx::query("ALTER TABLE mcp_registry_head MODIFY revision VARCHAR(40) NOT NULL")
        .execute(&fixture.state.db)
        .await
        .unwrap();
    assert_cli_failure(&fixture, &register_cli(&fixture), "database_decode");
    fixture.cleanup().await;
}

/// Reject nullable audit rows inserted after a chained event and preserve the immutable legacy prefix.
/// Từ chối audit nullable xen sau event có digest và giữ nguyên prefix legacy bất biến.
#[tokio::test]
async fn audit_legacy_prefix_cannot_hide_a_later_null_row() {
    let mut fixture = Fixture::isolated().await;
    initialize_legacy_registry(&fixture).await;
    let actor = fixture.user(true).await;
    assert!(register_cli(&fixture).status.success());
    sqlx::query("INSERT INTO mcp_audit_events (mutation_id,actor_id,action,resource_type,resource_id,outcome,reason_code,registry_revision,correlation_id,previous_digest,event_digest) VALUES (?,?,'register','mcp_tool','legacy-after-chain','committed','release',2,'fixture',NULL,NULL)")
        .bind(Uuid::new_v4().to_string()).bind(actor).execute(&fixture.state.db).await.unwrap();
    let before = registry_counts(&fixture).await;
    assert!(
        fixture
            .state
            .mcp_http
            .check_persistent(&fixture.state.db)
            .await
            .is_err()
    );
    let fresh = forgerust::app_state::AppState::new(
        fixture.state.db.clone(),
        fixture.settings.auth.clone(),
    );
    assert!(
        fresh
            .mcp_http
            .initialize_persistent(&fresh.db)
            .await
            .is_err()
    );
    assert_cli_failure(&fixture, &register_cli(&fixture), "registry_unavailable");
    assert_eq!(registry_counts(&fixture).await, before);
    fixture.cleanup().await;
}

/// Simulate the pre-R3 bootstrap catalog before any lifecycle receipt or audit exists.
/// Mô phỏng catalog bootstrap trước R3 khi chưa có receipt lifecycle hay audit.
async fn initialize_legacy_registry(fixture: &Fixture) {
    fixture
        .state
        .mcp_http
        .initialize_persistent(&fixture.state.db)
        .await
        .unwrap();
    assert_eq!(registry_counts(fixture).await[4..], [0, 0]);
    // This disposable-only baseline models an old installation; no historical audit is rewritten.
    // Baseline chỉ trong schema dùng một lần mô phỏng bản cũ; không sửa audit lịch sử.
    sqlx::query("DELETE FROM mcp_tools WHERE name='code_search'")
        .execute(&fixture.state.db)
        .await
        .unwrap();
}

/// Capture all durable transaction effects without reading or exposing audit payloads.
/// Chụp mọi tác động transaction bền vững mà không đọc hay lộ payload audit.
async fn registry_counts(fixture: &Fixture) -> [i64; 6] {
    let row: (u64,i64,i64,i64,i64,i64) = sqlx::query_as(
        "SELECT revision,(SELECT COUNT(*) FROM mcp_tools),(SELECT COUNT(*) FROM mcp_tool_capabilities),(SELECT COUNT(*) FROM mcp_tool_policies),(SELECT COUNT(*) FROM mcp_registry_revisions),(SELECT COUNT(*) FROM mcp_audit_events) FROM mcp_registry_head WHERE singleton=1",
    ).fetch_one(&fixture.state.db).await.unwrap();
    [
        i64::try_from(row.0).unwrap(),
        row.1,
        row.2,
        row.3,
        row.4,
        row.5,
    ]
}

/// Register code search using the actual local CLI adapter and fixture environment.
/// Đăng ký code search qua adapter CLI local thật và môi trường fixture.
fn register_cli(fixture: &Fixture) -> Output {
    run_cli(
        fixture,
        &[
            "mcp",
            "tools",
            "register-builtin",
            "--builtin",
            "code_search",
            "--yes",
        ],
    )
}

/// Assert bounded CLI errors omit secrets, database identifiers, SQL and source payloads.
/// Kiểm tra lỗi CLI giới hạn không chứa bí mật, định danh database, SQL và payload source.
fn assert_cli_failure(fixture: &Fixture, output: &Output, category: &str) {
    assert_eq!(output.status.code(), Some(1));
    assert!(
        output.stdout.is_empty(),
        "failure must not return a committed receipt"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("MCP CLI command failed") && stderr.contains(category),
        "{stderr}"
    );
    for forbidden in [
        fixture.settings.database.url.as_str(),
        fixture.settings.auth.jwt_secret.as_str(),
        "secret_sql_payload_must_not_escape",
        "SELECT ",
        "INSERT ",
        "DATABASE_URL",
        "AUTH_JWT_SECRET",
        "MCP admin command failed",
        "password",
        "token",
    ] {
        assert!(
            !stderr.contains(forbidden),
            "unsafe diagnostic for {category}"
        );
    }
}

/// Write/read confined fixture source before parsing, indexing and publishing production evidence.
/// Ghi/đọc source fixture trong root trước khi parse, index và publish bằng chứng production.
async fn index_rust_file(fixture: &Fixture, project_id: u64, path: &str, source: &str) {
    fixture
        .state
        .files
        .write_file(project_id, path, source.as_bytes(), None)
        .await
        .unwrap();
    let file = fixture
        .state
        .files
        .read_file(project_id, path)
        .await
        .unwrap();
    let scope = CodeIndexScope::new(project_id).unwrap();
    let scanned = parse_scanned_file(
        &ParserRegistry::with_supported_languages(),
        path,
        file.checksum,
        &file.content,
    )
    .unwrap();
    replace_file(scope, &fixture.state.db, &scanned)
        .await
        .unwrap();
    reconcile_project(&fixture.state.db, scope).await.unwrap();
}

/// Execute a real local CLI child against the disposable schema.
/// Chạy CLI local thật trên schema dùng một lần.
fn run_cli(fixture: &Fixture, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_forgerust"))
        .args(args)
        .env("FORGERUST_DATABASE_URL", &fixture.settings.database.url)
        .env("AUTH_JWT_SECRET", &fixture.settings.auth.jwt_secret)
        .output()
        .unwrap()
}

/// Exchange protocol frames with a real project-bound stdio child and require clean EOF.
/// Trao đổi frame giao thức với child stdio bind project thật và yêu cầu EOF sạch.
fn spawn_stdio(fixture: &Fixture, project_id: Option<u64>, requests: &[Value]) -> Vec<Value> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_forgerust"));
    command.arg("mcp-server");
    if let Some(id) = project_id {
        command.args(["--project-id", &id.to_string()]);
    }
    let mut child = command
        .env("FORGERUST_DATABASE_URL", &fixture.settings.database.url)
        .env("AUTH_JWT_SECRET", &fixture.settings.auth.jwt_secret)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for request in requests {
        writeln!(input, "{request}").unwrap();
    }
    drop(input);
    let stdout = BufReader::new(child.stdout.take().unwrap());
    let lines = stdout
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str(&line).ok())
        .collect::<Vec<_>>();
    let status = child.wait_timeout(Duration::from_secs(10)).unwrap();
    if !status.success() {
        let mut stderr = String::new();
        if let Some(mut stream) = child.stderr.take() {
            use std::io::Read;
            let _ = stream.read_to_string(&mut stderr);
        }
        panic!("MCP stdio child failed: {status}; stderr={stderr}");
    }
    lines
}

/// Read the advertised tool names from a tools/list response.
/// Đọc tên tool được quảng bá từ phản hồi tools/list.
fn tool_names(list_response: &Value) -> Vec<&str> {
    list_response["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect()
}

trait ChildWaitTimeout {
    fn wait_timeout(&mut self, timeout: Duration) -> std::io::Result<std::process::ExitStatus>;
}

impl ChildWaitTimeout for std::process::Child {
    fn wait_timeout(&mut self, timeout: Duration) -> std::io::Result<std::process::ExitStatus> {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            if let Some(status) = self.try_wait()? {
                return Ok(status);
            }
            if std::time::Instant::now() >= deadline {
                let _ = self.kill();
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "child timeout",
                ));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
