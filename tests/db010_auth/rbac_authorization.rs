use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
    middleware,
    routing::get,
};
use forgerust::{
    config::AuthSettings,
    modules::auth::middleware::{
        authenticate,
        require_role,
    },
};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde::Serialize;
use sqlx::{MySqlPool, mysql::MySqlPoolOptions};
use std::time::{SystemTime, UNIX_EPOCH};
use tower::ServiceExt;
use uuid::Uuid;

#[derive(Serialize)]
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

    let database_url =
        std::env::var("DATABASE_URL").expect("DATABASE_URL must be configured");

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

async fn create_user(pool: &MySqlPool, role_name: &str) -> u64 {
    let suffix = Uuid::new_v4().simple().to_string();
    let username = format!("rbac_{suffix}");
    let email = format!("{suffix}@example.test");

    let result = sqlx::query(
        r#"
        INSERT INTO users (username, email, password_hash, is_active)
        VALUES (?, ?, ?, 1)
        "#,
    )
    .bind(username)
    .bind(email)
    .bind("integration_test_hash")
    .execute(pool)
    .await
    .expect("Could not create test user");

    let user_id = result.last_insert_id();

    let role_id: u64 = sqlx::query_scalar(
        "SELECT id FROM roles WHERE name = ? LIMIT 1",
    )
    .bind(role_name)
    .fetch_one(pool)
    .await
    .expect("Requested role must exist");

    sqlx::query(
        "INSERT INTO user_roles (user_id, role_id) VALUES (?, ?)",
    )
    .bind(user_id)
    .bind(role_id)
    .execute(pool)
    .await
    .expect("Could not assign role");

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

async fn protected_handler() -> StatusCode {
    StatusCode::OK
}

fn create_admin_router(pool: MySqlPool, settings: AuthSettings) -> Router {
    Router::new()
        .route("/api/admin/test", get(protected_handler))
        // Authorization layer.
        .layer(middleware::from_fn_with_state(
            "Admin".to_string(),
            require_role,
        ))
        // Authentication layer must execute before authorization.
        .layer(middleware::from_fn_with_state(
            (pool, settings),
            authenticate,
        ))
}

async fn send_request(
    app: Router,
    token: Option<&str>,
) -> StatusCode {
    let mut builder = Request::builder()
        .uri("/api/admin/test")
        .method("GET");

    if let Some(token) = token {
        builder = builder.header("Authorization", format!("Bearer {token}"));
    }

    app.oneshot(
        builder
            .body(Body::empty())
            .expect("Could not build request"),
    )
    .await
    .expect("Request failed")
    .status()
}

/// Kiểm thử RBAC Authorization Middleware.
/// Test RBAC Authorization Middleware.
#[tokio::test]
async fn rbac_authorization_middleware() {
    let pool = create_test_pool().await;
    let settings = test_auth_settings();

    let user_id = create_user(&pool, "User").await;
    let admin_id = create_user(&pool, "Admin").await;

    let user_token = create_access_token(user_id, &settings);
    let admin_token = create_access_token(admin_id, &settings);

    let app = create_admin_router(pool.clone(), settings);

    // User thường không được truy cập Admin endpoint.
    // A regular user must not access the Admin endpoint.
    let status = send_request(app.clone(), Some(&user_token)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Admin được phép truy cập.
    // Admin is allowed to access the endpoint.
    let status = send_request(app.clone(), Some(&admin_token)).await;
    assert_eq!(status, StatusCode::OK);

    // Không có token phải nhận 401.
    // Missing token must return 401.
    let status = send_request(app, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Dọn dữ liệu test.
    // Clean up test data.
    for user_id in [user_id, admin_id] {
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