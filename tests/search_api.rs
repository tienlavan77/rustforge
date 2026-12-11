//! HTTP contract tests for the authenticated project search endpoint.
//! Test contract HTTP cho endpoint search project đã xác thực.

use axum::{
    body::Body,
    body::to_bytes,
    http::{Method, Request, StatusCode},
};
use forgerust::{
    app_state::AppState,
    config::AuthSettings,
    infrastructure::database::{migration::run_migrations, pool::create_pool},
    modules::{
        code_index::{
            file_scanner::parse_scanned_file, graph_reconciliation::reconcile_project,
            index_repository::replace_file, parser_registry::ParserRegistry, scope::CodeIndexScope,
        },
        files::checksum,
    },
    server::router::create_router,
};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde::Serialize;
use serde_json::Value;
use sqlx::MySqlPool;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use tower::ServiceExt;
use uuid::Uuid;

/// Return deterministic authentication settings for the API fixture.
/// Trả cấu hình xác thực deterministic cho fixture API.
fn auth_settings() -> AuthSettings {
    AuthSettings {
        jwt_secret: "phase3-search-api-secret-32-bytes".into(),
        jwt_issuer: "ForgeRust".into(),
        jwt_audience: "ForgeRust API".into(),
        access_token_ttl_secs: 900,
        refresh_token_ttl_secs: 900,
    }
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

/// Create an administrator token backed by the real roles tables.
/// Tạo token administrator dựa trên bảng roles thật.
async fn admin_token(pool: &MySqlPool, settings: &AuthSettings) -> String {
    let suffix = Uuid::new_v4().simple().to_string();
    let id = sqlx::query(
        "INSERT INTO users (username,email,password_hash,is_active) VALUES (?,?, 'integration',1)",
    )
    .bind(format!("phase3_{suffix}"))
    .bind(format!("{suffix}@example.test"))
    .execute(pool)
    .await
    .unwrap()
    .last_insert_id();
    let role: u64 = sqlx::query_scalar("SELECT id FROM roles WHERE role_key='admin' LIMIT 1")
        .fetch_one(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO user_roles(user_id,role_id) VALUES (?,?)")
        .bind(id)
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
            sub: id.to_string(),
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

/// Create an authenticated user without the Admin role for RBAC denial coverage.
/// Tạo user đã xác thực nhưng không có role Admin để kiểm tra RBAC từ chối.
async fn user_token(pool: &MySqlPool, settings: &AuthSettings) -> String {
    let suffix = Uuid::new_v4().simple().to_string();
    let id = sqlx::query(
        "INSERT INTO users (username,email,password_hash,is_active) VALUES (?,?, 'integration',1)",
    )
    .bind(format!("phase3_user_{suffix}"))
    .bind(format!("{suffix}@example.test"))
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
            sub: id.to_string(),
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

/// Verify authenticated HTTP search returns the same domain JSON as CLI search.
/// Kiểm tra HTTP search trả domain JSON tương đương CLI search.
#[tokio::test]
async fn project_search_http_contract_is_authenticated_and_bounded() {
    let settings = forgerust::config::Settings::from_env().unwrap();
    let pool = create_pool(&settings.database).await.unwrap();
    run_migrations(&pool).await.unwrap();
    let auth = auth_settings();
    let name = format!("phase3-search-{}", Uuid::new_v4().simple());
    let project_id = sqlx::query("INSERT INTO projects(name,slug,root_path) VALUES (?,?,?)")
        .bind(&name)
        .bind(&name)
        .bind(format!("/tmp/{name}"))
        .execute(&pool)
        .await
        .unwrap()
        .last_insert_id();
    let files = forgerust::modules::files::service::FileService::new(pool.clone());
    files.create_project_root(project_id).await.unwrap();
    let scope = CodeIndexScope::new(project_id).unwrap();
    let source = b"pub fn register_user() {}";
    let scanned = parse_scanned_file(
        &ParserRegistry::with_supported_languages(),
        "src/auth.rs",
        checksum::calculate(source),
        source,
    )
    .unwrap();
    replace_file(scope, &pool, &scanned).await.unwrap();
    sqlx::query("UPDATE code_index_metadata SET status='ready',index_version=1 WHERE project_id=?")
        .bind(project_id)
        .execute(&pool)
        .await
        .unwrap();
    let token = admin_token(&pool, &auth).await;
    let app = create_router(AppState::new(pool.clone(), auth));
    let unauthorized = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!("/api/projects/{project_id}/search?q=register"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauthorized.status(), StatusCode::UNAUTHORIZED);
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!(
                    "/api/projects/{project_id}/search?q=register%20user&limit=10"
                ))
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(body["project_id"].as_u64(), Some(project_id));
    assert!(body["results"].is_array());
    assert!(body["results"][0]["related"].is_array());
    assert_eq!(body["results"][0]["start_line"], 1);
    assert_eq!(body["results"][0]["end_line"], 1);
    let invalid = app_search_status(project_id, pool.clone(), &token, "limit=0").await;
    assert_eq!(invalid, StatusCode::BAD_REQUEST);
    assert_eq!(
        app_search_status(project_id, pool.clone(), &token, "limit=51").await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        app_search_status(project_id, pool.clone(), &token, "related_limit=51").await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        app_search_status(project_id, pool.clone(), &token, "relation=unknown").await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        app_search_status(
            project_id,
            pool.clone(),
            &token,
            &format!("q={}", "x".repeat(513))
        )
        .await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        app_search_status(project_id, pool.clone(), &token, "q=%20%20").await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        app_search_status(project_id, pool.clone(), &token, "path=../private").await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        app_search_status(project_id, pool.clone(), &token, "path=%2Fetc").await,
        StatusCode::BAD_REQUEST
    );
    let empty = app_search_status(project_id, pool.clone(), &token, "q=does-not-exist").await;
    assert_eq!(empty, StatusCode::OK);
    files.remove_project_root(project_id).await.unwrap();
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(project_id)
        .execute(&pool)
        .await
        .unwrap();
}

/// Verify the CLI process and HTTP adapter return the same domain response.
/// Kiểm tra CLI process và HTTP adapter trả cùng domain response.
#[tokio::test]
async fn cli_and_http_search_have_domain_parity() {
    let settings = forgerust::config::Settings::from_env().unwrap();
    let pool = create_pool(&settings.database).await.unwrap();
    run_migrations(&pool).await.unwrap();
    let auth = auth_settings();
    let name = format!("phase3-parity-{}", Uuid::new_v4().simple());
    let root = std::env::current_dir()
        .unwrap()
        .join(".forgerust/tmp")
        .join(&name);
    let project_id = sqlx::query("INSERT INTO projects(name,slug,root_path) VALUES (?,?,?)")
        .bind(&name)
        .bind(&name)
        .bind(root.to_str().unwrap())
        .execute(&pool)
        .await
        .unwrap()
        .last_insert_id();
    let files = forgerust::modules::files::service::FileService::new(pool.clone());
    files.create_project_root(project_id).await.unwrap();
    files
        .write_file(
            project_id,
            ".forgerust/project.json",
            serde_json::json!({"id":project_id}).to_string().as_bytes(),
            None,
        )
        .await
        .unwrap();
    let scope = CodeIndexScope::new(project_id).unwrap();
    let source = b"pub fn register_user() {}";
    let scanned = parse_scanned_file(
        &ParserRegistry::with_supported_languages(),
        "src/auth.rs",
        checksum::calculate(source),
        source,
    )
    .unwrap();
    replace_file(scope, &pool, &scanned).await.unwrap();
    sqlx::query("UPDATE code_index_metadata SET status='ready',index_version=1 WHERE project_id=?")
        .bind(project_id)
        .execute(&pool)
        .await
        .unwrap();
    let token = admin_token(&pool, &auth).await;
    let cli = Command::new(env!("CARGO_BIN_EXE_forgerust"))
        .env("FORGERUST_DATABASE_URL", &settings.database.url)
        .args([
            "project",
            "search",
            "--project-id",
            &project_id.to_string(),
            "--query",
            "register user",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        cli.status.success(),
        "{}",
        String::from_utf8_lossy(&cli.stderr)
    );
    let cli_json: Value = serde_json::from_slice(&cli.stdout).unwrap();
    let app = create_router(AppState::new(pool.clone(), auth));
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!(
                    "/api/projects/{project_id}/search?q=register%20user"
                ))
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let http_json: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(cli_json, http_json);
    files.remove_project_root(project_id).await.unwrap();
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(project_id)
        .execute(&pool)
        .await
        .unwrap();
}

/// Verify CLI and authenticated HTTP search expose identical tests-relation semantics.
/// Kiểm tra CLI và HTTP đã xác thực trả semantics quan hệ tests giống nhau.
#[tokio::test]
async fn cli_and_http_tests_relation_parity() {
    let settings = forgerust::config::Settings::from_env().unwrap();
    let pool = create_pool(&settings.database).await.unwrap();
    run_migrations(&pool).await.unwrap();
    let auth = auth_settings();
    let name = format!("phase4-r30-tests-parity-{}", Uuid::new_v4().simple());
    let root = std::env::current_dir()
        .unwrap()
        .join(".forgerust/tmp")
        .join(&name);
    let project_id = sqlx::query("INSERT INTO projects(name,slug,root_path) VALUES (?,?,?)")
        .bind(&name)
        .bind(&name)
        .bind(root.to_str().unwrap())
        .execute(&pool)
        .await
        .unwrap()
        .last_insert_id();
    let files = forgerust::modules::files::service::FileService::new(pool.clone());
    files.create_project_root(project_id).await.unwrap();
    files
        .write_file(
            project_id,
            ".forgerust/project.json",
            serde_json::json!({"id":project_id}).to_string().as_bytes(),
            None,
        )
        .await
        .unwrap();
    let scope = CodeIndexScope::new(project_id).unwrap();
    let registry = ParserRegistry::with_supported_languages();
    for (path, source) in [
        ("src/auth.rs", b"pub fn register() {}".as_slice()),
        (
            "tests/auth.rs",
            b"#[forgerust_test = \"src/auth.rs\"]\n#[test]\nfn register_test() {}".as_slice(),
        ),
    ] {
        let scanned =
            parse_scanned_file(&registry, path, checksum::calculate(source), source).unwrap();
        replace_file(scope, &pool, &scanned).await.unwrap();
    }
    reconcile_project(&pool, scope).await.unwrap();
    let token = admin_token(&pool, &auth).await;
    let cli = Command::new(env!("CARGO_BIN_EXE_forgerust"))
        .env("FORGERUST_DATABASE_URL", &settings.database.url)
        .args([
            "project",
            "search",
            "--project-id",
            &project_id.to_string(),
            "--query",
            "register",
            "--include-related",
            "--relation",
            "tests",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        cli.status.success(),
        "{}",
        String::from_utf8_lossy(&cli.stderr)
    );
    let cli_json: Value = serde_json::from_slice(&cli.stdout).unwrap();
    let app = create_router(AppState::new(pool.clone(), auth));
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!(
                    "/api/projects/{project_id}/search?q=register&include_related=true&relation=tests"
                ))
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let http_json: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(cli_json, http_json);
    let related = http_json["results"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|result| result["related"].as_array().into_iter().flatten())
        .collect::<Vec<_>>();
    assert!(related.iter().any(|edge| edge["relation"] == "tests"));
    assert!(
        related
            .iter()
            .all(|edge| edge["resolution_status"] == "resolved")
    );
    files.remove_project_root(project_id).await.unwrap();
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(project_id)
        .execute(&pool)
        .await
        .unwrap();
}

/// Verify project scope prevents an administrator search from returning another project's rows.
/// Kiểm tra project scope không trả row của project khác dù cùng quyền administrator.
#[tokio::test]
async fn project_search_does_not_cross_project_scope() {
    let settings = forgerust::config::Settings::from_env().unwrap();
    let pool = create_pool(&settings.database).await.unwrap();
    run_migrations(&pool).await.unwrap();
    let auth = auth_settings();
    let suffix = Uuid::new_v4().simple().to_string();
    let a = sqlx::query("INSERT INTO projects(name,slug,root_path) VALUES (?,?,?)")
        .bind(format!("scope-a-{suffix}"))
        .bind(format!("scope-a-{suffix}"))
        .bind(format!("/tmp/a-{suffix}"))
        .execute(&pool)
        .await
        .unwrap()
        .last_insert_id();
    let b = sqlx::query("INSERT INTO projects(name,slug,root_path) VALUES (?,?,?)")
        .bind(format!("scope-b-{suffix}"))
        .bind(format!("scope-b-{suffix}"))
        .bind(format!("/tmp/b-{suffix}"))
        .execute(&pool)
        .await
        .unwrap()
        .last_insert_id();
    let files = forgerust::modules::files::service::FileService::new(pool.clone());
    files.create_project_root(a).await.unwrap();
    files.create_project_root(b).await.unwrap();
    let scope = CodeIndexScope::new(b).unwrap();
    let source = b"pub fn only_in_project_b() {}";
    let scanned = parse_scanned_file(
        &ParserRegistry::with_supported_languages(),
        "src/secret.rs",
        checksum::calculate(source),
        source,
    )
    .unwrap();
    replace_file(scope, &pool, &scanned).await.unwrap();
    sqlx::query("UPDATE code_index_metadata SET status='ready',index_version=1 WHERE project_id=?")
        .bind(b)
        .execute(&pool)
        .await
        .unwrap();
    let token = admin_token(&pool, &auth).await;
    let app = create_router(AppState::new(pool.clone(), auth));
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!("/api/projects/{a}/search?q=only_in_project_b"))
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert!(body["results"].as_array().unwrap().is_empty());
    files.remove_project_root(a).await.unwrap();
    files.remove_project_root(b).await.unwrap();
    sqlx::query("DELETE FROM projects WHERE id IN (?,?)")
        .bind(a)
        .bind(b)
        .execute(&pool)
        .await
        .unwrap();
}

/// Verify an authenticated non-admin cannot access the Admin-scoped search route.
/// Kiểm tra user đã đăng nhập nhưng không phải Admin bị từ chối route search.
#[tokio::test]
async fn project_search_requires_admin_role_under_current_policy() {
    let settings = forgerust::config::Settings::from_env().unwrap();
    let pool = create_pool(&settings.database).await.unwrap();
    run_migrations(&pool).await.unwrap();
    let auth = auth_settings();
    let name = format!("phase3-rbac-{}", Uuid::new_v4().simple());
    let project_id = sqlx::query("INSERT INTO projects(name,slug,root_path) VALUES (?,?,?)")
        .bind(&name)
        .bind(&name)
        .bind(format!("/tmp/{name}"))
        .execute(&pool)
        .await
        .unwrap()
        .last_insert_id();
    let token = user_token(&pool, &auth).await;
    let app = create_router(AppState::new(pool.clone(), auth));
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!("/api/projects/{project_id}/search?q=anything"))
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(project_id)
        .execute(&pool)
        .await
        .unwrap();
}

/// Issue a bounded invalid search request and return its HTTP status.
/// Gửi request search không hợp lệ có giới hạn và trả HTTP status.
async fn app_search_status(
    project_id: u64,
    pool: MySqlPool,
    token: &str,
    query: &str,
) -> StatusCode {
    let auth = auth_settings();
    let app = create_router(AppState::new(pool, auth));
    let query_string = if query.starts_with("q=") {
        query.to_string()
    } else {
        format!("q=register&{query}")
    };
    app.oneshot(
        Request::builder()
            .method(Method::GET)
            .uri(format!("/api/projects/{project_id}/search?{query_string}"))
            .header("authorization", format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await
    .unwrap()
    .status()
}
