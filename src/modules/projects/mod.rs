pub mod dto;
pub mod handler;
pub mod model;
mod project_file;
mod repository;
pub mod service;

use crate::{
    app_state::AppState,
    modules::auth::middleware::{authenticate_with_app_state, require_role},
};
use axum::{Router, middleware, routing::get};

/// Build project CRUD routes protected by the Admin role.
/// Tạo các route CRUD project được bảo vệ bởi role Admin.
pub fn routes(state: AppState) -> Router<AppState> {
    Router::new()
        .route("/api/projects", get(handler::list).post(handler::create))
        .route(
            "/api/projects/{id}",
            get(handler::get_by_id)
                .put(handler::update)
                .delete(handler::delete),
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
