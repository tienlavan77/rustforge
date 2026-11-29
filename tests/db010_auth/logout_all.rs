use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode},
};
use forgerust::{
    app_state::AppState, config::AuthSettings, modules::auth::refresh_service::RefreshTokenService,
    server::router::create_router,
};
use serde_json::{Value, json};
use sqlx::{MySqlPool, mysql::MySqlPoolOptions};
use tower::ServiceExt;
use uuid::Uuid;

/// Tạo kết nối MariaDB và chạy migrations.
/// Connect to MariaDB and run database migrations.
async fn create_test_app() -> (Router, MySqlPool) {
    dotenvy::dotenv().ok();

    let database_url = std::env::var("DATABASE_URL").expect("DATABASE_URL must be configured");

    let pool = MySqlPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await
        .expect("Could not connect to MariaDB");

    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .expect("Database migrations failed");

    let state = AppState::new(pool.clone(), test_auth_settings());
    let app = create_router(state);

    (app, pool)
}

/// Tạo cấu hình xác thực dành cho integration test.
/// Create authentication settings for integration tests.
fn test_auth_settings() -> AuthSettings {
    AuthSettings {
        jwt_secret: "integration_test_secret_at_least_32_bytes".to_string(),
        jwt_issuer: "ForgeRust".to_string(),
        jwt_audience: "ForgeRust API".to_string(),
        access_token_ttl_secs: 900,
        refresh_token_ttl_secs: 604800,
    }
}

/// Gửi JSON request đến Axum router.
/// Send a JSON request to the Axum router.
async fn send_json(app: &Router, method: Method, uri: &str, payload: Value) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(
            serde_json::to_vec(&payload).expect("Could not serialize request"),
        ))
        .expect("Could not build request");

    let response = app.clone().oneshot(request).await.expect("Request failed");

    let status = response.status();

    let body = to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("Could not read response body");

    let value = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&body).unwrap_or(Value::Null)
    };

    (status, value)
}

/// Tạo user trực tiếp trong database để kiểm thử.
/// Create a user directly in the database for testing.
async fn create_test_user(pool: &MySqlPool, suffix: &str) -> u64 {
    let username = format!("logout_all_{suffix}");
    let email = format!("{suffix}@example.test");

    let result = sqlx::query(
        r#"
        INSERT INTO users (username, email, password_hash)
        VALUES (?, ?, ?)
        "#,
    )
    .bind(username)
    .bind(email)
    .bind("integration_test_hash")
    .execute(pool)
    .await
    .expect("Could not create test user");

    result.last_insert_id()
}

/// Đếm số refresh token còn hiệu lực của user.
/// Count active refresh tokens belonging to a user.
async fn count_active_tokens(pool: &MySqlPool, user_id: u64) -> i64 {
    sqlx::query_scalar(
        r#"
        SELECT COUNT(*)
        FROM refresh_tokens
        WHERE user_id = ?
          AND revoked_at IS NULL
          AND expires_at > UTC_TIMESTAMP(6)
        "#,
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .expect("Could not count active refresh tokens")
}

/// Đếm số refresh token đã bị thu hồi của user.
/// Count revoked refresh tokens belonging to a user.
async fn count_revoked_tokens(pool: &MySqlPool, user_id: u64) -> i64 {
    sqlx::query_scalar(
        r#"
        SELECT COUNT(*)
        FROM refresh_tokens
        WHERE user_id = ?
          AND revoked_at IS NOT NULL
        "#,
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .expect("Could not count revoked refresh tokens")
}

/// Xóa dữ liệu test.
/// Clean up test data.
async fn cleanup_user(pool: &MySqlPool, user_id: u64) {
    sqlx::query("DELETE FROM refresh_tokens WHERE user_id = ?")
        .bind(user_id)
        .execute(pool)
        .await
        .expect("Could not clean up refresh tokens");

    sqlx::query("DELETE FROM user_roles WHERE user_id = ?")
        .bind(user_id)
        .execute(pool)
        .await
        .expect("Could not clean up user roles");

    sqlx::query("DELETE FROM users WHERE id = ?")
        .bind(user_id)
        .execute(pool)
        .await
        .expect("Could not clean up user");
}

mod logout_all {
    use super::*;

    /// Logout all phải thu hồi mọi session của user nhưng không ảnh hưởng user khác.
    /// Logout all must revoke every session of one user without affecting another user.
    #[tokio::test]
    async fn logout_all_revokes_all_user_sessions() {
        let (app, pool) = create_test_app().await;

        let suffix = Uuid::new_v4().simple().to_string();

        let target_user_id = create_test_user(&pool, &format!("target_{suffix}")).await;
        let other_user_id = create_test_user(&pool, &format!("other_{suffix}")).await;

        let refresh_service = RefreshTokenService::new(pool.clone(), test_auth_settings());

        // 1. Tạo hai session cho user mục tiêu.
        // Create two sessions for the target user.
        let first_session = refresh_service
            .issue(target_user_id)
            .await
            .expect("Could not issue first target token");

        let second_session = refresh_service
            .issue(target_user_id)
            .await
            .expect("Could not issue second target token");

        // 2. Tạo một session cho user khác.
        // Create one session for another user.
        let other_session = refresh_service
            .issue(other_user_id)
            .await
            .expect("Could not issue other user token");

        assert_eq!(count_active_tokens(&pool, target_user_id).await, 2);
        assert_eq!(count_active_tokens(&pool, other_user_id).await, 1);

        // 3. Gọi API logout-all bằng refresh token của user mục tiêu.
        // Call the logout-all API using the target user's refresh token.
        let (status, _) = send_json(
            &app,
            Method::POST,
            "/api/auth/logout-all",
            json!({
                "refresh_token": first_session.refresh_token
            }),
        )
        .await;

        assert_eq!(status, StatusCode::NO_CONTENT);

        // 4. Tất cả session của user mục tiêu phải bị thu hồi.
        // All sessions belonging to the target user must be revoked.
        assert_eq!(count_active_tokens(&pool, target_user_id).await, 0);
        assert_eq!(count_revoked_tokens(&pool, target_user_id).await, 2);

        // 5. Session của user khác không được bị ảnh hưởng.
        // The other user's session must remain unaffected.
        assert_eq!(count_active_tokens(&pool, other_user_id).await, 1);

        refresh_service
            .validate(&other_session.refresh_token)
            .await
            .expect("Other user's refresh token should remain valid");

        // 6. Dọn dữ liệu test.
        // Clean up test data.
        cleanup_user(&pool, target_user_id).await;
        cleanup_user(&pool, other_user_id).await;

        pool.close().await;
    }

    /// Logout all phải từ chối refresh token không hợp lệ.
    /// Logout all must reject an invalid refresh token.
    #[tokio::test]
    async fn logout_all_rejects_invalid_refresh_token() {
        let (app, pool) = create_test_app().await;

        let (status, _) = send_json(
            &app,
            Method::POST,
            "/api/auth/logout-all",
            json!({
                "refresh_token": "invalid_refresh_token"
            }),
        )
        .await;

        assert_eq!(status, StatusCode::UNAUTHORIZED);

        pool.close().await;
    }
}
