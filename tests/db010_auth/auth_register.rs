mod auth_register {
    use axum::{
        Router,
        body::{Body, to_bytes},
        http::{Method, Request, StatusCode},
    };
    use forgerust::{app_state::AppState, config::AuthSettings, server::router::create_router};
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

    /// Khởi tạo database pool, migrations và application router.
    /// Initialize the database pool, migrations, and application router.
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
    async fn send_json(
        app: Router,
        method: Method,
        uri: &str,
        payload: Value,
    ) -> (StatusCode, Value) {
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

    /// Xóa user và role assignment được tạo bởi test.
    /// Delete the user and role assignments created by a test.
    async fn cleanup_user(pool: &MySqlPool, username: &str) {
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

    /// Tạo username và email riêng biệt cho mỗi test.
    /// Generate unique username and email for each test.
    fn unique_credentials(prefix: &str) -> (String, String) {
        let suffix = Uuid::new_v4().simple().to_string();

        (
            format!("{prefix}_{suffix}"),
            format!("{suffix}@example.test"),
        )
    }

    #[tokio::test]
    async fn register_should_create_user_and_assign_user_role() {
        let test = create_test_app().await;
        let (username, email) = unique_credentials("register");
        let password = "StrongPassword123!";

        let (status, body) = send_register(test.app.clone(), &username, &email, password).await;

        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(body["username"], username);
        assert_eq!(body["email"], email);
        assert!(body["id"].as_u64().is_some());
        assert!(body.get("password_hash").is_none());

        let user_id = body["id"].as_u64().unwrap();

        let user = sqlx::query_as::<_, (String, bool)>(
            "SELECT password_hash, is_active FROM users WHERE id = ?",
        )
        .bind(user_id)
        .fetch_one(&test.pool)
        .await
        .unwrap();

        assert!(user.0.starts_with("$argon2id$"));
        assert_ne!(user.0, password);
        assert!(user.1);

        let roles = sqlx::query_as::<_, (String,)>(
            r#"
        SELECT r.role_key
        FROM roles r
        INNER JOIN user_roles ur ON ur.role_id = r.id
        WHERE ur.user_id = ?
        "#,
        )
        .bind(user_id)
        .fetch_all(&test.pool)
        .await
        .unwrap();

        assert!(roles.iter().any(|role| role.0 == "user"));
        assert!(!roles.iter().any(|role| role.0 == "admin"));

        cleanup_user(&test.pool, &username).await;
    }

    #[tokio::test]
    async fn register_should_reject_duplicate_username() {
        let test = create_test_app().await;
        let (username, email1) = unique_credentials("duplicate_user");
        let (_, email2) = unique_credentials("duplicate_email");

        let (status, _) =
            send_register(test.app.clone(), &username, &email1, "StrongPassword123!").await;

        assert_eq!(status, StatusCode::CREATED);

        let (status, _) =
            send_register(test.app.clone(), &username, &email2, "StrongPassword123!").await;

        assert_eq!(status, StatusCode::CONFLICT);

        cleanup_user(&test.pool, &username).await;
    }

    #[tokio::test]
    async fn register_should_reject_duplicate_email() {
        let test = create_test_app().await;
        let (username1, email) = unique_credentials("first_user");
        let (username2, _) = unique_credentials("second_user");

        let (status, _) =
            send_register(test.app.clone(), &username1, &email, "StrongPassword123!").await;

        assert_eq!(status, StatusCode::CREATED);

        let (status, _) =
            send_register(test.app.clone(), &username2, &email, "StrongPassword123!").await;

        assert_eq!(status, StatusCode::CONFLICT);

        cleanup_user(&test.pool, &username1).await;
        cleanup_user(&test.pool, &username2).await;
    }

    #[tokio::test]
    async fn register_should_reject_empty_username() {
        let test = create_test_app().await;
        let (_, email) = unique_credentials("empty_username");

        let (status, _) = send_register(test.app, "", &email, "StrongPassword123!").await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn register_should_reject_empty_email() {
        let test = create_test_app().await;
        let (username, _) = unique_credentials("empty_email");

        let (status, _) = send_register(test.app, &username, "", "StrongPassword123!").await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn register_should_reject_empty_password() {
        let test = create_test_app().await;
        let (username, email) = unique_credentials("empty_password");

        let (status, _) = send_register(test.app, &username, &email, "").await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn login_should_return_access_and_refresh_tokens_with_valid_credentials() {
        let test = create_test_app().await;
        let (username, email) = unique_credentials("login_success");
        let password = "StrongPassword123!";

        let (register_status, _) =
            send_register(test.app.clone(), &username, &email, password).await;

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
    async fn login_should_reject_incorrect_password() {
        let test = create_test_app().await;
        let (username, email) = unique_credentials("login_wrong_password");

        let (register_status, _) =
            send_register(test.app.clone(), &username, &email, "StrongPassword123!").await;

        assert_eq!(register_status, StatusCode::CREATED);

        let (status, _) = send_login(test.app.clone(), &username, "WrongPassword123!").await;

        assert_eq!(status, StatusCode::UNAUTHORIZED);

        cleanup_user(&test.pool, &username).await;
    }

    #[tokio::test]
    async fn login_should_reject_nonexistent_user() {
        let test = create_test_app().await;
        let (username, _) = unique_credentials("nonexistent");

        let (status, _) = send_login(test.app, &username, "StrongPassword123!").await;

        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn login_should_reject_inactive_user() {
        let test = create_test_app().await;
        let (username, email) = unique_credentials("inactive_user");

        let (register_status, body) =
            send_register(test.app.clone(), &username, &email, "StrongPassword123!").await;

        assert_eq!(register_status, StatusCode::CREATED);

        let user_id = body["id"].as_u64().unwrap();

        sqlx::query("UPDATE users SET is_active = FALSE WHERE id = ?")
            .bind(user_id)
            .execute(&test.pool)
            .await
            .expect("Could not deactivate test user");

        let (status, _) = send_login(test.app.clone(), &username, "StrongPassword123!").await;

        assert_eq!(status, StatusCode::UNAUTHORIZED);

        cleanup_user(&test.pool, &username).await;
    }
}
