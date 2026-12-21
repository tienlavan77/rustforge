//! Phase 0–1 context reproduction and deterministic three-exchange acceptance.
//! Reproduction Phase 0–1 và nghiệm thu projection năm lượt xác định.

use super::*;
use crate::modules::agent_profiles::chat::HISTORY_BYTES;

/// Wait for the database to observe close-on-drop of the previous fixture reader connection.
/// Đợi database quan sát connection đọc fixture trước đã đóng theo close-on-drop.
async fn reader_released(pool: &sqlx::MySqlPool, id: &str) {
    for _ in 0..100 {
        let free: Option<i64> = sqlx::query_scalar("SELECT IS_FREE_LOCK(?)")
            .bind(format!("fr-chat-{id}"))
            .fetch_one(pool)
            .await
            .unwrap();
        if free == Some(1) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("fixture reader advisory lock did not close");
}

/// Keep the three newest complete exchanges for short and arbitrarily long source histories.
/// Giữ năm lượt hoàn chỉnh mới nhất cho history nguồn ngắn hoặc dài tùy ý.
#[test]
fn context_recent_three_matrix_preserves_transcript() {
    for count in [0, 5, 8, 50, 51, 120] {
        let mut turns: Vec<_> = (1..=count).map(turn).collect();
        for item in &mut turns {
            item.owner.content = format!("user-{}", item.sequence);
            item.agent.as_mut().unwrap().content = format!("agent-{}", item.sequence);
        }
        let before = store::encode(&turns).unwrap();
        let request = provider_history(&turns, "current", None).unwrap();
        assert_eq!(request.messages.len(), count.min(3) as usize * 2 + 1);
        assert_eq!(request.messages.last().unwrap().content, "current");
        if count > 5 {
            assert_eq!(request.messages[0].content, format!("user-{}", count - 2));
        }
        assert_eq!(before, store::encode(&turns).unwrap());
    }
}

/// Include a validated bounded prefix summary without breaking alternating text history.
/// Đưa summary prefix bounded đã xác thực vào history mà không phá thứ tự text xen kẽ.
#[test]
fn context_validated_summary_stays_in_current_user_message() {
    let turns: Vec<_> = (1..=8).map(turn).collect();
    let request = super::provider_history(
        &turns,
        "continue",
        Some("{\"schema_version\":1,\"exchanges\":[{\"sequence\":1}] }"),
    )
    .unwrap();
    assert!(
        request
            .messages
            .last()
            .unwrap()
            .content
            .contains("Earlier conversation summary")
    );
    assert!(
        request
            .messages
            .last()
            .unwrap()
            .content
            .ends_with("continue")
    );
    assert_eq!(request.messages.len(), 7);
    request.validate().unwrap();
}

/// A stale checkpoint is rejected before provider projection and never appears in its body.
/// Checkpoint stale bị loại trước projection và không xuất hiện trong body provider.
#[test]
fn context_stale_checkpoint_is_not_projected() {
    let turns: Vec<_> = (1..=8).map(turn).collect();
    let mut checkpoint = crate::modules::chat_sessions::checkpoint::build(&turns, 8).unwrap();
    checkpoint.prefix_digest = "sha256:stale".into();
    assert!(!crate::modules::chat_sessions::checkpoint::validate(
        &checkpoint,
        &turns
    ));
    let request = provider_history(&turns, "continue", None).unwrap();
    assert!(
        !request
            .messages
            .last()
            .unwrap()
            .content
            .contains("Earlier conversation summary")
    );
}

/// Simulate crashes before and after checkpoint publication without rewriting the transcript.
/// Mô phỏng crash trước và sau publish checkpoint mà không rewrite transcript.
#[test]
fn checkpoint_publish_faults_preserve_transcript_bytes() {
    let turns: Vec<_> = (1..=8).map(turn).collect();
    let before = store::encode(&turns).unwrap();
    let checkpoint = crate::modules::chat_sessions::checkpoint::build(&turns, 8).unwrap();

    // Crash before publish: no checkpoint commit, canonical bytes remain exact.
    assert_eq!(before, store::encode(&turns).unwrap());
    // Crash after publish: checkpoint is additive; validating it still reads the same bytes.
    assert!(crate::modules::chat_sessions::checkpoint::validate(
        &checkpoint,
        &turns
    ));
    assert_eq!(before, store::encode(&turns).unwrap());
}

/// Reproduce the legacy byte failure, then stop suffix selection at the first large exchange.
/// Tái hiện lỗi byte cũ, dừng chọn suffix tại lượt lớn đầu tiên không vừa.
#[test]
fn context_legacy_byte_reproduction_and_degraded_suffix() {
    let mut turns: Vec<_> = (1..=8).map(turn).collect();
    for item in &mut turns {
        item.agent.as_mut().unwrap().content = "x".repeat(30_000);
    }
    let before = store::encode(&turns).unwrap();
    let all = ChatRequest {
        messages: turns
            .iter()
            .flat_map(|item| {
                [
                    crate::modules::agent_profiles::chat::ChatMessage {
                        role: "user".into(),
                        content: item.owner.content.clone(),
                    },
                    crate::modules::agent_profiles::chat::ChatMessage {
                        role: "assistant".into(),
                        content: item.agent.as_ref().unwrap().content.clone(),
                    },
                ]
            })
            .chain([crate::modules::agent_profiles::chat::ChatMessage {
                role: "user".into(),
                content: "current".into(),
            }])
            .collect(),
    };
    assert!(all.validate().is_err());
    let plan =
        crate::modules::chat_sessions::context::plan(&turns, "current", HISTORY_BYTES).unwrap();
    assert_eq!(plan.selected, 3);
    assert_eq!(before, store::encode(&turns).unwrap());
    turns[7].agent.as_mut().unwrap().content = "x".repeat(HISTORY_BYTES);
    let plan =
        crate::modules::chat_sessions::context::plan(&turns, "current", HISTORY_BYTES).unwrap();
    assert_eq!(
        plan.selected, 0,
        "do not skip the newest exchange to take older ones"
    );
    assert!(plan.degraded);
    assert_eq!(plan.request.messages.len(), 1);
    assert!(matches!(
        crate::modules::chat_sessions::context::plan(&[], "long", 3),
        Err(AppError::ContextBudgetExceeded)
    ));
    assert!(crate::modules::chat_sessions::context::plan(&[], "long", 4).is_ok());
}

/// Exclude failed/pending exchanges, preserve roles, and never confuse invalid input with budget.
/// Loại lượt failed/pending, giữ role và không nhầm input sai với budget.
#[test]
fn context_status_and_error_matrix() {
    let mut turns: Vec<_> = (1..=9).map(turn).collect();
    turns[6].status = "failed".into();
    turns[6].agent = None;
    turns[6].error_code = Some("UPSTREAM_FAILED".into());
    turns[8].status = "pending".into();
    turns[8].agent = None;
    let plan = crate::modules::chat_sessions::context::plan(&turns, "new", HISTORY_BYTES).unwrap();
    assert_eq!(plan.selected, 3);
    assert_eq!(plan.omitted, 4);
    plan.request.validate().unwrap();
    assert!(matches!(
        provider_history(&[], "  ", None),
        Err(AppError::BadRequest(_))
    ));
    assert_eq!(
        AppError::ContextBudgetExceeded.public_code(),
        "CONTEXT_BUDGET_EXCEEDED"
    );
    assert_eq!(
        AppError::Conflict("Session timeline is corrupt or incomplete".into()).public_code(),
        "TIMELINE_CONFLICT"
    );
    assert_eq!(
        AppError::Conflict("Session is busy".into()).public_code(),
        "SESSION_BUSY"
    );
}

/// Reject an oversized active tool chain without slicing calls or results or changing error category.
/// Từ chối chuỗi tool quá lớn, không cắt call/result hoặc nhầm nhóm lỗi.
#[test]
fn context_round_guard_preserves_protocol_blocks() {
    let history = serde_json::json!([
        {"type":"function_call","call_id":"fixture","name":"file_read","arguments":"{}"},
        {"type":"function_call_output","call_id":"fixture","output":"x".repeat(8 * 1_048_576)}
    ]);
    assert!(matches!(
        crate::modules::chat_sessions::context::round_history(&history),
        Err(AppError::ContextBudgetExceeded)
    ));
    assert_eq!(history[0]["call_id"], history[1]["call_id"]);
    assert_eq!(history[1]["output"].as_str().unwrap().len(), 8 * 1_048_576);
}

/// Send the three-exchange projection over both real wire adapters and retain the active call/result pair.
/// Gửi projection năm lượt qua hai wire adapter thật và giữ cặp call/result đang hoạt động.
#[tokio::test]
async fn context_fake_provider_pair_and_zero_dispatch() {
    use crate::modules::agent_profiles::{AgentProfileRecord, chat_tools};
    use axum::{Json, Router, routing::post};
    use serde_json::{Value, json};
    use std::sync::{Arc, Mutex as StdMutex};
    for provider in ["anthropic", "openai"] {
        let bodies = Arc::new(StdMutex::new(Vec::<Value>::new()));
        let captured = bodies.clone();
        let anthropic = provider == "anthropic";
        let route = if anthropic {
            "/v1/messages"
        } else {
            "/v1/responses"
        };
        let app = Router::new().route(route, post(move |Json(body): Json<Value>| {
            let captured = captured.clone();
            async move {
                let mut bodies = captured.lock().unwrap();
                let first = bodies.is_empty();
                bodies.push(body);
                Json(if anthropic {
                    if first { json!({"id":"msg-fixture","type":"message","role":"assistant","stop_reason":"tool_use","content":[{"type":"tool_use","id":"provider-call","name":"file_read","input":{"path":"README.md"}}]}) }
                    else { json!({"id":"msg-final","type":"message","role":"assistant","stop_reason":"end_turn","content":[{"type":"text","text":"done"}]}) }
                } else if first {
                    json!({"object":"response","status":"completed","output":[{"type":"function_call","call_id":"provider-call","name":"file_read","arguments":"{\"path\":\"README.md\"}"}]})
                } else {
                    json!({"object":"response","status":"completed","output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":"done"}]}]})
                })
            }
        }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let now = chrono::Utc::now().naive_utc();
        let profile = AgentProfileRecord {
            id: 1,
            name: "fixture".into(),
            enabled: true,
            provider: provider.into(),
            gateway: "https://fixture.invalid".into(),
            model: "fixture-model".into(),
            secret_ref: "synthetic-key".into(),
            effort: None,
            version: 1,
            created_at: now,
            updated_at: now,
        };
        let transport = ChatTransport::from_profile(&profile)
            .unwrap()
            .test_endpoint(address);
        let turns: Vec<_> = (1..=51).map(turn).collect();
        let failed = crate::modules::chat_sessions::context::plan(&turns, "hello", 4);
        assert!(matches!(failed, Err(AppError::ContextBudgetExceeded)));
        assert!(
            bodies.lock().unwrap().is_empty(),
            "budget rejection precedes I/O"
        );
        let projected = provider_history(&turns, "hello", None).unwrap();
        let mut history = serde_json::to_value(&projected.messages).unwrap();
        let catalog = json!([{"name":"file_read","description":"fixture read","inputSchema":{"type":"object","properties":{"path":{"type":"string"}},"required":["path"]}}]);
        let mut large_catalog = catalog.clone();
        large_catalog[0]["description"] = json!("x".repeat(400_000));
        assert!(matches!(
            transport.round(&history, &large_catalog).await,
            Err(AppError::ContextBudgetExceeded)
        ));
        assert!(
            bodies.lock().unwrap().is_empty(),
            "actual tool schema budget reject must precede network dispatch"
        );
        let response = transport.round(&history, &catalog).await.unwrap();
        chat_tools::parse(&response, anthropic).unwrap();
        chat_tools::append_assistant(&mut history, &response, anthropic).unwrap();
        chat_tools::append_results(
            &mut history,
            &[("provider-call".into(), "fixture output".into(), false)],
            anthropic,
        )
        .unwrap();
        let before = history.clone();
        let mut oversized_chain = history.clone();
        chat_tools::append_results(
            &mut oversized_chain,
            &[("provider-call".into(), "x".repeat(400_000), false)],
            anthropic,
        )
        .unwrap();
        assert!(matches!(
            transport.round(&oversized_chain, &catalog).await,
            Err(AppError::ContextBudgetExceeded)
        ));
        assert_eq!(
            bodies.lock().unwrap().len(),
            1,
            "oversized result must not dispatch round two or replay tool one"
        );
        let serialized = crate::modules::chat_sessions::context::round_history(&history).unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&serialized).unwrap(),
            before
        );
        let response = transport.round(&history, &catalog).await.unwrap();
        assert!(chat_tools::parse(&response, anthropic).is_ok());
        assert_eq!(
            history, before,
            "dispatch must not truncate the active tool chain"
        );
        {
            let all = bodies.lock().unwrap();
            let key = if anthropic { "messages" } else { "input" };
            assert_eq!(all.len(), 2);
            assert_eq!(all[0][key].as_array().unwrap().len(), 7);
            assert_eq!(all[1][key], before);
            assert!(all[1][key].to_string().contains("provider-call"));
        }
        server.abort();
        let _ = server.await;
    }
}

