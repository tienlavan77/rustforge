use axum::{Json, extract::State, http::StatusCode};

use crate::{
    app_state::AppState,
    modules::auth::dto::{
        LoginRequest, LoginResponse, RefreshTokenRequest, RefreshTokenResponse, RegisterRequest,
        RegisterResponse,
    },
    shared::error::AppError,
};

/// Xử lý HTTP request đăng nhập.
/// Handle HTTP login requests.
pub async fn login(
    State(state): State<AppState>,
    Json(request): Json<LoginRequest>,
) -> Result<(StatusCode, Json<LoginResponse>), AppError> {
    let response = state.auth.login(&request).await?;

    Ok((StatusCode::OK, Json(response)))
}

/// Xử lý HTTP request đăng ký tài khoản.
/// Handle HTTP user registration requests.
pub async fn register(
    State(state): State<AppState>,
    Json(request): Json<RegisterRequest>,
) -> Result<(StatusCode, Json<RegisterResponse>), AppError> {
    let response = state.auth.register(&request).await?;

    Ok((StatusCode::CREATED, Json(response)))
}
/// Xử lý API refresh access token và refresh token.
/// Handle the access token and refresh token refresh API.
pub async fn refresh(
    State(state): State<AppState>,
    Json(request): Json<RefreshTokenRequest>,
) -> Result<(StatusCode, Json<RefreshTokenResponse>), AppError> {
    let response = state.auth.refresh(&request).await?;

    Ok((StatusCode::OK, Json(response)))
}
/// Xử lý API đăng xuất.
/// Handle the logout API.
pub async fn logout(
    State(state): State<AppState>,
    Json(request): Json<RefreshTokenRequest>,
) -> Result<StatusCode, AppError> {
    state.auth.logout(&request).await?;

    Ok(StatusCode::NO_CONTENT)
}

/// Xử lý API đăng xuất khỏi tất cả thiết bị.
/// Handle the logout from all sessions API.
pub async fn logout_all(
    State(state): State<AppState>,
    Json(request): Json<RefreshTokenRequest>,
) -> Result<StatusCode, AppError> {
    state.auth.logout_all(&request).await?;

    Ok(StatusCode::NO_CONTENT)
}
