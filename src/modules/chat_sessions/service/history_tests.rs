//! Disposable MariaDB and loopback provider evidence for session history tools.
//! Bằng chứng tool session history qua MariaDB disposable và provider loopback.
use super::*;
use crate::modules::chat_sessions::history_reader::{self, HistoryContext};
use axum::{Json, Router, routing::post};
use futures_util::FutureExt;
use serde_json::{Value, json};
mod fixture {
    use super::*;
    pub struct Fixture {
        pub state: crate::app_state::AppState,
        owner: sqlx::MySqlPool,
        schema: String,
    }
    impl Fixture {
        /// Migrate an isolated local schema without touching configured application tables.
        /// Migrate schema local riêng, không chạm bảng ứng dụng đã cấu hình.
        pub async fn isolated() -> Self {
            let settings = crate::config::Settings::from_env().unwrap();
            let base =
                std::env::var("FORGERUST_MCP_TEST_DATABASE_URL").unwrap_or(settings.database.url);
            let mut url = url::Url::parse(&base).unwrap();
            assert!(matches!(
                url.host_str(),
                Some("127.0.0.1" | "localhost" | "::1" | "[::1]")
            ));
            let owner = sqlx::MySqlPool::connect(&base).await.unwrap();
            let schema = format!("forgerust_mcp_test_history_{}", new_id().unwrap());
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
            Self {
                state: crate::app_state::AppState::new(pool, settings.auth),
                owner,
                schema,
            }
        }
        /// Register only a disposable fixture project through the real FileService.
        /// Đăng ký project fixture disposable qua FileService thật.
        pub async fn project(&mut self, root: &std::path::Path) -> u64 {
            let slug = new_id().unwrap();
            let id=sqlx::query("INSERT INTO projects(name,slug,root_path,is_active,status) VALUES(?,?,?,0,'stopped')").bind(&slug).bind(&slug).bind(root.to_str().unwrap()).execute(&self.state.db).await.unwrap().last_insert_id();
            self.state.files.create_project_root(id).await.unwrap();
            self.state
                .files
                .write_file(
                    id,
                    ".forgerust/project.json",
                    &serde_json::to_vec(
                        &serde_json::json!({"id":id,"root_path":root.to_str().unwrap()}),
                    )
                    .unwrap(),
                    None,
                )
                .await
                .unwrap();
            id
        }
        /// Create an Admin only inside this disposable schema.
        /// Tạo Admin chỉ trong schema disposable này.
        pub async fn user(&mut self, _admin: bool) -> u64 {
            let name = new_id().unwrap();
            let id = sqlx::query(
                "INSERT INTO users(username,email,password_hash,is_active) VALUES(?,?,'fixture',1)",
            )
            .bind(&name)
            .bind(format!("{name}@example.test"))
            .execute(&self.state.db)
            .await
            .unwrap()
            .last_insert_id();
            sqlx::query("INSERT INTO user_roles(user_id,role_id) SELECT ?,id FROM roles WHERE role_key='admin'").bind(id).execute(&self.state.db).await.unwrap();
            id
        }
        /// Drop exactly the schema owned by this fixture after its project is removed.
        /// Drop đúng schema fixture sở hữu sau khi xóa project.
        pub async fn cleanup(self) {
            self.state.db.close().await;
            sqlx::query(&format!("DROP DATABASE `{}`", self.schema))
                .execute(&self.owner)
                .await
                .unwrap();
            self.owner.close().await;
        }
    }
    /// Generate a unique project root under the application fixture directory.
    /// Sinh root project riêng trong thư mục fixture ứng dụng.
    pub fn test_tmp_root(label: &str) -> std::path::PathBuf {
        std::env::current_dir()
            .unwrap()
            .join(".forgerust/tmp")
            .join(format!("{label}-{}", new_id().unwrap()))
    }
}

