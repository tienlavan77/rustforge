//! Authentication middleware integration against persisted role keys.
//! Kiểm thử middleware xác thực với role key đã lưu trong database.

use axum::{
    Extension, Json, Router,
    body::Body,
    http::{Request, StatusCode},
    middleware,
    routing::get,
};
use forgerust::{
    config::AuthSettings,
    modules::auth::middleware::{AuthenticatedUser, authenticate},
};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::{MySqlPool, mysql::MySqlPoolOptions};
use std::time::{SystemTime, UNIX_EPOCH};
use tower::ServiceExt;
use uuid::Uuid;

#[derive(Debug, Serialize)]
struct TestClaims {
    sub: String,
    jti: String,
    iss: String,
    aud: String,
    iat: usize,
    exp: usize,
}

fn test_auth_settings() -> AuthSettings {
    AuthSettings {
        jwt_secret: "integration_test_secret_at_least_32_bytes".to_string(),
        jwt_issuer: "ForgeRust".to_string(),
        jwt_audience: "ForgeRust API".to_string(),
        access_token_ttl_secs: 900,
        refresh_token_ttl_secs: 604800,
    }
}

async fn create_test_pool() -> MySqlPool {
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

    pool
}

async fn create_test_user(pool: &MySqlPool, active: bool) -> u64 {
    let suffix = Uuid::new_v4().simple().to_string();
    let username = format!("middleware_{suffix}");
    let email = format!("{suffix}@example.test");

    let result = sqlx::query(
        r#"
        INSERT INTO users (username, email, password_hash, is_active)
        VALUES (?, ?, ?, ?)
        "#,
    )
    .bind(username)
    .bind(email)
    .bind("integration_test_hash")
    .bind(active)
    .execute(pool)
    .await
    .expect("Could not create test user");

    let user_id = result.last_insert_id();

    let role_id: u64 = sqlx::query_scalar("SELECT id FROM roles WHERE name = 'user' LIMIT 1")
        .fetch_one(pool)
        .await
        .expect("Default user role must exist");

    sqlx::query("INSERT INTO user_roles (user_id, role_id) VALUES (?, ?)")
        .bind(user_id)
        .bind(role_id)
        .execute(pool)
        .await
        .expect("Could not assign user role");

    user_id
}

fn create_access_token(user_id: u64, settings: &AuthSettings) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("System clock error")
        .as_secs() as usize;

    let claims = TestClaims {
        sub: user_id.to_string(),
        jti: Uuid::new_v4().to_string(),
        iss: settings.jwt_issuer.clone(),
        aud: settings.jwt_audience.clone(),
        iat: now,
        exp: now + settings.access_token_ttl_secs as usize,
    };

    encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &EncodingKey::from_secret(settings.jwt_secret.as_bytes()),
    )
    .expect("Could not create test access token")
}

async fn protected_handler(Extension(user): Extension<AuthenticatedUser>) -> Json<Value> {
    Json(json!({
        "user_id": user.id,
        "username": user.username,
        "email": user.email,
        "roles": user.roles,
    }))
}

fn create_test_router(pool: MySqlPool, settings: AuthSettings) -> Router {
    Router::new()
        .route("/protected", get(protected_handler))
        .layer(middleware::from_fn_with_state(
            (pool, settings),
            authenticate,
        ))
}

async fn send_request(app: Router, token: Option<&str>) -> (StatusCode, Value) {
    let mut builder = Request::builder().uri("/protected").method("GET");

    if let Some(token) = token {
        builder = builder.header("Authorization", format!("Bearer {token}"));
    }

    let response = app
        .oneshot(
            builder
                .body(Body::empty())
                .expect("Could not build request"),
        )
        .await
        .expect("Request failed");

    let status = response.status();

    let body = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("Could not read response body");

    let value = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&body).expect("Response body must be valid JSON")
    };

    (status, value)
}

/// Kiểm thử Access Token middleware.
/// Test Access Token authentication middleware.
#[tokio::test]
async fn access_token_authentication_middleware() {
    let pool = create_test_pool().await;
    let settings = test_auth_settings();

    // 1. Tạo user đang active.
    // Create an active user.
    let active_user_id = create_test_user(&pool, true).await;

    // 2. Tạo Access Token hợp lệ.
    // Generate a valid Access Token.
    let valid_token = create_access_token(active_user_id, &settings);

    let app = create_test_router(pool.clone(), settings.clone());

    // 3. Token hợp lệ phải được chấp nhận.
    // A valid token must be accepted.
    let (status, body) = send_request(app.clone(), Some(&valid_token)).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["user_id"], active_user_id);
    assert!(
        body["username"]
            .as_str()
            .unwrap()
            .starts_with("middleware_")
    );
    assert_eq!(body["roles"], json!(["user"]));

    // 4. Không có token phải bị từ chối.
    // Missing token must be rejected.
    let (status, _) = send_request(app.clone(), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // 5. Token không hợp lệ phải bị từ chối.
    // Invalid token must be rejected.
    let (status, _) = send_request(app.clone(), Some("invalid.token.value")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // 6. User inactive không được xác thực.
    // An inactive user must not be authenticated.
    let inactive_user_id = create_test_user(&pool, false).await;
    let inactive_token = create_access_token(inactive_user_id, &settings);

    let (status, _) = send_request(app, Some(&inactive_token)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // 7. Dọn dữ liệu test.
    // Clean up test data.
    for user_id in [active_user_id, inactive_user_id] {
        sqlx::query("DELETE FROM user_roles WHERE user_id = ?")
            .bind(user_id)
            .execute(&pool)
            .await
            .expect("Could not clean up user roles");

        sqlx::query("DELETE FROM refresh_tokens WHERE user_id = ?")
            .bind(user_id)
            .execute(&pool)
            .await
            .expect("Could not clean up refresh tokens");

        sqlx::query("DELETE FROM users WHERE id = ?")
            .bind(user_id)
            .execute(&pool)
            .await
            .expect("Could not clean up test user");
    }

    pool.close().await;
}
