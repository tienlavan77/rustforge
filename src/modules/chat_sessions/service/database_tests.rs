//! Disposable MariaDB/FileService/provider integration with crash recovery.
//! Integration MariaDB/FileService/provider disposable và phục hồi crash.

use super::*;
use axum::{Json, Router, routing::post};
use futures_util::FutureExt;
use serde_json::{Value, json};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

/// Wait until the disposable fixture observes release of the session advisory lock.
/// Đợi fixture disposable quan sát advisory lock session đã được nhả.
async fn reader_released(pool: &sqlx::MySqlPool, id: &str) {
    for _ in 0..100 {
        let mut conn = pool.acquire().await.unwrap();
        conn.close_on_drop();
        let name = format!("fr-chat-{id}");
        let acquired: Option<i64> = sqlx::query_scalar("SELECT GET_LOCK(?,0)")
            .bind(&name)
            .fetch_one(&mut *conn)
            .await
            .unwrap();
        if acquired == Some(1) {
            sqlx::query("SELECT RELEASE_LOCK(?)")
                .bind(&name)
                .execute(&mut *conn)
                .await
                .unwrap();
            return;
        }
        drop(conn);
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("fixture reader advisory lock did not close");
}

/// Retry fixture status mutations until the previous advisory lock is observable as released.
/// Retry mutation trạng thái fixture tới khi advisory lock trước đó được nhả rõ ràng.
async fn set_status_retry(
    service: &ChatSessionService,
    owner: u64,
    project: u64,
    session_id: &str,
    status: &str,
) {
    for _ in 0..100 {
        match service.set_status(owner, project, session_id, status).await {
            Err(AppError::Conflict(message)) if message.contains("busy") => {
                tokio::task::yield_now().await;
            }
            result => {
                result.unwrap();
                return;
            }
        }
    }
    panic!("fixture status mutation remained busy");
}

/// Run a migrated disposable schema only after explicit fixture configuration.
/// Chạy schema disposable đã migrate chỉ sau cấu hình fixture tường minh.
#[tokio::test]
#[ignore = "requires local MariaDB CREATE DATABASE; run with FORGERUST_CHAT_TEST_USE_CONTROL_PLANE=1"]
async fn session_database_flow() {
    let _ = tracing_subscriber::fmt().with_test_writer().try_init();
    let base = std::env::var("FORGERUST_CHAT_TEST_DATABASE_URL").unwrap_or_else(|_| {
        assert_eq!(
            std::env::var("FORGERUST_CHAT_TEST_USE_CONTROL_PLANE").as_deref(),
            Ok("1")
        );
        crate::config::ControlPlaneSettings::load()
            .expect("trusted test config")
            .database
            .url
    });
    let mut url = url::Url::parse(&base).unwrap();
    assert!(matches!(
        url.host_str(),
        Some("127.0.0.1" | "localhost" | "[::1]" | "::1")
    ));
    let schema = format!("forgerust_mcp_test_chat_{}", new_id().unwrap());
    let owner = sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(2)
        .connect(&base)
        .await
        .expect("local DB credential");
    sqlx::query(&format!("CREATE DATABASE `{schema}`"))
        .execute(&owner)
        .await
        .unwrap();
    url.set_path(&schema);
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(8)
        .connect(url.as_str())
        .await
        .unwrap();
    crate::infrastructure::database::migration::run_migrations(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO users(id,username,email,password_hash,is_active) VALUES(7,'chat-fixture','chat@example.test','fixture',1)").execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO user_roles(user_id,role_id) SELECT 7,id FROM roles WHERE role_key='admin'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let files = FileService::new(pool.clone());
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
    files.create_project_root(project).await.unwrap();
    files
        .write_file(project, "README.md", b"Fixture source\nsecond line\n", None)
        .await
        .unwrap();
    files
        .write_file(
            project,
            ".forgerust/project.json",
            &serde_json::to_vec(&json!({"id":project,"root_path":root.to_str().unwrap()})).unwrap(),
            None,
        )
        .await
        .unwrap();
    let profile = sqlx::query("INSERT INTO agents(name,enabled,provider,gateway,model,secret_ref) VALUES('fixture',1,'openai','https://fixture.invalid','fixture-model','synthetic-key')")
        .execute(&pool).await.unwrap().last_insert_id();
    let count = Arc::new(AtomicUsize::new(0));
    let calls = count.clone();
    let bodies = Arc::new(Mutex::new(Vec::<Value>::new()));
    let captured_bodies = bodies.clone();
    let app = Router::new().route("/v1/responses", post(move |Json(body): Json<Value>| {
        let calls = calls.clone();
        let captured_bodies = captured_bodies.clone();
        async move {
            let number=calls.fetch_add(1, Ordering::SeqCst);
            captured_bodies.lock().unwrap().push(body.clone());
            assert!(body["tools"].as_array().unwrap().iter().any(|tool| tool["name"] == "file_read"));
            if number==0 {
                return Json(json!({"object":"response","status":"completed","output":[
                    {"type":"message","role":"assistant","content":[{"type":"output_text","text":"Reading file"}]},
                    {"type":"function_call","name":"file_read","call_id":"fixture-call","arguments":"{\"path\":\"README.md\"}"}
                ]}));
            }
            if number == 1 {
                assert!(body["input"].as_array().unwrap().iter().any(|item|item["type"]=="function_call_output"&&item["call_id"]=="fixture-call"));
                assert_eq!(body["store"], false);
            }
            Json(json!({"object":"response","status":"completed","output":[
                {"type":"message","role":"assistant","content":[{"type":"output_text","text":"fixture reply"}]}
            ]}))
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
                title: Some("session fixture".into()),
            })
            .await
            .unwrap();
        assert_eq!(session.id.len(), 12);
        assert!(service.history(8, project, &session.id).await.is_err());
        assert!(service.history(7, project + 1, &session.id).await.is_err());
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
        assert_eq!(reply.agent.unwrap().provider, "openai");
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
        assert_eq!(count.load(Ordering::SeqCst), 2, "retry must not bill twice");
        // Checkpoint persistence is additive and must remain isolated from the transcript.
        // Lưu checkpoint là bổ sung và phải tách khỏi transcript canonical.
        let mut checkpoint_turns = Vec::new();
        for sequence in 1..=7 {
            checkpoint_turns.push(ChatTurn {
                usage: None,
                schema_version: 1,
                sequence,
                request_id: format!("{sequence:012x}"),
                owner: ChatTurnOwner {
                    content: format!("checkpoint question {sequence}"),
                    created_at: "now".into(),
                },
                agent: Some(ChatTurnAgent {
                    content: format!("checkpoint answer {sequence}"),
                    profile_id: profile,
                    provider: "openai".into(),
                    model: "fixture-model".into(),
                    created_at: "now".into(),
                    usage: None,
                }),
                status: "completed".into(),
                error_code: None,
            });
        }
        let checkpoint = crate::modules::chat_sessions::checkpoint::build(&checkpoint_turns, 7)
            .expect("long prefix creates a checkpoint");
        let mut checkpoint_conn = pool.acquire().await.unwrap();
        crate::modules::chat_sessions::checkpoint::save(
            &mut checkpoint_conn,
            7,
            project,
            &session.id,
            &checkpoint,
        )
        .await
        .unwrap();
        let loaded = crate::modules::chat_sessions::checkpoint::load(
            &mut checkpoint_conn,
            7,
            project,
            &session.id,
        )
        .await
        .unwrap()
        .expect("checkpoint row is readable");
        assert!(crate::modules::chat_sessions::checkpoint::validate(
            &loaded,
            &checkpoint_turns
        ));
        assert!(
            crate::modules::chat_sessions::checkpoint::load(
                &mut checkpoint_conn,
                8,
                project,
                &session.id,
            )
            .await
            .unwrap()
            .is_none(),
            "owner scope must prevent checkpoint reads"
        );
        drop(checkpoint_conn);
        let page = service
            .timeline_page(7, project, &session.id, 0, 100, None)
            .await
            .unwrap();
        assert!(
            page.events
                .iter()
                .any(|event| matches!(event.payload, timeline::TimelinePayload::ToolCall { .. }))
        );
        assert!(
            page.events
                .iter()
                .any(|event| matches!(event.payload, timeline::TimelinePayload::ToolResult { .. }))
        );
        let restored = ChatSessionService::new(pool.clone(), files.clone());
        // Reconnecting readers use the same canonical cursor, without provider effects.
        // Reader reconnect dùng cùng cursor canonical, không tạo effect provider.
        let first = service
            .events_page(7, project, &session.id, &request_id, 0, 1, None)
            .await
            .unwrap();
        assert_eq!(first.events.len(), 1);
        let resume = first.next_after.unwrap();
        let rest = restored
            .events_page(
                7,
                project,
                &session.id,
                &request_id,
                resume,
                100,
                Some(&first.snapshot_sha256),
            )
            .await
            .unwrap();
        assert!(!rest.events.is_empty());
        assert!(
            rest.events.iter().all(|e| e.session_sequence > resume
                && e.request_id.as_deref() == Some(request_id.as_str()))
        );
        assert_eq!(
            rest.events.last().unwrap().kind,
            crate::modules::chat_sessions::events::ChatEventKind::TurnCompleted
        );
        let (a, b) = tokio::join!(
            service.events_page(7, project, &session.id, &request_id, 0, 100, None),
            restored.events_page(7, project, &session.id, &request_id, 0, 100, None)
        );
        // The cross-process session guard may reject simultaneous recovery; it never replays.
        // Guard session xuyên process có thể từ chối recovery đồng thời; không replay.
        assert!(a.is_ok() || b.is_ok());
        assert!(
            restored
                .events_page(8, project, &session.id, &request_id, 0, 100, None)
                .await
                .is_err()
        );
        assert!(
            restored
                .events_page(7, project + 1, &session.id, &request_id, 0, 100, None)
                .await
                .is_err()
        );
        assert!(
            restored
                .events_page(7, project, &session.id, &new_id().unwrap(), 0, 100, None)
                .await
                .is_err()
        );
        assert!(
            restored
                .events_page(7, project, &session.id, &request_id, u64::MAX, 100, None)
                .await
                .is_err()
        );
        assert!(
            restored
                .events_page(7, project, &session.id, &request_id, 0, 101, None)
                .await
                .is_err()
        );
        assert!(
            restored
                .events_page(
                    7,
                    project,
                    &session.id,
                    &request_id,
                    0,
                    100,
                    Some("sha256:stale")
                )
                .await
                .is_err()
        );
        assert_eq!(
            count.load(Ordering::SeqCst),
            2,
            "readers must not re-execute work"
        );
        reader_released(&pool, &session.id).await;
        assert_eq!(
            restored
                .timeline_page(7, project, &session.id, 0, 100, None)
                .await
                .unwrap()
                .events,
            page.events
        );
        assert_eq!(
            count.load(Ordering::SeqCst),
            2,
            "restore must not execute provider or tool"
        );
        assert_eq!(
            restored
                .history(7, project, &session.id)
                .await
                .unwrap()
                .turns
                .len(),
            1
        );
        set_status_retry(&service, 7, project, &session.id, "closed").await;
        reader_released(&pool, &session.id).await;
        set_status_retry(&service, 7, project, &session.id, "closed").await;
        assert!(
            service
                .message(
                    7,
                    project,
                    &session.id,
                    MessageRequest {
                        content: "blocked".into(),
                        request_id: new_id().unwrap()
                    }
                )
                .await
                .is_err()
        );
        set_status_retry(&service, 7, project, &session.id, "open").await;
        reader_released(&pool, &session.id).await;
        set_status_retry(&service, 7, project, &session.id, "open").await;
        reader_released(&pool, &session.id).await;
        let mut locked = service.lock(&session.id).await.unwrap();
        assert!(service.lock(&session.id).await.is_err());
        let mut row = ChatSessionService::row(&mut locked, 7, project, &session.id)
            .await
            .unwrap();
        let mut turns = service.recover(&mut locked, &mut row).await.unwrap();
        let pending = ChatTurn {
            usage: None,
            schema_version: 1,
            sequence: 2,
            request_id: new_id().unwrap(),
            owner: ChatTurnOwner {
                content: "interrupted owner".into(),
                created_at: "now".into(),
            },
            agent: None,
            status: "pending".into(),
            error_code: None,
        };
        turns.push(pending);
        // Simulate file committed but database final metadata not published.
        // Mô phỏng file đã commit nhưng metadata cuối chưa publish.
        let bytes = store::encode(&turns).unwrap();
        repo::intent(&mut locked, &row, &store::hash(&bytes), 2)
            .await
            .unwrap();
        store::write(&files, project, &row.id, &bytes, row.file_sha256.as_deref())
            .await
            .unwrap();
        drop(locked);
        let history = loop {
            match restored.history(7, project, &session.id).await {
                Err(AppError::Conflict(message)) if message.contains("busy") => {
                    tokio::task::yield_now().await
                }
                result => break result.unwrap(),
            }
        };
        assert_eq!(history.turns.len(), 2);
        assert_eq!(history.turns[1].error_code.as_deref(), Some("UNCONFIRMED"));
        assert_eq!(count.load(Ordering::SeqCst), 2);
        // Fail before file replacement: intent is cleared and old transcript remains valid.
        // Lỗi trước thay file: intent được xóa và transcript cũ vẫn hợp lệ.
        let mut locked = service.lock(&session.id).await.unwrap();
        let row = ChatSessionService::row(&mut locked, 7, project, &session.id)
            .await
            .unwrap();
        repo::intent(&mut locked, &row, &store::hash(b"uncommitted"), 3)
            .await
            .unwrap();
        drop(locked);
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert_eq!(
            restored
                .history(7, project, &session.id)
                .await
                .unwrap()
                .turns
                .len(),
            2
        );
        // Crash after durable tool results: a new service resumes provider only.
        // Crash sau tool result bền vững: service mới chỉ resume provider.
        let resumed_session = service
            .create(CreateChatSession {
                owner_user_id: 7,
                project_id: project,
                profile_id: profile,
                title: None,
            })
            .await
            .unwrap();
        let mut source_conn = service.lock(&session.id).await.unwrap();
        let source_row = ChatSessionService::row(&mut source_conn, 7, project, &session.id)
            .await
            .unwrap();
        let mut checkpoint = crate::modules::chat_sessions::continuation::latest(
            &files,
            &mut source_conn,
            &source_row,
        )
        .await
        .unwrap()
        .unwrap();
        drop(source_conn);
        let mut locked = service.lock(&resumed_session.id).await.unwrap();
        let mut target_row = ChatSessionService::row(&mut locked, 7, project, &resumed_session.id)
            .await
            .unwrap();
        let resumed_request = new_id().unwrap();
        let pending = ChatTurn {
            usage: None,
            schema_version: 1,
            sequence: 1,
            request_id: resumed_request.clone(),
            owner: ChatTurnOwner {
                content: "hello".into(),
                created_at: "now".into(),
            },
            agent: None,
            status: "pending".into(),
            error_code: None,
        };
        service
            .persist(&mut locked, &mut target_row, &[pending])
            .await
            .unwrap();
        // Remove only the final response; prior wire call/output pairs remain exact.
        // Chỉ bỏ final response; giữ nguyên cặp wire call/output trước đó.
        checkpoint
            .history
            .as_mut()
            .unwrap()
            .as_array_mut()
            .unwrap()
            .pop();
        checkpoint.history_sha256 =
            store::hash(&serde_json::to_vec(&checkpoint.history.as_ref().unwrap()).unwrap());
        checkpoint.request_id = resumed_request.clone();
        checkpoint.state = "ready".into();
        checkpoint.final_text = None;
        crate::modules::chat_sessions::continuation::append(
            &files,
            &mut locked,
            &target_row,
            &checkpoint,
        )
        .await
        .unwrap();
        drop(locked);
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        let mut fresh = ChatSessionService::new(pool.clone(), files.clone());
        fresh.test_endpoint = Some(address);
        fresh.resume_pending_sessions().await;
        let recovered = fresh
            .history(7, project, &resumed_session.id)
            .await
            .unwrap();
        assert_eq!(recovered.turns[0].request_id, resumed_request);
        assert_eq!(recovered.turns[0].status, "completed");
        assert_eq!(
            count.load(Ordering::SeqCst),
            3,
            "resume sends only next provider round"
        );
        reader_released(&pool, &resumed_session.id).await;
        let recovered_page = fresh
            .timeline_page(7, project, &resumed_session.id, 0, 100, None)
            .await
            .unwrap();
        assert!(
            !recovered_page
                .events
                .iter()
                .any(|event| matches!(event.payload, timeline::TimelinePayload::ToolCall { .. })),
            "resume must not dispatch old tools"
        );
        reader_released(&pool, &resumed_session.id).await;
        fresh.resume_pending_sessions().await;
        assert_eq!(
            count.load(Ordering::SeqCst),
            3,
            "repeated startup must not replay completed turn"
        );
        // External tampering is never silently adopted into DB checksums.
        // Sửa ngoài luồng không được tự nhận vào checksum database.
        let history = restored.history(7, project, &session.id).await.unwrap();
        let current = files
            .read_file_bounded(project, &history.session.message_file, store::MAX_FILE)
            .await
            .unwrap();
        files
            .write_file(
                project,
                &history.session.message_file,
                b"corrupt\n",
                Some(&store::hash(&current)),
            )
            .await
            .unwrap();
        assert!(restored.history(7, project, &session.id).await.is_err());
        assert!(service.list(8, project, 1).await.unwrap().is_empty());
        sqlx::query("UPDATE agents SET enabled=0 WHERE id=?")
            .bind(profile)
            .execute(&pool)
            .await
            .unwrap();
        assert!(
            service
                .create(CreateChatSession {
                    owner_user_id: 7,
                    project_id: project,
                    profile_id: profile,
                    title: None
                })
                .await
                .is_err()
        );
    })
    .catch_unwind()
    .await;
    server.abort();
    let _ = server.await;
    files.remove_project_root(project).await.unwrap();
    pool.close().await;
    assert!(schema.starts_with("forgerust_mcp_test_chat_"));
    sqlx::query(&format!("DROP DATABASE `{schema}`"))
        .execute(&owner)
        .await
        .unwrap();
    owner.close().await;
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}