/// Wait for close-on-drop lock release before starting a fixture operation.
/// Đợi nhả lock close-on-drop trước operation fixture kế tiếp.
async fn unlocked(pool: &sqlx::MySqlPool, id: &str) {
    for _ in 0..100 {
        let busy: Option<u64> = sqlx::query_scalar("SELECT CAST(IS_USED_LOCK(?) AS UNSIGNED)")
            .bind(format!("fr-chat-{id}"))
            .fetch_one(pool)
            .await
            .unwrap();
        if busy.is_none() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("fixture lock not released");
}

/// Prove actual provider tool continuation, index sync, scoped history and crash publication recovery.
/// Chứng minh continuation tool provider thật, index đồng bộ, history đúng scope và recovery publication.
#[tokio::test]
async fn history_tools_database_provider_flow() {
    let mut f = fixture::Fixture::isolated().await;
    let root = fixture::test_tmp_root("history-tools");
    let project = f.project(&root).await;
    sqlx::query("UPDATE projects SET is_active=1 WHERE id=?")
        .bind(project)
        .execute(&f.state.db)
        .await
        .unwrap();
    let owner = f.user(true).await;
    let other = f.user(true).await;
    let profile=sqlx::query("INSERT INTO agents(name,enabled,provider,gateway,model,secret_ref) VALUES('history',1,'openai','https://fixture.invalid','fixture','synthetic-key')").execute(&f.state.db).await.unwrap().last_insert_id();
    let second=sqlx::query("INSERT INTO agents(name,enabled,provider,gateway,model,secret_ref) VALUES('history-other',1,'openai','https://fixture.invalid','fixture','synthetic-key')").execute(&f.state.db).await.unwrap().last_insert_id();
    let outputs = Arc::new(std::sync::Mutex::new(Vec::<Value>::new()));
    let capture = outputs.clone();
    let app=Router::new().route("/v1/responses",post(move |Json(body):Json<Value>|{
        let capture=capture.clone();
        async move {
            capture.lock().unwrap().push(body.clone());
            if body["input"].as_array().unwrap().iter().any(|v|v["content"]=="usagefail") {
                return Json(json!({"object":"response","status":"completed","usage":{"input_tokens":9,"output_tokens":2},"output":[{"type":"unexpected_fixture"}]}));
            }
            if body["input"].as_array().unwrap().iter().any(|v|v["type"]=="function_call_output"){
                Json(json!({"object":"response","status":"completed","usage":{"input_tokens":200,"output_tokens":20,"input_tokens_details":{"cached_tokens":100}},"output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":"history fixture reply"}]}]}))
            }else{
                for name in ["session_search","session_read"]{assert!(body["tools"].as_array().unwrap().iter().any(|t|t["name"]==name),"{body}");}
                Json(json!({"object":"response","status":"completed","usage":{"input_tokens":100,"output_tokens":10,"input_tokens_details":{"cached_tokens":50}},"output":[
                    {"type":"function_call","call_id":"history-search","name":"session_search","arguments":"{\"query\":\"fixturemarker\",\"match_mode\":\"substring\"}"},
                    {"type":"function_call","call_id":"history-read","name":"session_read","arguments":"{\"view\":\"conversation\"}"}
                ]}))
            }
        }
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let provider = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let mut service = ChatSessionService::new(f.state.db.clone(), f.state.files.clone());
    service.test_endpoint = Some(address);
    let work=std::panic::AssertUnwindSafe(async {
        let a=service.create(CreateChatSession{owner_user_id:owner,project_id:project,profile_id:profile,title:Some("fixture A".into())}).await.unwrap();
        unlocked(&f.state.db,&a.id).await;
        let input=MessageRequest{content:"fixturemarker tiếng Việt 100%_literal".into(),request_id:"111111111111".into()};
        let turn=tokio::time::timeout(std::time::Duration::from_secs(30),service.message(owner,project,&a.id,input)).await.unwrap().unwrap();
        assert_eq!(turn.status,"completed","{turn:?}");
        let metrics=turn.usage.as_ref().unwrap();assert_eq!(metrics.input_tokens,Some(300));assert_eq!(metrics.output_tokens,Some(30));assert_eq!(metrics.cache_read_tokens,Some(150));assert_eq!(metrics.cache_write_tokens,None);assert_eq!(metrics.rounds,2);assert!(metrics.turn_elapsed_ms>=metrics.provider_latency_ms);

        let bodies=outputs.lock().unwrap().clone();
        let result_body=bodies.last().unwrap();
        let tool_outputs:Vec<Value>=result_body["input"].as_array().unwrap().iter().filter(|v|v["type"]=="function_call_output").map(|v|serde_json::from_str(v["output"].as_str().unwrap()).unwrap()).collect();
        assert_eq!(tool_outputs.len(),2);
        for output in &tool_outputs {assert_ne!(output["structuredContent"]["isError"],true,"{output}");}
        assert_eq!(tool_outputs[0]["structuredContent"]["items"][0]["session_id"],a.id);
        let context=HistoryContext{owner,project,profile,profile_version:Some(1),session:a.id.clone()};
        let files=&f.state.files;
        let original=files.read_file(project,&a.message_file).await.unwrap().content;
        let found=history_reader::call(&f.state.db,files,&context,"session_search",&json!({"query":"fixturemarker","match_mode":"terms"})).await.unwrap();
        assert_eq!(found["items"].as_array().unwrap().len(),1,"{found}");
        let literal=history_reader::call(&f.state.db,files,&context,"session_search",&json!({"query":"100%_literal","match_mode":"substring"})).await.unwrap();
        assert_eq!(literal["items"].as_array().unwrap().len(),1);
        let count:i64=sqlx::query_scalar("SELECT COUNT(*) FROM chat_user_messages WHERE owner_user_id=? AND project_id=? AND session_id=?").bind(owner).bind(project).bind(&a.id).fetch_one(&f.state.db).await.unwrap();assert_eq!(count,1);
        unlocked(&f.state.db,&a.id).await;
        let retry=service.message(owner,project,&a.id,MessageRequest{content:turn.owner.content.clone(),request_id:turn.request_id.clone()}).await.unwrap();assert_eq!(retry.sequence,turn.sequence);
        assert_eq!(outputs.lock().unwrap().len(),bodies.len(),"retry must not call provider");
        let b=service.create(CreateChatSession{owner_user_id:owner,project_id:project,profile_id:profile,title:None}).await.unwrap();
        let context_b=HistoryContext{session:b.id.clone(),..context.clone()};
        let read=history_reader::call(&f.state.db,files,&context_b,"session_read",&json!({"session_id":a.id})).await.unwrap();assert_eq!(read["items"][0]["agent"]["content"],"history fixture reply");
        let c=service.create(CreateChatSession{owner_user_id:owner,project_id:project,profile_id:second,title:None}).await.unwrap();
        let context_c=HistoryContext{profile:second,session:c.id.clone(),..context.clone()};
        assert!(matches!(history_reader::call(&f.state.db,files,&context_c,"session_read",&json!({"session_id":a.id})).await,Err(AppError::NotFound)));
        let hidden=history_reader::call(&f.state.db,files,&context_b,"session_read",&json!({"session_id":c.id})).await;assert!(matches!(hidden,Err(AppError::NotFound)),"merely selecting profile must not count as participation");
        let d=service.create(CreateChatSession{owner_user_id:other,project_id:project,profile_id:profile,title:None}).await.unwrap();
        assert!(matches!(history_reader::call(&f.state.db,files,&context,"session_read",&json!({"session_id":d.id})).await,Err(AppError::NotFound)));
        let timeline_page=history_reader::call(&f.state.db,files,&context,"session_read",&json!({"view":"timeline"})).await.unwrap();assert!(timeline_page["items"].as_array().unwrap().iter().any(|v|v.to_string().contains("session_search")));
        assert_eq!(files.read_file(project,&a.message_file).await.unwrap().content,original);
        // Invalid profile version and tool scope overrides must never grant history access.
        // Profile version sai và override scope tool không được cấp quyền history.
        assert!(history_reader::call(&f.state.db,files,&context,"session_read",&json!({"project_id":project+1})).await.is_err());
        let stale_context=HistoryContext{profile_version:Some(99),..context.clone()};
        assert!(matches!(history_reader::call(&f.state.db,files,&stale_context,"session_read",&json!({})).await,Err(AppError::Forbidden)));
        // Simulate missing derived rows and backfill exclusively through the production service.
        // Giả lập mất row dẫn xuất, backfill chỉ qua service production.
        unlocked(&f.state.db,&a.id).await;
        sqlx::query("DELETE FROM chat_user_messages WHERE owner_user_id=? AND project_id=? AND session_id=?").bind(owner).bind(project).bind(&a.id).execute(&f.state.db).await.unwrap();
        sqlx::query("DELETE FROM chat_user_message_index_state WHERE owner_user_id=? AND project_id=? AND session_id=?").bind(owner).bind(project).bind(&a.id).execute(&f.state.db).await.unwrap();
        let incomplete=history_reader::call(&f.state.db,files,&context,"session_search",&json!({"query":"fixturemarker"})).await.unwrap();assert_eq!(incomplete["index_incomplete"],true);
        let rebuilt=service.rebuild_history_index(owner,project,"").await.unwrap();assert_eq!(rebuilt["failures"],json!([]),"{rebuilt}");
        assert_eq!(files.read_file(project,&a.message_file).await.unwrap().content,original);
        // Inject crash after file replacement and before SQL publication, using durable intent.
        // Inject crash sau thay file trước SQL publication, dùng intent bền vững.
        unlocked(&f.state.db,&a.id).await;
        let mut conn=service.lock(&a.id).await.unwrap();let row=ChatSessionService::row(&mut conn,owner,project,&a.id).await.unwrap();
        let mut turns=store::decode(&original,row.last_sequence).unwrap();
        turns.push(ChatTurn{
usage: None,schema_version:1,sequence:2,request_id:"222222222222".into(),owner:ChatTurnOwner{content:"crash publication fixture".into(),created_at:chrono::Utc::now().to_rfc3339()},agent:None,status:"failed".into(),error_code:Some("UNCONFIRMED".into())});
        let bytes=store::encode(&turns).unwrap();let sha=store::hash(&bytes);
        repo::intent(&mut conn,&row,&sha,2).await.unwrap();store::write(files,project,&a.id,&bytes,row.file_sha256.as_deref()).await.unwrap();drop(conn);
        let stale=history_reader::call(&f.state.db,files,&context,"session_search",&json!({"query":"crash","match_mode":"substring"})).await.unwrap();assert_eq!(stale["index_incomplete"],true);
        unlocked(&f.state.db,&a.id).await;service.history(owner,project,&a.id).await.unwrap();
        let recovered=history_reader::call(&f.state.db,files,&context,"session_search",&json!({"query":"crash","match_mode":"substring"})).await.unwrap();assert_eq!(recovered["items"].as_array().unwrap().len(),1,"{recovered}");
        let page_args=json!({"session_id":a.id,"view":"conversation","limit":1});
        let first=history_reader::call(&f.state.db,files,&context_b,"session_read",&page_args).await.unwrap();
        assert_eq!(first["items"][0]["sequence"],2);
        let mut next_args=page_args.clone();next_args["cursor"]=first["next_cursor"].clone();
        let second_page=history_reader::call(&f.state.db,files,&context_b,"session_read",&next_args).await.unwrap();assert_eq!(second_page["items"][0]["sequence"],1);
        next_args["limit"]=json!(2);assert!(history_reader::call(&f.state.db,files,&context_b,"session_read",&next_args).await.is_err());
        let search_args=json!({"session_id":a.id,"query":"","limit":1});
        assert_eq!(history_reader::call(&f.state.db,files,&context_b,"session_search",&search_args).await.unwrap()["items"].as_array().unwrap().len(),1);
        // A record larger than the response budget remains fully readable through fragments.
        // Record lớn hơn response budget vẫn đọc đầy đủ bằng fragments.
        unlocked(&f.state.db,&b.id).await;
        let mut conn=service.lock(&b.id).await.unwrap();let mut row=ChatSessionService::row(&mut conn,owner,project,&b.id).await.unwrap();
        let large=ChatTurn{
usage: None,schema_version:1,sequence:1,request_id:"333333333333".into(),owner:ChatTurnOwner{content:"đ".repeat(16000),created_at:chrono::Utc::now().to_rfc3339()},agent:None,status:"failed".into(),error_code:Some("FIXTURE".into())};
        service.persist(&mut conn,&mut row,&[large.clone()]).await.unwrap();drop(conn);
        let mut request=json!({"view":"conversation","limit":1});let mut text=String::new();
        loop {
            let part=history_reader::call(&f.state.db,files,&context_b,"session_read",&request).await.unwrap();
            assert!(serde_json::to_vec(&part).unwrap().len()<65536);
            text.push_str(part["items"][0]["text"].as_str().unwrap());
            if part["next_cursor"].is_null(){break;}request["cursor"]=part["next_cursor"].clone();
        }
        let decoded:ChatTurn=serde_json::from_str(&text).unwrap();assert_eq!(decoded.owner.content,large.owner.content);
        let e=service.create(CreateChatSession{owner_user_id:owner,project_id:project,profile_id:profile,title:None}).await.unwrap();
        unlocked(&f.state.db,&e.id).await;
        let failed=service.message(owner,project,&e.id,MessageRequest{content:"usagefail".into(),request_id:"444444444444".into()}).await.unwrap();
        assert_eq!(failed.status,"failed");assert_eq!(failed.usage.as_ref().unwrap().input_tokens,Some(9));assert!(failed.agent.is_none());
        unlocked(&f.state.db,&e.id).await;
        let reopened=service.history(owner,project,&e.id).await.unwrap();assert_eq!(reopened.turns[0].usage.as_ref().unwrap().input_tokens,Some(9));
        unlocked(&f.state.db,&a.id).await;service.delete(owner,project,&a.id).await.unwrap();
        let remaining:i64=sqlx::query_scalar("SELECT COUNT(*) FROM chat_user_messages WHERE owner_user_id=? AND project_id=? AND session_id=?").bind(owner).bind(project).bind(&a.id).fetch_one(&f.state.db).await.unwrap();assert_eq!(remaining,0);
    }).catch_unwind().await;
    provider.abort();
    f.state.files.remove_project_root(project).await.unwrap();
    f.cleanup().await;
    if let Err(payload) = work {
        std::panic::resume_unwind(payload);
    }
}
