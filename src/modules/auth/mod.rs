//! Authentication routes, token lifecycle and local first-admin bootstrap.
//! Route xác thực, lifecycle token và bootstrap Admin đầu tiên cục bộ.

pub mod dto;
pub mod handler;
pub mod middleware;
pub mod model;
pub mod refresh;
pub mod refresh_service;
pub mod repository;
pub mod service;
pub mod token;

use axum::{Router, routing::post};

use crate::app_state::AppState;

/// Khởi tạo các route xác thực.
/// Initialize authentication routes.
pub fn routes() -> Router<AppState> {
    Router::<AppState>::new()
        .route("/api/auth/login", post(handler::login))
        .route("/api/auth/register", post(handler::register))
        .route("/api/auth/refresh", post(handler::refresh))
        .route("/api/auth/logout", post(handler::logout))
        .route("/api/auth/logout-all", post(handler::logout_all))
}

pub(crate) mod bootstrap;
