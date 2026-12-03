//! Skill catalog HTTP routes with authentication and role authorization.
//! Route HTTP catalog skill với xác thực và phân quyền role.

use crate::{
    app_state::AppState,
    modules::auth::middleware::{authenticate_with_app_state, require_role},
};
use axum::{
    Router, middleware,
    routing::{get, post, put},
};

/// Mount authenticated admin skill ingestion routes.
/// Gắn route ingest skill yêu cầu admin đã xác thực.
pub fn routes(state: AppState) -> Router<AppState> {
    Router::new()
        .route("/api/skills", post(super::handler::create))
        .route("/api/skills/{scope}/{slug}", put(super::handler::update))
        .route(
            "/api/projects/{id}/skills/search",
            get(super::search_handler::project_search),
        )
        .route_layer(middleware::from_fn_with_state(
            "Admin".to_string(),
            require_role,
        ))
        .route_layer(middleware::from_fn_with_state(
            state,
            authenticate_with_app_state,
        ))
}
