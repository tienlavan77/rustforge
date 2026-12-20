//! Project CRUD routes, models, services, and filesystem metadata integration.
//! Routes CRUD project, model, service và tích hợp metadata filesystem.

pub mod code_tools;
pub mod dto;
pub mod dto_excerpt;
pub mod excerpt_handler;
mod graph_handler;
pub mod handler;
pub mod index_handler;
pub mod model;
mod project_file;
pub(crate) mod repository;
pub mod search_handler;
pub mod service;
pub mod worker_handler;
pub mod worker_manager;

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
        .route(
            "/api/projects/{id}/excerpt",
            get(excerpt_handler::list)
                .post(excerpt_handler::add)
                .delete(excerpt_handler::remove),
        )
        .route(
            "/api/projects/{id}/activate",
            axum::routing::post(worker_handler::activate),
        )
        .route(
            "/api/projects/{id}/deactivate",
            axum::routing::post(worker_handler::deactivate),
        )
        .route(
            "/api/projects/{id}/restart",
            axum::routing::post(worker_handler::restart),
        )
        .route("/api/projects/{id}/worker", get(worker_handler::status))
        .route(
            "/api/projects/{id}/excludes",
            get(index_handler::excludes)
                .post(index_handler::add_exclude)
                .delete(index_handler::remove_exclude),
        )
        .route(
            "/api/projects/{id}/excludes/all",
            axum::routing::delete(index_handler::clear_excludes),
        )
        .route(
            "/api/projects/{id}/index/status",
            get(index_handler::index_status),
        )
        .route(
            "/api/projects/{id}/search",
            get(search_handler::search_project),
        )
        .route(
            "/api/admin/projects/{id}/code-search",
            axum::routing::post(code_tools::search),
        )
        .route(
            "/api/admin/projects/{id}/code-read",
            axum::routing::post(code_tools::read),
        )
        .route(
            "/api/projects/{id}/index/files",
            get(index_handler::index_files),
        )
        .route(
            "/api/projects/{id}/index/symbols",
            get(index_handler::index_symbols),
        )
        .route(
            "/api/projects/{id}/graph/edges",
            get(index_handler::graph_edges),
        )
        .route(
            "/api/projects/{id}/graph/callers",
            get(graph_handler::callers),
        )
        .route(
            "/api/projects/{id}/graph/callees",
            get(graph_handler::callees),
        )
        .route(
            "/api/projects/{id}/graph/references",
            get(graph_handler::references),
        )
        .route(
            "/api/projects/{id}/graph/dependencies",
            get(graph_handler::dependencies),
        )
        .route("/api/projects/{id}/graph/tests", get(graph_handler::tests))
        .route(
            "/api/projects/{id}/graph/impact",
            get(graph_handler::impact),
        )
        .route(
            "/api/projects/{id}/graph/trace",
            axum::routing::post(graph_handler::trace),
        )
        .route(
            "/api/projects/{id}/graph/candidates/{relation}/{edge_id}",
            get(graph_handler::candidates),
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