/// Exercise projection through real session persistence, MCP and loopback provider in an owned schema.
/// Kiểm tra projection qua persistence session, MCP và provider loopback trong schema sở hữu riêng.
/// Verify busy reconnect reads a scoped snapshot without changing transcript or dispatching providers.
/// Kiểm tra reconnect đang bận đọc snapshot đúng scope, không đổi transcript hoặc gọi provider.
#[tokio::test]
#[ignore = "requires local MariaDB CREATE DATABASE; FORGERUST_CHAT_TEST_USE_CONTROL_PLANE=1"]
async fn context_disposable_production_flow() {
    use axum::{Json, Router, routing::post};
    use futures_util::FutureExt;
    use serde_json::{Value, json};
    use std::sync::{Arc, Mutex as StdMutex};
    assert_eq!(
        std::env::var("FORGERUST_CHAT_TEST_USE_CONTROL_PLANE").as_deref(),
        Ok("1")
    );
    let base = crate::config::ControlPlaneSettings::load()
        .unwrap()
        .database
        .url;
    let mut url = url::Url::parse(&base).unwrap();
    assert!(matches!(
        url.host_str(),
        Some("localhost" | "127.0.0.1" | "[::1]" | "::1")
    ));
    let schema = format!("forgerust_mcp_test_context_{}", new_id().unwrap());
    let admin = sqlx::MySqlPool::connect(&base).await.unwrap();
    sqlx::query(&format!("CREATE DATABASE `{schema}`"))
        .execute(&admin)
        .await
        .unwrap();
    url.set_path(&schema);
    let pool = sqlx::MySqlPool::connect(url.as_str()).await.unwrap();
    crate::infrastructure::database::migration::run_migrations(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO users(id,username,email,password_hash,is_active) VALUES(7,'context-fixture','context@example.test','fixture',1)").execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO user_roles(user_id,role_id) SELECT 7,id FROM roles WHERE role_key='admin'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let root = std::env::current_dir()
        .unwrap()
        .join(".forgerust/tmp")
        .join(&schema);
    let project = sqlx::query(
        "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES(?,?,?,1,'running')",
    )
    .bind(&schema)
    .bind(&schema)
    .bind(root.to_str().unwrap())
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_id();
    let files = FileService::new(pool.clone());
    files.create_project_root(project).await.unwrap();
    files
        .write_file(
            project,
            ".forgerust/project.json",
            &serde_json::to_vec(&json!({"id":project,"root_path":root})).unwrap(),
            None,
        )
        .await
        .unwrap();
    let profile = sqlx::query("INSERT INTO agents(name,enabled,provider,gateway,model,secret_ref) VALUES('context-fixture',1,'openai','https://fixture.invalid','fixture-model','synthetic-key')").execute(&pool).await.unwrap().last_insert_id();
    let bodies = Arc::new(StdMutex::new(Vec::<Value>::new()));
    let captured = bodies.clone();
    let app = Router::new().route("/v1/responses", post(move |Json(body): Json<Value>| {
        let captured = captured.clone();
        async move {
            let wants_tool = body["input"].as_array().unwrap().iter().any(|item| {
                item["content"].as_str().is_some_and(|content| {
                    content == "read missing file"
                        || content.ends_with("[Current user message]\nread missing file")
                })
            });
            let has_result = body["input"].as_array().unwrap().iter().any(|item| item["type"] == "function_call_output");
            captured.lock().unwrap().push(body);
            if wants_tool && !has_result {
                Json(json!({"object":"response","status":"completed","output":[{"type":"function_call","name":"file_read","call_id":"context-missing","arguments":"{\"path\":\"missing.txt\"}"}]}))
            } else {
                Json(json!({"object":"response","status":"completed","output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":"fixture response"}]}]}))
            }
        }
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let mut service = ChatSessionService::new(pool.clone(), files.clone());
    service.test_endpoint = Some(address);
    let result = std::panic::AssertUnwindSafe(async {
        let session = service
            .create(CreateChatSession {
                owner_user_id: 7,
                project_id: project,
                profile_id: profile,
                title: None,
            })
            .await
            .unwrap();
        let mut turns: Vec<_> = (1..=51).map(turn).collect();
        for item in &mut turns {
            item.agent.as_mut().unwrap().content =
                format!("{}-{}", item.sequence, "x".repeat(5_000));
        }
        let original = store::encode(&turns).unwrap();
        assert!(original.len() > HISTORY_BYTES);
        let mut conn = service.lock(&session.id).await.unwrap();
        let mut row = ChatSessionService::row(&mut conn, 7, project, &session.id)
            .await
            .unwrap();
        service.persist(&mut conn, &mut row, &turns).await.unwrap();
        // Reconnect while another connection owns the advisory lock must remain read-only.
        // Reconnect khi connection khác giữ advisory lock phải chỉ đọc.
        let snapshot = service.history(7, project, &session.id).await.unwrap();
        assert_eq!(snapshot.turns.len(), 51);
        assert!(!snapshot.timeline_available);
        assert!(service.history(8, project, &session.id).await.is_err());
        assert!(service.history(7, project + 1, &session.id).await.is_err());
        assert_eq!(
            store::read(&files, project, &session.id).await.unwrap(),
            original
        );
        assert!(bodies.lock().unwrap().is_empty());
        let lock_owner: Option<u64> =
            sqlx::query_scalar("SELECT CAST(IS_USED_LOCK(?) AS UNSIGNED)")
                .bind(format!("fr-chat-{}", session.id))
                .fetch_one(&mut *conn)
                .await
                .unwrap();
        let connection: u64 = sqlx::query_scalar("SELECT CAST(CONNECTION_ID() AS UNSIGNED)")
            .fetch_one(&mut *conn)
            .await
            .unwrap();
        assert_eq!(lock_owner, Some(connection));
        sqlx::query("SELECT RELEASE_LOCK(?)")
            .bind(format!("fr-chat-{}", session.id))
            .execute(&mut *conn)
            .await
            .unwrap();
        drop(conn);
        let request_id = new_id().unwrap();
        let reply = service
            .message(
                7,
                project,
                &session.id,
                MessageRequest {
                    content: "hello".into(),
                    request_id: request_id.clone(),
                },
            )
            .await
            .unwrap();
        assert_eq!(reply.status, "completed");
        assert_eq!(bodies.lock().unwrap().len(), 1);
        {
            let all = bodies.lock().unwrap();
            let input = all[0]["input"].as_array().unwrap();
            assert_eq!(input.len(), 11);
            assert!(input[1]["content"].as_str().unwrap().starts_with("47-"));
            let current = input[10]["content"].as_str().unwrap();
            assert!(current.starts_with("[Earlier conversation summary]\n"));
            assert!(current.ends_with("[Current user message]\nhello"));
        }
        let history = service.history(7, project, &session.id).await.unwrap();
        assert_eq!(history.turns.len(), 52);
        assert_eq!(store::encode(&history.turns[..51]).unwrap(), original);
        reader_released(&pool, &session.id).await;
        service
            .message(
                7,
                project,
                &session.id,
                MessageRequest {
                    content: "hello".into(),
                    request_id: request_id.clone(),
                },
            )
            .await
            .unwrap();
        reader_released(&pool, &session.id).await;
        let error = service
            .message(
                7,
                project,
                &session.id,
                MessageRequest {
                    content: "different".into(),
                    request_id,
                },
            )
            .await
            .unwrap_err();
        assert_eq!(error.public_code(), "REQUEST_ID_REUSE");
        reader_released(&pool, &session.id).await;
        assert!(
            service
                .message(
                    8,
                    project,
                    &session.id,
                    MessageRequest {
                        content: "hello".into(),
                        request_id: new_id().unwrap()
                    }
                )
                .await
                .is_err()
        );
        reader_released(&pool, &session.id).await;
        assert!(
            service
                .message(
                    7,
                    project + 1,
                    &session.id,
                    MessageRequest {
                        content: "hello".into(),
                        request_id: new_id().unwrap()
                    }
                )
                .await
                .is_err()
        );
        reader_released(&pool, &session.id).await;
        let mut conn = service.lock(&session.id).await.unwrap();
        let error = service
            .message(
                7,
                project,
                &session.id,
                MessageRequest {
                    content: "hello".into(),
                    request_id: new_id().unwrap(),
                },
            )
            .await
            .unwrap_err();
        assert_eq!(error.public_code(), "SESSION_BUSY");
        sqlx::query("SELECT RELEASE_LOCK(?)")
            .bind(format!("fr-chat-{}", session.id))
            .execute(&mut *conn)
            .await
            .unwrap();
        drop(conn);
        assert_eq!(
            bodies.lock().unwrap().len(),
            1,
            "guards and retry must not dispatch"
        );
        let tool_reply = service
            .message(
                7,
                project,
                &session.id,
                MessageRequest {
                    content: "read missing file".into(),
                    request_id: new_id().unwrap(),
                },
            )
            .await
            .unwrap();
        assert_eq!(
            tool_reply.status, "completed",
            "a returned domain error is passed to the provider, not hidden"
        );
        assert_eq!(
            bodies.lock().unwrap().len(),
            3,
            "one tool call and one continuation after the first text turn"
        );
        let page = service
            .timeline_page(
                7,
                project,
                &session.id,
                history.session.timeline_sequence,
                100,
                None,
            )
            .await
            .unwrap();
        assert!(page.events.iter().any(|event| matches!(
            &event.payload,
            timeline::TimelinePayload::ToolResult { is_error: true, .. }
        )));
        reader_released(&pool, &session.id).await;
        let count = bodies.lock().unwrap().len();
        let mut conn = service.lock(&session.id).await.unwrap();
        let row = ChatSessionService::row(&mut conn, 7, project, &session.id)
            .await
            .unwrap();
        files
            .write_file(
                project,
                &timeline::path(&session.id).unwrap(),
                b"not-json\n",
                row.timeline_sha256.as_deref(),
            )
            .await
            .unwrap();
        sqlx::query("SELECT RELEASE_LOCK(?)")
            .bind(format!("fr-chat-{}", session.id))
            .execute(&mut *conn)
            .await
            .unwrap();
        drop(conn);
        let error = service
            .message(
                7,
                project,
                &session.id,
                MessageRequest {
                    content: "hello".into(),
                    request_id: new_id().unwrap(),
                },
            )
            .await
            .unwrap_err();
        assert_eq!(error.public_code(), "TIMELINE_CONFLICT");
        assert_eq!(bodies.lock().unwrap().len(), count);
    })
    .catch_unwind()
    .await;
    server.abort();
    let _ = server.await;
    files.remove_project_root(project).await.unwrap();
    pool.close().await;
    sqlx::query(&format!("DROP DATABASE `{schema}`"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}
