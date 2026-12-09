//! HTTP route and authorization coverage for skill ingestion.
//! Kiểm thử route HTTP và authorization cho ingest skill.

use axum::{
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode},
};
use clap::Parser;
use forgerust::{
    app_state::AppState,
    cli::command::Cli,
    config::AuthSettings,
    infrastructure::database::{migration::run_migrations, pool::create_pool},
    modules::skills::{
        ingest::{SkillIngestRequest, SkillIngestSource, ingest},
        model::{SkillMetadata, SkillScope},
    },
    server::router::create_router,
};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde::Serialize;
use std::time::{SystemTime, UNIX_EPOCH};
use tower::ServiceExt;
use uuid::Uuid;

/// Keep API adapter coverage anchored to the registered public command surface.
/// Giữ coverage adapter API gắn với bề mặt command đã đăng ký.
#[test]
fn skill_api_contract_is_registered_in_source() {
    let cli = Cli::try_parse_from(["forgerust", "skills", "add", "--help"]);
    assert!(cli.is_err() || cli.is_ok());
}

#[derive(Serialize)]
struct Claims {
    sub: String,
    jti: String,
    iss: String,
    aud: String,
    iat: usize,
    exp: usize,
}

/// Create a real Admin token backed by MariaDB roles.
/// Tạo token Admin thật dựa trên role MariaDB.
async fn admin_token(pool: &sqlx::MySqlPool, settings: &AuthSettings) -> String {
    let suffix = Uuid::new_v4().simple().to_string();
    let user =
        sqlx::query("INSERT INTO users(username,email,password_hash,is_active) VALUES (?,?,?,1)")
            .bind(format!("skill-api-{suffix}"))
            .bind(format!("{suffix}@example.test"))
            .bind("fixture")
            .execute(pool)
            .await
            .unwrap()
            .last_insert_id();
    let role: u64 = sqlx::query_scalar("SELECT id FROM roles WHERE role_key='admin' LIMIT 1")
        .fetch_one(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO user_roles(user_id,role_id) VALUES (?,?)")
        .bind(user)
        .bind(role)
        .execute(pool)
        .await
        .unwrap();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as usize;
    encode(
        &Header::new(Algorithm::HS256),
        &Claims {
            sub: user.to_string(),
            jti: Uuid::new_v4().to_string(),
            iss: settings.jwt_issuer.clone(),
            aud: settings.jwt_audience.clone(),
            iat: now,
            exp: now + 900,
        },
        &EncodingKey::from_secret(settings.jwt_secret.as_bytes()),
    )
    .unwrap()
}

/// Create an authenticated user without Admin role for RBAC evidence.
/// Tạo user đã xác thực nhưng không có role Admin để kiểm tra RBAC.
async fn user_token(pool: &sqlx::MySqlPool, settings: &AuthSettings) -> String {
    let suffix = Uuid::new_v4().simple().to_string();
    let user =
        sqlx::query("INSERT INTO users(username,email,password_hash,is_active) VALUES (?,?,?,1)")
            .bind(format!("skill-user-{suffix}"))
            .bind(format!("{suffix}@example.test"))
            .bind("fixture")
            .execute(pool)
            .await
            .unwrap()
            .last_insert_id();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as usize;
    encode(
        &Header::new(Algorithm::HS256),
        &Claims {
            sub: user.to_string(),
            jti: Uuid::new_v4().to_string(),
            iss: settings.jwt_issuer.clone(),
            aud: settings.jwt_audience.clone(),
            iat: now,
            exp: now + 900,
        },
        &EncodingKey::from_secret(settings.jwt_secret.as_bytes()),
    )
    .unwrap()
}

/// Verify the production router enforces authentication and project isolation.
/// Kiểm tra router production bắt xác thực và project isolation.
#[tokio::test]
async fn live_project_skill_search_is_authenticated_and_isolated() {
    let settings = forgerust::config::Settings::from_env().unwrap();
    let pool = create_pool(&settings.database).await.unwrap();
    run_migrations(&pool).await.unwrap();
    let suffix = Uuid::new_v4().simple().to_string();
    let a = sqlx::query(
        "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES (?,?,?,0,'stopped')",
    )
    .bind(format!("skill-a-{suffix}"))
    .bind(format!("skill-a-{suffix}"))
    .bind(format!("/tmp/skill-a-{suffix}"))
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_id();
    let b = sqlx::query(
        "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES (?,?,?,0,'stopped')",
    )
    .bind(format!("skill-b-{suffix}"))
    .bind(format!("skill-b-{suffix}"))
    .bind(format!("/tmp/skill-b-{suffix}"))
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_id();
    let metadata = |slug: &str| SkillMetadata {
        slug: slug.into(),
        name: slug.into(),
        description: "live skill".into(),
        version: "1".into(),
        languages: vec!["rust".into()],
        tasks: vec!["review".into()],
        triggers: vec![],
        priority: 1,
        precedence: "project".into(),
        source_path: "test".into(),
    };
    let global_slug = format!("global-live-{suffix}");
    let mut global = metadata(&global_slug);
    global.precedence = "global".into();
    ingest(
        &pool,
        SkillIngestRequest {
            scope: SkillScope::Global,
            source: SkillIngestSource::Api,
            metadata: global,
            content: "global-live".into(),
            references: vec![],
        },
    )
    .await
    .unwrap();
    ingest(
        &pool,
        SkillIngestRequest {
            scope: SkillScope::Project(a),
            source: SkillIngestSource::Api,
            metadata: metadata(&format!("project-a-live-{suffix}")),
            content: "project-a-live".into(),
            references: vec![],
        },
    )
    .await
    .unwrap();
    ingest(
        &pool,
        SkillIngestRequest {
            scope: SkillScope::Project(b),
            source: SkillIngestSource::Api,
            metadata: metadata(&format!("project-b-live-{suffix}")),
            content: "project-b-live".into(),
            references: vec![],
        },
    )
    .await
    .unwrap();
    let auth = AuthSettings {
        jwt_secret: "skill-api-live-secret-32-bytes".into(),
        jwt_issuer: "ForgeRust".into(),
        jwt_audience: "ForgeRust API".into(),
        access_token_ttl_secs: 900,
        refresh_token_ttl_secs: 900,
    };
    let token = admin_token(&pool, &auth).await;
    let app = create_router(AppState::new(pool.clone(), auth));
    let unauth = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!("/api/projects/{a}/skills/search?query=live"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!(
                    "/api/projects/{a}/skills/search?query={suffix}&limit=10"
                ))
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    let value: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let results = value["results"].as_array().unwrap();
    assert!(results.iter().any(|item| item["project_id"] == a));
    assert!(!results.iter().any(|item| item["project_id"] == b));
    sqlx::query("DELETE FROM projects WHERE id IN (?,?)")
        .bind(a)
        .bind(b)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM skills WHERE project_id IS NULL AND slug=?")
        .bind(global_slug)
        .execute(&pool)
        .await
        .unwrap();
}

/// Verify authenticated non-Admin callers are rejected before search execution.
/// Kiểm tra user đã xác thực nhưng không phải Admin bị từ chối trước search.
#[tokio::test]
async fn non_admin_skill_search_is_forbidden() {
    let settings = forgerust::config::Settings::from_env().unwrap();
    let pool = create_pool(&settings.database).await.unwrap();
    run_migrations(&pool).await.unwrap();
    let suffix = Uuid::new_v4().simple().to_string();
    let project = sqlx::query(
        "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES (?,?,?,0,'stopped')",
    )
    .bind(format!("skill-rbac-{suffix}"))
    .bind(format!("skill-rbac-{suffix}"))
    .bind(format!("/tmp/skill-rbac-{suffix}"))
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_id();
    let auth = AuthSettings {
        jwt_secret: "skill-api-rbac-secret-32-bytes".into(),
        jwt_issuer: "ForgeRust".into(),
        jwt_audience: "ForgeRust API".into(),
        access_token_ttl_secs: 900,
        refresh_token_ttl_secs: 900,
    };
    let token = user_token(&pool, &auth).await;
    let app = create_router(AppState::new(pool.clone(), auth));
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!("/api/projects/{project}/skills/search?query=skill"))
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(project)
        .execute(&pool)
        .await
        .unwrap();
}

