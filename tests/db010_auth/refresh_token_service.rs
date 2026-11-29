mod refresh_token_service {
    use chrono::{Duration, Utc};
    use sqlx::{MySqlPool, mysql::MySqlPoolOptions};
    use uuid::Uuid;

    use forgerust::{
        config::AuthSettings,
        modules::auth::{
            refresh::hash_refresh_token, refresh_service::RefreshTokenService,
            repository::RefreshTokenRepository,
        },
    };

    /// Tạo kết nối MariaDB và chạy migrations.
    /// Connect to MariaDB and run database migrations.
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

    /// Kiểm thử phát hành, xác thực và thu hồi refresh token.
    /// Test refresh token issuance, validation, and revocation.
    #[tokio::test]
    async fn refresh_token_service_lifecycle() {
        let pool = create_test_pool().await;

        let suffix = Uuid::new_v4().simple().to_string();
        let username = format!("refresh_service_{suffix}");
        let email = format!("{suffix}@example.test");

        let user_result = sqlx::query(
            r#"
            INSERT INTO users (username, email, password_hash)
            VALUES (?, ?, ?)
            "#,
        )
        .bind(&username)
        .bind(&email)
        .bind("integration_test_hash")
        .execute(&pool)
        .await
        .expect("Could not create test user");

        let user_id = user_result.last_insert_id();

        let service = RefreshTokenService::new(pool.clone(), test_auth_settings());

        // 1. Issue a refresh token.
        // Phát hành refresh token.
        let issued = service
            .issue(user_id)
            .await
            .expect("Could not issue refresh token");

        assert!(!issued.refresh_token.is_empty());
        assert_eq!(issued.expires_in, 604800);

        // 2. Validate the issued refresh token.
        // Xác thực refresh token vừa phát hành.
        let validated = service
            .validate(&issued.refresh_token)
            .await
            .expect("Issued refresh token should be valid");

        assert_eq!(validated.user_id, user_id);
        assert!(validated.revoked_at.is_none());

        // 3. Revoke the token.
        // Thu hồi refresh token.
        let revoked = service
            .revoke(&issued.refresh_token)
            .await
            .expect("Could not revoke refresh token");

        assert!(revoked);

        // Revoke again; no active token should be updated.
        // Thu hồi lần nữa; token đã thu hồi không được cập nhật lại.
        let revoked_again = service
            .revoke(&issued.refresh_token)
            .await
            .expect("Repeated revoke failed");

        assert!(!revoked_again);

        // 4. A revoked token must not be valid.
        // Token đã thu hồi không được phép xác thực.
        assert!(service.validate(&issued.refresh_token).await.is_err());

        // 5. Issue another token and revoke its family.
        // Phát hành token khác và thu hồi toàn bộ family của nó.
        let family_token = service
            .issue(user_id)
            .await
            .expect("Could not issue family token");

        let family_hash = hash_refresh_token(&family_token.refresh_token);

        let family_record = RefreshTokenRepository::find_by_hash(&pool, &family_hash)
            .await
            .expect("Could not find family token")
            .expect("Family token should exist");

        let revoked_family = service
            .revoke_family(&family_record.token_family_id)
            .await
            .expect("Could not revoke token family");

        assert_eq!(revoked_family, 1);
        assert!(service.validate(&family_token.refresh_token).await.is_err());

        // 6. Issue another token and revoke all tokens for the user.
        // Phát hành token khác và thu hồi tất cả token của user.
        let user_token = service
            .issue(user_id)
            .await
            .expect("Could not issue user token");

        let revoked_user = service
            .revoke_all_for_user(user_id)
            .await
            .expect("Could not revoke all user tokens");

        assert_eq!(revoked_user, 1);
        assert!(service.validate(&user_token.refresh_token).await.is_err());

        // 7. Expired refresh tokens must not be valid.
        // Refresh token hết hạn không được phép xác thực.
        let expired_raw_token = format!("expired_{suffix}");
        let expired_hash = hash_refresh_token(&expired_raw_token);
        let expired_family = Uuid::new_v4().to_string();
        let expired_at = (Utc::now() - Duration::seconds(60)).naive_utc();

        RefreshTokenRepository::create(&pool, user_id, &expired_hash, &expired_family, expired_at)
            .await
            .expect("Could not create expired token");

        assert!(service.validate(&expired_raw_token).await.is_err());

        // 8. Clean up test user and related records.
        // Xóa user test và các bản ghi liên quan.
        sqlx::query("DELETE FROM users WHERE id = ?")
            .bind(user_id)
            .execute(&pool)
            .await
            .expect("Could not clean up test user");

        pool.close().await;
    }
}
