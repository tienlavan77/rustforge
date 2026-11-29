mod refresh_token_repository {
    use chrono::{Duration, Utc};
    use sqlx::{MySqlPool, mysql::MySqlPoolOptions};
    use uuid::Uuid;

    use forgerust::modules::auth::repository::RefreshTokenRepository;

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

    /// Kiểm thử toàn bộ thao tác Refresh Token Repository.
    /// Test all Refresh Token Repository operations.
    #[tokio::test]
    async fn refresh_token_repository_operations() {
        let pool = create_test_pool().await;

        let suffix = Uuid::new_v4().simple().to_string();
        let username = format!("refresh_test_{suffix}");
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

        let family_a = Uuid::new_v4().to_string();
        let family_b = Uuid::new_v4().to_string();

        let expires_at = (Utc::now() + Duration::days(7)).naive_utc();

        // 1. Create three refresh tokens.
        // Tạo ba refresh token.
        let token_a = RefreshTokenRepository::create(
            &pool,
            user_id,
            &format!("hash_a_{suffix}"),
            &family_a,
            expires_at,
        )
        .await
        .expect("Could not create token A");

        let token_b = RefreshTokenRepository::create(
            &pool,
            user_id,
            &format!("hash_b_{suffix}"),
            &family_a,
            expires_at,
        )
        .await
        .expect("Could not create token B");

        let token_c = RefreshTokenRepository::create(
            &pool,
            user_id,
            &format!("hash_c_{suffix}"),
            &family_b,
            expires_at,
        )
        .await
        .expect("Could not create token C");

        assert!(token_a.id > 0);
        assert!(token_b.id > 0);
        assert!(token_c.id > 0);

        // 2. Find token by hash.
        // Tìm token theo hash.
        let found = RefreshTokenRepository::find_by_hash(&pool, &token_a.token_hash)
            .await
            .expect("Find token failed")
            .expect("Token should exist");

        assert_eq!(found.id, token_a.id);
        assert_eq!(found.user_id, user_id);
        assert_eq!(found.token_family_id, family_a);
        assert!(found.revoked_at.is_none());

        // 3. Revoke token by ID.
        // Thu hồi token theo ID.
        let revoked = RefreshTokenRepository::revoke_by_id(&pool, token_a.id)
            .await
            .expect("Revoke token by ID failed");

        assert_eq!(revoked, 1);

        // Revoke the same token again; it must not be updated.
        let revoked_again = RefreshTokenRepository::revoke_by_id(&pool, token_a.id)
            .await
            .expect("Repeated revoke failed");

        assert_eq!(revoked_again, 0);

        let found = RefreshTokenRepository::find_by_hash(&pool, &token_a.token_hash)
            .await
            .unwrap()
            .unwrap();

        assert!(found.revoked_at.is_some());

        // 4. Revoke remaining tokens in family A.
        // Thu hồi các token còn lại trong family A.
        let revoked_family = RefreshTokenRepository::revoke_by_family_id(&pool, &family_a)
            .await
            .expect("Revoke family failed");

        assert_eq!(revoked_family, 1);

        let found_b = RefreshTokenRepository::find_by_hash(&pool, &token_b.token_hash)
            .await
            .unwrap()
            .unwrap();

        assert!(found_b.revoked_at.is_some());

        // 5. Revoke all remaining tokens of the user.
        // Thu hồi tất cả token còn lại của user.
        let revoked_user = RefreshTokenRepository::revoke_all_by_user_id(&pool, user_id)
            .await
            .expect("Revoke all user tokens failed");

        assert_eq!(revoked_user, 1);

        let found_c = RefreshTokenRepository::find_by_hash(&pool, &token_c.token_hash)
            .await
            .unwrap()
            .unwrap();

        assert!(found_c.revoked_at.is_some());

        // 6. Revoke all again; no active token should remain.
        // Thu hồi lần nữa; không còn token hoạt động.
        let revoked_again = RefreshTokenRepository::revoke_all_by_user_id(&pool, user_id)
            .await
            .expect("Repeated user revoke failed");

        assert_eq!(revoked_again, 0);

        // 7. Clean up test user and related records.
        // Xóa user test và các bản ghi liên quan.
        sqlx::query("DELETE FROM users WHERE id = ?")
            .bind(user_id)
            .execute(&pool)
            .await
            .expect("Could not clean up test user");

        pool.close().await;
    }
}
