//! Subprocess terminal session commands against a bounded loopback HTTP fixture.
//! Kiểm tra lệnh session qua process CLI thật với HTTP fixture loopback bounded.

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, post},
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    process::Stdio,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::io::AsyncWriteExt;

#[derive(Default)]
struct Fixture {
    sessions: Vec<Value>,
    created: usize,
    messages: Vec<(String, String)>,
    profile_switches: usize,
}

type Shared = Arc<Mutex<Fixture>>;

/// Return only synthetic session metadata with a twelve-hex ID.
/// Chỉ trả metadata session tổng hợp có ID mười hai hex.
fn session(id: &str) -> Value {
    json!({"id":id,"project_id":10,"profile_id":1,"status":"open",
        "title":null,"message_file":format!(".forgerust/messages/session-{id}.jsonl"),"last_sequence":0})
}

/// List a realistic bounded page so resume must search beyond closed rows.
/// List trang bounded thực tế để resume phải tìm qua các row đã đóng.
async fn list(
    State(state): State<Shared>,
    Query(query): Query<HashMap<String, String>>,
) -> Json<Vec<Value>> {
    assert_eq!(query.get("project_id").map(String::as_str), Some("10"));
    let page = query
        .get("page")
        .and_then(|p| p.parse::<usize>().ok())
        .unwrap_or(1);
    Json(
        state
            .lock()
            .unwrap()
            .sessions
            .iter()
            .skip((page - 1) * 50)
            .take(50)
            .cloned()
            .collect(),
    )
}

/// Track explicit or lazy creation without contacting a provider or database.
/// Theo dõi tạo tường minh hoặc lazy không gọi provider/database.
async fn create(State(state): State<Shared>, Json(body): Json<Value>) -> Json<Value> {
    assert_eq!(body["project_id"], 10);
    assert_eq!(body["profile_id"], 1);
    let mut state = state.lock().unwrap();
    state.created += 1;
    let item = session(&format!("{:012x}", state.created));
    state.sessions.insert(0, item.clone());
    Json(item)
}

/// Return scoped history or a missing-session error.
/// Trả lịch sử đúng scope hoặc lỗi session không tồn tại.
async fn history(
    State(state): State<Shared>,
    Path(id): Path<String>,
) -> Result<Json<Value>, StatusCode> {
    let state = state.lock().unwrap();
    let item = state
        .sessions
        .iter()
        .find(|s| s["id"] == id)
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(json!({"session":item,"turns":[]})))
}

/// Emulate selecting an open session by making it the newest row.
/// Mô phỏng chọn session mở bằng cách đưa row lên mới nhất.
async fn reopen(State(state): State<Shared>, Path(id): Path<String>) -> StatusCode {
    let mut state = state.lock().unwrap();
    let Some(index) = state.sessions.iter().position(|s| s["id"] == id) else {
        return StatusCode::NOT_FOUND;
    };
    let item = state.sessions.remove(index);
    state.sessions.insert(0, item);
    StatusCode::NO_CONTENT
}

/// Delete exactly one synthetic session while preserving the remaining rows.
/// Xóa chính xác một session tổng hợp, giữ các row còn lại.
async fn delete(State(state): State<Shared>, Path(id): Path<String>) -> StatusCode {
    let mut state = state.lock().unwrap();
    let Some(index) = state.sessions.iter().position(|s| s["id"] == id) else {
        return StatusCode::NOT_FOUND;
    };
    state.sessions.remove(index);
    StatusCode::NO_CONTENT
}