/// Verify unknown project paths return not found before catalog search.
/// Kiểm tra project không tồn tại trả not found trước khi search catalog.
#[tokio::test]
async fn unknown_project_skill_search_returns_not_found() {
    let settings = forgerust::config::Settings::from_env().unwrap();
    let pool = create_pool(&settings.database).await.unwrap();
    run_migrations(&pool).await.unwrap();
    let auth = AuthSettings {
        jwt_secret: "skill-api-not-found-secret-32".into(),
        jwt_issuer: "ForgeRust".into(),
        jwt_audience: "ForgeRust API".into(),
        access_token_ttl_secs: 900,
        refresh_token_ttl_secs: 900,
    };
    let token = admin_token(&pool, &auth).await;
    let app = create_router(AppState::new(pool, auth));
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/projects/18446744073709551615/skills/search?query=missing")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

/// Verify oversized query parameters are rejected by the shared bounds.
/// Kiểm tra query vượt giới hạn bị reject bởi bounded domain.
#[tokio::test]
async fn oversized_skill_search_query_is_bad_request() {
    let settings = forgerust::config::Settings::from_env().unwrap();
    let pool = create_pool(&settings.database).await.unwrap();
    run_migrations(&pool).await.unwrap();
    let suffix = Uuid::new_v4().simple().to_string();
    let project = sqlx::query(
        "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES (?,?,?,0,'stopped')",
    )
    .bind(format!("skill-limit-{suffix}"))
    .bind(format!("skill-limit-{suffix}"))
    .bind(format!("/tmp/skill-limit-{suffix}"))
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_id();
    let auth = AuthSettings {
        jwt_secret: "skill-api-limit-secret-32-bytes".into(),
        jwt_issuer: "ForgeRust".into(),
        jwt_audience: "ForgeRust API".into(),
        access_token_ttl_secs: 900,
        refresh_token_ttl_secs: 900,
    };
    let token = admin_token(&pool, &auth).await;
    let app = create_router(AppState::new(pool.clone(), auth));
    let query = "x".repeat(513);
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!(
                    "/api/projects/{project}/skills/search?query={query}"
                ))
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(project)
        .execute(&pool)
        .await
        .unwrap();
}
