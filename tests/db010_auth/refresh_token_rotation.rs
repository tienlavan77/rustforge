mod refresh_token_rotation {
    use chrono::{Duration, Utc};
    use sqlx::{MySqlPool, mysql::MySqlPoolOptions};
    use uuid::Uuid;

    use forgerust::{
        config::AuthSettings,
        modules::auth::{refresh_service::RefreshTokenService, repository::RefreshTokenRepository},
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

    /// Kiểm thử rotation thành công và phát hiện reuse.
    /// Test successful rotation and refresh token reuse detection.
    #[tokio::test]
    async fn refresh_token_rotation_and_reuse_detection() {
        let pool = create_test_pool().await;

        let suffix = Uuid::new_v4().simple().to_string();
        let username = format!("rotation_test_{suffix}");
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

        // 1. Issue the initial refresh token.
        // Phát hành refresh token ban đầu.
        let initial = service
            .issue(user_id)
            .await
            .expect("Could not issue initial token");

        // 2. Rotate the initial token.
        // Xoay vòng token ban đầu.
        let rotated = service
            .rotate(&initial.refresh_token)
            .await
            .expect("Could not rotate refresh token");

        assert!(!rotated.refresh_token.is_empty());
        assert_ne!(initial.refresh_token, rotated.refresh_token);
        assert_eq!(rotated.expires_in, 604800);

        // 3. The old token must no longer be valid.
        // Token cũ không còn hợp lệ.
        assert!(service.validate(&initial.refresh_token).await.is_err());

        // 4. The new token must be valid.
        // Token mới phải hợp lệ.
        let new_record = service
            .validate(&rotated.refresh_token)
            .await
            .expect("Rotated token should be valid");

        assert_eq!(new_record.user_id, user_id);

        // 5. Reuse the old token.
        // Sử dụng lại token cũ.
        assert!(service.rotate(&initial.refresh_token).await.is_err());

        // 6. Reuse detection must revoke the entire token family,
        // including the newly issued token.
        // Phát hiện reuse phải thu hồi toàn bộ family,
        // bao gồm cả token mới vừa được cấp.
        assert!(service.validate(&rotated.refresh_token).await.is_err());

        // 7. Create an expired token directly in the repository.
        // Tạo token hết hạn trực tiếp trong repository.
        let expired_raw = format!("expired_rotation_{suffix}");
        let expired_hash = forgerust::modules::auth::refresh::hash_refresh_token(&expired_raw);
        let expired_family = Uuid::new_v4().to_string();
        let expired_at = (Utc::now() - Duration::seconds(60)).naive_utc();

        RefreshTokenRepository::create(&pool, user_id, &expired_hash, &expired_family, expired_at)
            .await
            .expect("Could not create expired token");

        // 8. Expired token must not be rotated.
        // Token hết hạn không được phép rotation.
        assert!(service.rotate(&expired_raw).await.is_err());

        // 9. Clean up test user and related records.
        // Xóa user test và các bản ghi liên quan.
        sqlx::query("DELETE FROM users WHERE id = ?")
            .bind(user_id)
            .execute(&pool)
            .await
            .expect("Could not clean up test user");

        pool.close().await;
    }
}
