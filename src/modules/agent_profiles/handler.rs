//! Admin HTTP handlers for safe, bounded agent profile CRUD.
//! HTTP handler Admin cho CRUD hồ sơ agent an toàn, có giới hạn.

use super::{
    model::{AgentProfileList, CreateAgentProfile, UpdateAgentProfile},
    packet::AcceptanceRequest,
};
use crate::{
    app_state::AppState,
    modules::auth::middleware::{authenticate_with_app_state, require_role},
    shared::error::AppError,
};
use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State, rejection::JsonRejection},
    http::StatusCode,
    middleware,
    routing::get,
};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct AgentProfileQuery {
    page: Option<u64>,
    limit: Option<u64>,
}

/// Build Admin-protected agent profile routes.
/// Tạo các route hồ sơ agent được bảo vệ bởi Admin.
pub fn routes(state: AppState) -> Router<AppState> {
    Router::new()
        .route("/api/admin/agents", get(list).post(create))
        .route(
            "/api/admin/agents/{id}",
            get(get_one).put(update).delete(delete_one),
        )
        .route("/api/admin/agents/{id}/invoke", axum::routing::post(invoke))
        .route(
            "/api/admin/agents/{id}/chat",
            axum::routing::post(chat).layer(DefaultBodyLimit::max(262_144)),
        )
        .route(
            "/api/admin/agents/{id}/acceptance-runs",
            axum::routing::post(acceptance_run),
        )
        .layer(DefaultBodyLimit::max(super::invoke::MESSAGE_LIMIT + 1024))
        .route_layer(middleware::from_fn_with_state(
            "Admin".to_string(),
            require_role,
        ))
        .route_layer(middleware::from_fn_with_state(
            state,
            authenticate_with_app_state,
        ))
}

/// List agent profiles using bounded page and limit query parameters.
/// Liệt kê profile với page và limit bị giới hạn.
async fn list(
    State(state): State<AppState>,
    Query(query): Query<AgentProfileQuery>,
) -> Result<Json<AgentProfileList>, AppError> {
    let (items, total, limit) = state
        .agent_profiles
        .list(query.page.unwrap_or(1), query.limit.unwrap_or(50))
        .await?;
    Ok(Json(AgentProfileList {
        items,
        page: query.page.unwrap_or(1).max(1),
        limit,
        total,
    }))
}

/// Create an agent profile without provider admission.
/// Tạo profile agent mà không admission provider.
async fn create(
    State(state): State<AppState>,
    Json(input): Json<CreateAgentProfile>,
) -> Result<(StatusCode, Json<super::model::AgentProfileResponse>), AppError> {
    Ok((
        StatusCode::CREATED,
        Json(state.agent_profiles.create(&input).await?),
    ))
}

/// Get one redacted agent profile.
/// Lấy một agent profile đã lọc secret.
async fn get_one(
    State(state): State<AppState>,
    Path(id): Path<u64>,
) -> Result<Json<super::model::AgentProfileResponse>, AppError> {
    Ok(Json(state.agent_profiles.find(id).await?))
}

/// Optimistically update a redacted agent profile.
/// Cập nhật agent profile đã lọc secret với kiểm soát version.
async fn update(
    State(state): State<AppState>,
    Path(id): Path<u64>,
    Json(input): Json<UpdateAgentProfile>,
) -> Result<Json<super::model::AgentProfileResponse>, AppError> {
    Ok(Json(state.agent_profiles.update(id, &input).await?))
}

/// Delete an agent profile without deleting runtime evidence.
/// Xóa profile mà không xóa evidence runtime.
async fn delete_one(
    State(state): State<AppState>,
    Path(id): Path<u64>,
) -> Result<StatusCode, AppError> {
    state.agent_profiles.delete(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Validate a bounded message and delegate without forwarding authentication headers.
/// Kiểm tra message bounded và delegate mà không chuyển header authentication.
async fn invoke(
    State(state): State<AppState>,
    Path(id): Path<u64>,
    Extension(user): Extension<crate::modules::auth::middleware::AuthenticatedUser>,
    request: Result<Json<super::invoke::InvokeRequest>, JsonRejection>,
) -> Result<Json<super::invoke::InvokeResponse>, AppError> {
    let Json(request) =
        request.map_err(|_| AppError::BadRequest("Invalid agent request".into()))?;
    Ok(Json(
        state.agent_profiles.invoke(user.id, id, request).await?,
    ))
}

/// Chat with a profile under the same Admin authentication boundary, without tools.
/// Chat với profile qua cùng boundary xác thực Admin, không có tools.
async fn chat(
    State(state): State<AppState>,
    Path(id): Path<u64>,
    Json(request): Json<super::chat::ChatRequest>,
) -> Result<Json<super::chat::ChatResponse>, AppError> {
    Ok(Json(state.agent_profiles.chat(id, request).await?))
}

/// Submit a redacted acceptance packet through the Admin boundary without starting live work.
/// Submit packet nghiệm thu đã lọc qua Admin boundary mà chưa khởi chạy live.
async fn acceptance_run(
    State(state): State<AppState>,
    Path(id): Path<u64>,
    Json(request): Json<AcceptanceRequest>,
) -> Result<(StatusCode, Json<super::packet::AcceptanceAdmission>), AppError> {
    let now = chrono::Utc::now().timestamp().max(0) as u64;
    let admission = state
        .agent_profiles
        .admit_acceptance(id, request, now)
        .await?;
    Ok((StatusCode::ACCEPTED, Json(admission)))
}
