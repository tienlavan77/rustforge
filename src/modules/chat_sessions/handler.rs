//! Admin-authenticated project/owner-scoped chat session HTTP adapters.
//! Adapter HTTP session chat xác thực Admin, đúng scope project/owner.

use super::model::*;
use crate::{
    app_state::AppState,
    modules::auth::middleware::{AuthenticatedUser, authenticate_with_app_state, require_role},
    shared::error::AppError,
};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::StatusCode,
    middleware,
    routing::{get, post},
};
use futures_util::stream;
use serde::Deserialize;
use std::{collections::VecDeque, convert::Infallible, time::Duration};

/// Exact project scope for every operation; listing is paginated.
/// Scope project chính xác cho mọi thao tác; list có phân trang.
#[derive(Deserialize)]
struct Scope {
    project_id: u64,
    page: Option<u64>,
}

/// Install Admin routes while retaining normal JWT/principal middleware.
/// Cài route Admin và giữ middleware JWT/principal hiện hành.
pub fn routes(state: AppState) -> Router<AppState> {
    Router::new()
        .route("/api/admin/chat/sessions", post(create).get(list))
        .route(
            "/api/admin/chat/history-index/rebuild",
            post(rebuild_history_index),
        )
        .route("/api/admin/chat/sessions/{id}", get(history))
        .route("/api/admin/chat/sessions/{id}/timeline", get(timeline_page))
        .route(
            "/api/admin/chat/sessions/{id}/tools/{call}",
            get(tool_detail),
        )
        .route("/api/admin/chat/sessions/{id}/messages", post(message))
        .route("/api/admin/chat/sessions/{id}/agent", post(switch_agent))
        .route("/api/admin/chat/sessions/{id}/edits", post(edit_tool))
        .route(
            "/api/admin/chat/sessions/{id}/edits/review",
            post(edit_review),
        )
        .route(
            "/api/admin/chat/sessions/{id}/edits/commit",
            post(edit_commit),
        )
        .route("/api/admin/chat/sessions/{id}/cancel", post(cancel))
        .route("/api/admin/chat/sessions/{id}/progress", get(progress))
        .route("/api/admin/chat/sessions/{id}/events", get(events))
        .route(
            "/api/admin/chat/sessions/{id}/events/stream",
            get(events_stream),
        )
        .route("/api/admin/chat/sessions/{id}/close", post(close))
        .route("/api/admin/chat/sessions/{id}/reopen", post(reopen))
        .route(
            "/api/admin/chat/sessions/{id}",
            axum::routing::delete(delete),
        )
        .layer(DefaultBodyLimit::max(400_000))
        .route_layer(middleware::from_fn_with_state(
            "Admin".to_string(),
            require_role,
        ))
        .route_layer(middleware::from_fn_with_state(
            state,
            authenticate_with_app_state,
        ))
}

/// Create owner metadata from the verified JWT, never caller owner fields.
/// Tạo metadata owner từ JWT xác minh, không từ trường owner caller.
async fn create(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(input): Json<CreateRequest>,
) -> Result<(StatusCode, Json<SessionInfo>), AppError> {
    Ok((
        StatusCode::CREATED,
        Json(
            state
                .chat_sessions
                .create(CreateChatSession {
                    owner_user_id: user.id,
                    project_id: input.project_id,
                    profile_id: input.profile_id,
                    title: input.title,
                })
                .await?,
        ),
    ))
}

/// List only sessions belonging to this principal and project.
/// Chỉ list session thuộc principal và project này.
async fn list(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(scope): Query<Scope>,
) -> Result<Json<Vec<SessionInfo>>, AppError> {
    Ok(Json(
        state
            .chat_sessions
            .list(user.id, scope.project_id, scope.page.unwrap_or(1))
            .await?,
    ))
}

/// Load metadata and JSONL exchanges after scoped authorization.
/// Nạp metadata và lượt JSONL sau authorization đúng scope.
async fn history(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<String>,
    Query(scope): Query<Scope>,
) -> Result<Json<SessionHistory>, AppError> {
    Ok(Json(
        state
            .chat_sessions
            .history(user.id, scope.project_id, &id)
            .await?,
    ))
}

/// Return the persisted turn, including safe failure state, without upstream bodies.
/// Trả lượt đã lưu gồm trạng thái lỗi an toàn, không body upstream.
async fn message(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<String>,
    Query(scope): Query<Scope>,
    Json(input): Json<MessageRequest>,
) -> Result<Json<ChatTurn>, AppError> {
    Ok(Json(
        state
            .chat_sessions
            .message(user.id, scope.project_id, &id, input)
            .await?,
    ))
}

