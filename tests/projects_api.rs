use axum::{
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode},
};
use forgerust::{
    app_state::AppState, config::AuthSettings, infrastructure::database::migration::run_migrations,
    server::router::create_router,
};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::{MySqlPool, mysql::MySqlPoolOptions};
use std::{
    env,
    time::{SystemTime, UNIX_EPOCH},
};
use tower::ServiceExt;
use uuid::Uuid;

#[derive(Serialize)]
struct Claims {
    sub: String,
    jti: String,
    iss: String,
    aud: String,
    iat: usize,
    exp: usize,
}

fn settings() -> AuthSettings {
    AuthSettings {
        jwt_secret: "project-crud-integration-secret-32-bytes".into(),
        jwt_issuer: "ForgeRust".into(),
        jwt_audience: "ForgeRust API".into(),
        access_token_ttl_secs: 900,
        refresh_token_ttl_secs: 604800,
    }
}

async fn pool() -> MySqlPool {
    dotenvy::dotenv().ok();
    let url = env::var("DATABASE_URL").expect("DATABASE_URL is required");
    let pool = MySqlPoolOptions::new()
        .max_connections(5)
        .connect(&url)
        .await
        .expect("database connection failed");
    run_migrations(&pool).await.expect("migrations failed");
    pool
}

async fn admin_token(pool: &MySqlPool, settings: &AuthSettings) -> (u64, String) {
    let suffix = Uuid::new_v4().simple().to_string();
    let result = sqlx::query("INSERT INTO users (username, email, password_hash, is_active) VALUES (?, ?, 'integration', 1)")
        .bind(format!("project_crud_{suffix}"))
        .bind(format!("{suffix}@example.test"))
        .execute(pool).await.expect("user insert failed");
    let user_id = result.last_insert_id();
    let role_id: u64 = sqlx::query_scalar("SELECT id FROM roles WHERE role_key = 'admin' LIMIT 1")
        .fetch_one(pool)
        .await
        .expect("admin role missing");
    sqlx::query("INSERT INTO user_roles (user_id, role_id) VALUES (?, ?)")
        .bind(user_id)
        .bind(role_id)
        .execute(pool)
        .await
        .expect("role assignment failed");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as usize;
    let claims = Claims {
        sub: user_id.to_string(),
        jti: Uuid::new_v4().to_string(),
        iss: settings.jwt_issuer.clone(),
        aud: settings.jwt_audience.clone(),
        iat: now,
        exp: now + 900,
    };
    let token = encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &EncodingKey::from_secret(settings.jwt_secret.as_bytes()),
    )
    .unwrap();
    (user_id, token)
}

async fn request(
    app: &axum::Router,
    method: Method,
    uri: &str,
    token: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("Authorization", format!("Bearer {token}"));
    let body = match body {
        Some(value) => {
            builder = builder.header("Content-Type", "application/json");
            Body::from(value.to_string())
        }
        None => Body::empty(),
    };
    let response = app
        .clone()
        .oneshot(builder.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    };
    (status, value)
}

#[tokio::test]
async fn project_crud_lifecycle() {
    let pool = pool().await;
    let settings = settings();
    let (user_id, token) = admin_token(&pool, &settings).await;
    let app = create_router(AppState::new(pool.clone(), settings));
    let suffix = Uuid::new_v4().simple().to_string();
    let root = format!("/tmp/forgerust-project-test-{suffix}");
    std::fs::create_dir_all(&root).unwrap();
    let payload = json!({"name": format!("Project CRUD {suffix}"), "slug": format!("project-crud-{suffix}"), "root_path": root, "description": "before", "language": "rust"});

    let (status, created) =
        request(&app, Method::POST, "/api/projects", &token, Some(payload)).await;
    assert_eq!(status, StatusCode::CREATED);
    let id = created["id"].as_u64().unwrap();

    let (status, fetched) = request(
        &app,
        Method::GET,
        &format!("/api/projects/{id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fetched["description"], "before");

    let (status, updated) = request(
        &app,
        Method::PUT,
        &format!("/api/projects/{id}"),
        &token,
        Some(json!({"description":"after"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["description"], "after");
    assert_eq!(updated["language"], "rust");

    let (status, _) = request(
        &app,
        Method::DELETE,
        &format!("/api/projects/{id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = request(
        &app,
        Method::GET,
        &format!("/api/projects/{id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    sqlx::query("DELETE FROM user_roles WHERE user_id = ?")
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM users WHERE id = ?")
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;
}
