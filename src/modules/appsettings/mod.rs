pub mod dto;
pub mod handler;
pub mod model;
pub mod repository;
pub mod service;

use axum::{
    Router, middleware,
    routing::{get, post, put},
};

use crate::{
    app_state::AppState,
    modules::auth::middleware::{authenticate_with_app_state, require_role},
};

/// Khởi tạo các route quản lý application settings.
/// Initialize application settings routes.
pub fn routes(state: AppState) -> Router<AppState> {
    let public = Router::<AppState>::new()
        .route("/api/appsettings", get(handler::list))
        .route("/api/appsettings/{key}", get(handler::get_by_key))
        // Keep the original paths as backwards-compatible aliases.
        .route("/api/settings", get(handler::list))
        .route("/api/settings/{key}", get(handler::get_by_key));

    let admin = Router::<AppState>::new()
        .route("/api/appsettings", post(handler::create))
        .route(
            "/api/appsettings/{key}",
            put(handler::update).delete(handler::delete),
        )
        .route("/api/settings", post(handler::create))
        .route(
            "/api/settings/{key}",
            put(handler::update).delete(handler::delete),
        )
        // Authorization reads AuthenticatedUser inserted by authentication.
        .route_layer(middleware::from_fn_with_state(
            "Admin".to_string(),
            require_role,
        ))
        // Authentication loads user roles from MariaDB.
        .route_layer(middleware::from_fn_with_state(
            state,
            authenticate_with_app_state,
        ));

    public.merge(admin)
}