/// Switch the active agent for an existing session under its owner/project lock.
/// Đổi agent đang hoạt động cho session hiện tại dưới lock owner/project.
async fn switch_agent(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<String>,
    Query(scope): Query<Scope>,
    Json(input): Json<SwitchAgentRequest>,
) -> Result<Json<SessionInfo>, AppError> {
    Ok(Json(
        state
            .chat_sessions
            .switch_profile(user.id, scope.project_id, &id, input.profile_id)
            .await?,
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SwitchAgentRequest {
    profile_id: u64,
}

#[derive(Deserialize)]
struct EditRequest {
    name: String,
    #[serde(default)]
    arguments: serde_json::Value,
}

/// Dispatch a session-bound staged edit through the same MCP/FileService boundary.
/// Gọi staged edit theo session qua cùng boundary MCP/FileService.
async fn edit_tool(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<String>,
    Query(scope): Query<Scope>,
    Json(input): Json<EditRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    if !crate::modules::mcp::chat_capabilities::EDIT_TOOLS.contains(&input.name.as_str()) {
        return Err(AppError::BadRequest("unsupported edit tool".into()));
    }
    Ok(Json(
        state
            .chat_sessions
            .edit_tool(user.id, scope.project_id, &id, &input.name, input.arguments)
            .await?,
    ))
}

/// Return a bounded diff fingerprint; this endpoint never commits.
/// Trả diff fingerprint bounded; endpoint này không commit.
async fn edit_review(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<String>,
    Query(scope): Query<Scope>,
) -> Result<Json<serde_json::Value>, AppError> {
    Ok(Json(
        state
            .chat_sessions
            .edit_review(user.id, scope.project_id, &id)
            .await?,
    ))
}

#[derive(Deserialize)]
struct CommitRequest {
    generation: u64,
    fingerprint: String,
}

/// Commit only an owner-reviewed generation and fingerprint.
/// Chỉ commit generation và fingerprint đã được owner review.
async fn edit_commit(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<String>,
    Query(scope): Query<Scope>,
    Json(input): Json<CommitRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    if input.fingerprint.len() != 71 || !input.fingerprint.starts_with("sha256:") {
        return Err(AppError::BadRequest("invalid review fingerprint".into()));
    }
    Ok(Json(
        state
            .chat_sessions
            .edit_commit(
                user.id,
                scope.project_id,
                &id,
                input.generation,
                &input.fingerprint,
            )
            .await?,
    ))
}

/// Close without deleting transcripts; repeated close remains successful.
/// Đóng không xóa transcript; đóng lặp vẫn thành công.
async fn close(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<String>,
    Query(scope): Query<Scope>,
) -> Result<StatusCode, AppError> {
    state
        .chat_sessions
        .set_status(user.id, scope.project_id, &id, "closed")
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Delete a session and its JSONL only after scoped checksum verification.
/// Xóa session và JSONL chỉ sau khi xác minh checksum đúng scope.
async fn delete(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<String>,
    Query(scope): Query<Scope>,
) -> Result<StatusCode, AppError> {
    state
        .chat_sessions
        .delete(user.id, scope.project_id, &id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Explicitly reopen a closed session owned by this principal.
/// Mở lại tường minh session đóng thuộc principal này.
async fn reopen(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<String>,
    Query(scope): Query<Scope>,
) -> Result<StatusCode, AppError> {
    state
        .chat_sessions
        .set_status(user.id, scope.project_id, &id, "open")
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Timeline cursor is scope-checked on every page and pinned to one checksum.
/// Cursor timeline kiểm tra scope mỗi trang và gắn cùng checksum.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TimelineQuery {
    project_id: u64,
    after: Option<u64>,
    limit: Option<usize>,
    snapshot: Option<String>,
}

/// Expose canonical history pages without any provider or tool execution.
/// Expose trang lịch sử canonical, không gọi provider/tool.
async fn timeline_page(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<String>,
    Query(q): Query<TimelineQuery>,
) -> Result<Json<super::timeline::TimelinePage>, AppError> {
    Ok(Json(
        state
            .chat_sessions
            .timeline_page(
                user.id,
                q.project_id,
                &id,
                q.after.unwrap_or(0),
                q.limit.unwrap_or(100),
                q.snapshot.as_deref(),
            )
            .await?,
    ))
}

/// Return the saved result for one call after owner/project authorization.
/// Trả result đã lưu cho một call sau authorization owner/project.
async fn tool_detail(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((id, call)): Path<(String, String)>,
    Query(q): Query<Scope>,
) -> Result<Json<super::timeline::TimelineEvent>, AppError> {
    Ok(Json(
        state
            .chat_sessions
            .tool_detail(user.id, q.project_id, &id, &call)
            .await?,
    ))
}

/// Cursor and request scope for safe renderer event polling.
/// Cursor và request scope cho polling event renderer an toàn.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EventsQuery {
    project_id: u64,
    request_id: String,
    after: Option<u64>,
    limit: Option<usize>,
    snapshot: Option<String>,
}

/// Return bounded renderer events without replaying provider or tools.
/// Trả event renderer bounded, không replay provider hoặc tool.
async fn events(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<String>,
    Query(q): Query<EventsQuery>,
) -> Result<Json<super::events::ChatEventsPage>, AppError> {
    Ok(Json(
        state
            .chat_sessions
            .events_page(
                user.id,
                q.project_id,
                &id,
                &q.request_id,
                q.after.unwrap_or(0),
                q.limit.unwrap_or(100),
                q.snapshot.as_deref(),
            )
            .await?,
    ))
}

/// Stream scoped renderer events over SSE using the polling cursor contract.
/// Stream event renderer đúng scope qua SSE, dùng cùng contract cursor với polling.
async fn events_stream(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<String>,
    Query(q): Query<EventsQuery>,
) -> Result<Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>>, AppError> {
    let first = state
        .chat_sessions
        .events_page(
            user.id,
            q.project_id,
            &id,
            &q.request_id,
            q.after.unwrap_or(0),
            q.limit.unwrap_or(100),
            q.snapshot.as_deref(),
        )
        .await?;
    let queue = first
        .clone()
        .events
        .into_iter()
        .filter_map(|event| sse_event(&event))
        .collect::<VecDeque<_>>();
    let initial_done = first.events.iter().any(|event| {
        matches!(
            event.kind,
            super::events::ChatEventKind::TurnCompleted | super::events::ChatEventKind::TurnFailed
        )
    });
    let state_service = state.chat_sessions.clone();
    let owner = user.id;
    let project = q.project_id;
    let session = id;
    let request = q.request_id;
    let stream = stream::unfold(
        (
            state_service,
            owner,
            project,
            session,
            request,
            first,
            queue,
            initial_done,
        ),
        |(service, owner, project, session, request, mut page, mut queue, mut done)| async move {
            loop {
                if let Some(event) = queue.pop_front() {
                    return Some((
                        Ok::<_, Infallible>(event),
                        (service, owner, project, session, request, page, queue, done),
                    ));
                }
                if done {
                    return None;
                }
                tokio::time::sleep(Duration::from_millis(180)).await;
                let next = service
                    .events_page(
                        owner,
                        project,
                        &session,
                        &request,
                        page.total_sequence,
                        100,
                        None,
                    )
                    .await;
                let Ok(next_page) = next else {
                    return None;
                };
                done = next_page.events.iter().any(|event| {
                    matches!(
                        event.kind,
                        super::events::ChatEventKind::TurnCompleted
                            | super::events::ChatEventKind::TurnFailed
                    )
                });
                queue = next_page.events.iter().filter_map(sse_event).collect();
                page = next_page;
                if queue.is_empty() && done {
                    return None;
                }
            }
        },
    );
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

/// Convert one projected event into a bounded SSE frame with stable ID and kind.
/// Chuyển một event projection thành frame SSE bounded có ID và kind ổn định.
fn sse_event(event: &super::events::ChatEvent) -> Option<Event> {
    let kind = serde_json::to_value(&event.kind).ok()?.as_str()?.to_owned();
    Some(
        Event::default()
            .id(event.event_id.clone())
            .event(kind)
            .json_data(event)
            .ok()?,
    )
}

/// Live controls target an exact request instead of cancelling a future turn.
/// Control đang chạy nhắm đúng request, không hủy nhầm lượt sau.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LiveQuery {
    project_id: u64,
    request_id: String,
    after: Option<u64>,
}

/// Return bounded progress summaries; this endpoint cannot replay a tool.
/// Trả summary tiến độ bounded; endpoint không thể chạy lại tool.
async fn progress(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<String>,
    Query(q): Query<LiveQuery>,
) -> Result<Json<Vec<super::timeline::TimelineEvent>>, AppError> {
    Ok(Json(
        state
            .chat_sessions
            .progress(
                user.id,
                q.project_id,
                &id,
                &q.request_id,
                q.after.unwrap_or(0),
            )
            .await?,
    ))
}

/// Explicitly cancel the owner-bound current request while keeping the session open.
/// Hủy tường minh request hiện tại theo owner, giữ session mở.
async fn cancel(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<String>,
    Query(q): Query<LiveQuery>,
) -> Result<Json<bool>, AppError> {
    Ok(Json(
        state
            .chat_sessions
            .cancel(user.id, q.project_id, &id, &q.request_id)
            .await?,
    ))
}

/// Rebuild one bounded history index page for the authenticated Admin and project.
/// Rebuild một trang index history bounded cho Admin xác thực và project.
async fn rebuild_history_index(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(input): Json<HistoryRebuildRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    Ok(Json(
        state
            .chat_sessions
            .rebuild_history_index(
                user.id,
                input.project_id,
                input.after.as_deref().unwrap_or(""),
            )
            .await?,
    ))
}
/// Strict administration input; caller never chooses an owner or filesystem path.
/// Input quản trị strict; caller không chọn owner hoặc filesystem path.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HistoryRebuildRequest {
    project_id: u64,
    after: Option<String>,
}