/// Bind a profile without creating another session, matching the current API contract.
/// Bind profile không tạo session khác, khớp contract API hiện tại.
async fn select_agent(
    State(state): State<Shared>,
    Path(id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, StatusCode> {
    assert_eq!(query.get("project_id").map(String::as_str), Some("10"));
    assert_eq!(body["profile_id"], 1);
    let mut state = state.lock().unwrap();
    let item = state
        .sessions
        .iter()
        .find(|s| s["id"] == id)
        .cloned()
        .ok_or(StatusCode::NOT_FOUND)?;
    state.profile_switches += 1;
    Ok(Json(item))
}

/// Record only ordinary messages and return one synthetic completed exchange.
/// Chỉ ghi tin nhắn thông thường và trả một lượt hoàn thành tổng hợp.
async fn message(
    State(state): State<Shared>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Json<Value> {
    let content = body["content"].as_str().unwrap();
    assert!(
        !content.starts_with("::"),
        "terminal commands must never reach agent"
    );
    state.lock().unwrap().messages.push((id, content.into()));
    Json(
        json!({"schema_version":1,"sequence":1,"request_id":body["request_id"],
        "owner":{"content":content,"created_at":"fixture"},
        "agent":{"content":"fixture reply","profile_id":1,"provider":"openai","model":"fixture","created_at":"fixture"},
        "status":"completed"}),
    )
}

/// Run isolated CLI commands while keeping the pipe producer open until quit completes.
/// Chạy CLI biệt lập và giữ producer pipe mở tới khi quit hoàn tất.
async fn run(state: Shared, input: &str) -> String {
    let app = Router::new()
        .route(
            "/api/admin/agents/1",
            get(|| async { Json(json!({"id":1,"name":"Fixture Coder","provider":"openai","model":"fixture","enabled":true})) }),
        )
        .route("/api/admin/agents", get(|| async { Json(json!({
            "items":[{"id":1,"name":"Fixture Coder","provider":"openai","model":"fixture","enabled":true}],
            "total":1
        })) }))
        .route("/api/admin/chat/sessions", get(list).post(create))
        .route("/api/admin/chat/sessions/{id}", get(history).delete(delete))
        .route("/api/admin/chat/sessions/{id}/reopen", post(reopen))
        .route("/api/admin/chat/sessions/{id}/messages", post(message))
        .route("/api/admin/chat/sessions/{id}/agent", post(select_agent))
        .with_state(state);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let fixture_home =
        std::env::temp_dir().join(format!("forgerust-chat-cli-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&fixture_home).unwrap();
    let mut child = tokio::process::Command::new(env!("CARGO_BIN_EXE_forgerust"))
        .args(["chat", "--project-id", "10"])
        .env_clear()
        .env("HOME", &fixture_home)
        .env("FORGERUST_SERVER_URL", format!("http://{address}"))
        .env("FORGERUST_ADMIN_TOKEN", "synthetic-jwt")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(input.as_bytes()).await.unwrap();
    stdin.flush().await.unwrap();
    let output = tokio::time::timeout(Duration::from_secs(20), child.wait_with_output())
        .await
        .unwrap()
        .unwrap();
    drop(stdin);
    server.abort();
    std::fs::remove_dir_all(&fixture_home).unwrap();
    assert!(
        output.status.success(),
        "CLI failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// New/list/use/delete stay inside chat, errors preserve selection and active deletion keeps the prompt.
/// New/list/use/delete ở trong chat, lỗi giữ lựa chọn và xóa phiên hiện tại vẫn giữ prompt.
#[tokio::test]
async fn terminal_session_lifecycle() {
    let state = Shared::default();
    let output = run(state.clone(), "::agent use 1\n::session new\n::session list\n::session new\n::session use 000000000001\n::session use bad\n::session use ffffffffffff\n::session delete 000000000002\n::session\n::new\n::section new\nhello\n::session delete 000000000001\n::session list\n::session new\n::quit\n").await;
    let state = state.lock().unwrap();
    assert_eq!(state.created, 3);
    assert_eq!(state.sessions.len(), 1);
    assert_eq!(
        state.messages,
        vec![("000000000001".into(), "hello".into())]
    );
    assert!(output.contains("> hello"));
    assert!(output.contains("fixture reply"));
    assert!(!output.contains("Agent>"));
    assert!(!output.contains("Bạn>"));
    assert!(output.contains("* 000000000001"));
    assert!(output.contains("Local command failed"));
    assert!(output.contains("Chưa chọn session."));
    assert!(output.contains("000000000003"));
}

/// Quit without a message allocates no session; the first message creates exactly one reused session.
/// Thoát chưa gửi tin không tạo session; tin đầu tạo đúng một phiên dùng tiếp.
#[tokio::test]
async fn lazy_creation_and_resume() {
    let state = Shared::default();
    run(state.clone(), "::quit\n").await;
    assert_eq!(state.lock().unwrap().created, 0);
    run(state.clone(), "hello\n1\nagain\n::quit\n").await;
    assert_eq!(state.lock().unwrap().created, 1);
    run(state.clone(), "resumed\n::quit\n").await;
    let state = state.lock().unwrap();
    assert_eq!(state.created, 1);
    assert_eq!(state.messages.len(), 3);
    assert!(state.messages.iter().all(|(id, _)| id == "000000000001"));
}

/// Agent selection preserves the current session instead of allocating a new one.
/// Chọn agent giữ session hiện tại thay vì tạo session mới.
#[tokio::test]
async fn agent_selection_inside_chat() {
    let state = Shared::default();
    let output = run(
        state.clone(),
        "::agent list\n::agent use 0\n::agent use 1\n::session new\nhello\n::agent use 1\n::quit\n",
    )
    .await;
    let state = state.lock().unwrap();
    assert_eq!(state.created, 1);
    assert_eq!(state.sessions.len(), 1);
    assert_eq!(state.profile_switches, 1);
    assert_eq!(
        state.messages,
        vec![("000000000001".into(), "hello".into())]
    );
    assert!(output.contains("Fixture Coder · openai · fixture · enabled"));
    assert!(output.contains("Đã chọn agent: Fixture Coder (#1)"));
    assert!(output.contains("Agent ID phải là số dương"));
    assert!(!output.contains("Lệnh không hợp lệ"));
}

/// Automatic resume finds an open session after fifty more recent closed sessions.
/// Resume tự động tìm phiên mở phía sau năm mươi phiên đóng mới hơn.
#[tokio::test]
async fn resume_beyond_first_page() {
    let state = Shared::default();
    {
        let mut fixture = state.lock().unwrap();
        for i in 100..150 {
            let mut closed = session(&format!("{i:012x}"));
            closed["status"] = json!("closed");
            fixture.sessions.push(closed);
        }
        fixture.sessions.push(session("abcdef123456"));
    }
    let output = run(state.clone(), "resume\n::quit\n").await;
    let state = state.lock().unwrap();
    assert_eq!(state.created, 0);
    assert_eq!(
        state.messages,
        vec![("abcdef123456".into(), "resume".into())]
    );
    assert!(output.contains("Session: abcdef123456"));
}
