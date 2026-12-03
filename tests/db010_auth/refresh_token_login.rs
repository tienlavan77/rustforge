use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode},
};
use forgerust::{
    app_state::AppState, config::AuthSettings, modules::auth::refresh::hash_refresh_token,
    modules::users::service::UserService, server::router::create_router,
};
use serde_json::{Value, json};
use sqlx::{MySqlPool, mysql::MySqlPoolOptions};
use tower::ServiceExt;
use uuid::Uuid;

/// Tạo cấu hình JWT dành riêng cho integration test.
/// Create JWT settings specifically for integration tests.
fn test_auth_settings() -> AuthSettings {
    AuthSettings {
        jwt_secret: "integration-test-secret-key-at-least-32-bytes".to_string(),
        jwt_issuer: "ForgeRust".to_string(),
        jwt_audience: "ForgeRust API".to_string(),
        access_token_ttl_secs: 900,
        refresh_token_ttl_secs: 604800,
    }
}

/// Chứa router và database pool dùng trong integration test.
/// Hold the router and database pool used by integration tests.
struct TestApp {
    app: Router,
    pool: MySqlPool,
}

/// Khởi tạo database pool và application router.
/// Initialize the database pool and application router.
async fn create_test_app() -> TestApp {
    dotenvy::dotenv().ok();

    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must be configured for integration tests");

    let pool = MySqlPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await
        .expect("Could not connect to test database");

    let state = AppState::new(pool.clone(), test_auth_settings());
    let app = create_router(state);

    TestApp { app, pool }
}

/// Gửi JSON request và đọc HTTP response.
/// Send a JSON request and read the HTTP response.
async fn send_json(app: Router, method: Method, uri: &str, payload: Value) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(payload.to_string()))
        .expect("Could not build HTTP request");

    let response = app.oneshot(request).await.expect("HTTP request failed");

    let status = response.status();

    let body = to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("Could not read HTTP response body");

    let json = serde_json::from_slice(&body).unwrap_or(Value::Null);

    (status, json)
}

/// Gửi request đăng ký tài khoản.
/// Send a user registration request.
async fn send_register(
    app: Router,
    username: &str,
    email: &str,
    password: &str,
) -> (StatusCode, Value) {
    send_json(
        app,
        Method::POST,
        "/api/auth/register",
        json!({
            "username": username,
            "email": email,
            "password": password
        }),
    )
    .await
}

/// Gửi request đăng nhập.
/// Send a login request.
async fn send_login(app: Router, username: &str, password: &str) -> (StatusCode, Value) {
    send_json(
        app,
        Method::POST,
        "/api/auth/login",
        json!({
            "username": username,
            "password": password
        }),
    )
    .await
}

/// Gửi request refresh token qua HTTP adapter production.
/// Send a refresh-token request through the production HTTP adapter.
async fn send_refresh(app: Router, refresh_token: &str) -> (StatusCode, Value) {
    send_json(
        app,
        Method::POST,
        "/api/auth/refresh",
        json!({ "refresh_token": refresh_token }),
    )
    .await
}

/// Tạo username và email riêng biệt cho mỗi test.
/// Generate unique username and email for each test.
fn unique_credentials(prefix: &str) -> (String, String) {
    let suffix = Uuid::new_v4().simple().to_string();

    (
        format!("{prefix}_{suffix}"),
        format!("{suffix}@example.test"),
    )
}

/// Đếm số refresh token của một user.
/// Count refresh tokens belonging to a user.
async fn refresh_token_count(pool: &MySqlPool, user_id: u64) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM refresh_tokens WHERE user_id = ?")
        .bind(user_id)
        .fetch_one(pool)
        .await
        .expect("Could not count refresh tokens")
}

/// Xóa refresh token, role assignment và user do test tạo.
/// Delete refresh tokens, role assignments, and the test user.
async fn cleanup_user(pool: &MySqlPool, username: &str) {
    sqlx::query(
        r#"
        DELETE FROM refresh_tokens
        WHERE user_id IN (
            SELECT id FROM users WHERE username = ?
        )
        "#,
    )
    .bind(username)
    .execute(pool)
    .await
    .expect("Could not clean up refresh tokens");

    sqlx::query(
        r#"
        DELETE FROM user_roles
        WHERE user_id IN (
            SELECT id FROM users WHERE username = ?
        )
        "#,
    )
    .bind(username)
    .execute(pool)
    .await
    .expect("Could not clean up user roles");

    sqlx::query("DELETE FROM users WHERE username = ?")
        .bind(username)
        .execute(pool)
        .await
        .expect("Could not clean up test user");
}

#[tokio::test]
async fn login_should_return_access_and_refresh_tokens() {
    let test = create_test_app().await;
    let (username, email) = unique_credentials("login_refresh");
    let password = "StrongPassword123!";

    let (register_status, _) = send_register(test.app.clone(), &username, &email, password).await;

    assert_eq!(register_status, StatusCode::CREATED);

    let (status, body) = send_login(test.app.clone(), &username, password).await;

    assert_eq!(status, StatusCode::OK);

    assert!(
        body["access_token"]
            .as_str()
            .is_some_and(|token| !token.is_empty())
    );

    assert!(
        body["refresh_token"]
            .as_str()
            .is_some_and(|token| !token.is_empty())
    );

    assert_eq!(body["token_type"], "Bearer");
    assert_eq!(body["expires_in"], 900);
    assert_eq!(body["refresh_expires_in"], 604800);

    cleanup_user(&test.pool, &username).await;
}

#[tokio::test]
async fn login_should_store_only_refresh_token_hash() {
    let test = create_test_app().await;
    let (username, email) = unique_credentials("login_refresh_hash");
    let password = "StrongPassword123!";

    let (register_status, register_body) =
        send_register(test.app.clone(), &username, &email, password).await;

    assert_eq!(register_status, StatusCode::CREATED);

    let user_id = register_body["id"].as_u64().unwrap();

    let (status, body) = send_login(test.app.clone(), &username, password).await;

    assert_eq!(status, StatusCode::OK);

    let raw_refresh_token = body["refresh_token"]
        .as_str()
        .expect("Refresh token must be returned");

    let expected_hash = hash_refresh_token(raw_refresh_token);

    let stored_hash: String =
        sqlx::query_scalar("SELECT token_hash FROM refresh_tokens WHERE user_id = ?")
            .bind(user_id)
            .fetch_one(&test.pool)
            .await
            .expect("Refresh token hash must be stored");

    assert_eq!(stored_hash, expected_hash);
    assert_ne!(stored_hash, raw_refresh_token);
    assert_eq!(refresh_token_count(&test.pool, user_id).await, 1);

    cleanup_user(&test.pool, &username).await;
}

#[tokio::test]
async fn login_should_not_create_refresh_token_with_wrong_password() {
    let test = create_test_app().await;
    let (username, email) = unique_credentials("login_refresh_wrong_password");

    let (register_status, register_body) =
        send_register(test.app.clone(), &username, &email, "StrongPassword123!").await;

    assert_eq!(register_status, StatusCode::CREATED);

    let user_id = register_body["id"].as_u64().unwrap();

    let (status, _) = send_login(test.app.clone(), &username, "WrongPassword123!").await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(refresh_token_count(&test.pool, user_id).await, 0);

    cleanup_user(&test.pool, &username).await;
}

#[tokio::test]
async fn login_should_not_create_refresh_token_for_inactive_user() {
    let test = create_test_app().await;
    let (username, email) = unique_credentials("login_refresh_inactive");

    let (register_status, register_body) =
        send_register(test.app.clone(), &username, &email, "StrongPassword123!").await;

    assert_eq!(register_status, StatusCode::CREATED);

    let user_id = register_body["id"].as_u64().unwrap();

    sqlx::query("UPDATE users SET is_active = FALSE WHERE id = ?")
        .bind(user_id)
        .execute(&test.pool)
        .await
        .expect("Could not deactivate test user");

    let (status, _) = send_login(test.app.clone(), &username, "StrongPassword123!").await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(refresh_token_count(&test.pool, user_id).await, 0);

    cleanup_user(&test.pool, &username).await;
}

/// Verify HTTP refresh-token reuse revokes the entire token family.
/// Kiểm tra reuse refresh token qua HTTP thu hồi toàn bộ token family.
#[tokio::test]
async fn http_refresh_token_reuse_revokes_family() {
    let test = create_test_app().await;
    let (username, email) = unique_credentials("http_refresh_reuse");
    let password = "StrongPassword123!";
    let (_, register_body) = send_register(test.app.clone(), &username, &email, password).await;
    let user_id = register_body["id"].as_u64().unwrap();
    let (_, login_body) = send_login(test.app.clone(), &username, password).await;
    let first = login_body["refresh_token"].as_str().unwrap().to_string();

    let (rotated_status, rotated_body) = send_refresh(test.app.clone(), &first).await;
    assert_eq!(rotated_status, StatusCode::OK);
    let second = rotated_body["refresh_token"].as_str().unwrap().to_string();

    let (reuse_status, _) = send_refresh(test.app.clone(), &first).await;
    assert_eq!(reuse_status, StatusCode::UNAUTHORIZED);
    let active_tokens: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM refresh_tokens WHERE user_id=? AND revoked_at IS NULL",
    )
    .bind(user_id)
    .fetch_one(&test.pool)
    .await
    .unwrap();
    assert_eq!(active_tokens, 0);
    let (second_status, _) = send_refresh(test.app.clone(), &second).await;
    assert_eq!(second_status, StatusCode::UNAUTHORIZED);
    cleanup_user(&test.pool, &username).await;
}

/// Verify an inactive account cannot rotate an existing refresh token over HTTP.
/// Kiểm tra tài khoản inactive không thể rotate refresh token qua HTTP.
#[tokio::test]
async fn http_refresh_rejects_inactive_user() {
    let test = create_test_app().await;
    let (username, email) = unique_credentials("http_refresh_inactive");
    let password = "StrongPassword123!";
    let (_, register_body) = send_register(test.app.clone(), &username, &email, password).await;
    let user_id = register_body["id"].as_u64().unwrap();
    let (_, login_body) = send_login(test.app.clone(), &username, password).await;
    let refresh_token = login_body["refresh_token"].as_str().unwrap().to_string();
    UserService::new(test.pool.clone())
        .update_active_status(user_id, false)
        .await
        .unwrap();
    let (status, _) = send_refresh(test.app.clone(), &refresh_token).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let active_tokens: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM refresh_tokens WHERE user_id=? AND revoked_at IS NULL",
    )
    .bind(user_id)
    .fetch_one(&test.pool)
    .await
    .unwrap();
    assert_eq!(active_tokens, 0);
    cleanup_user(&test.pool, &username).await;
}
