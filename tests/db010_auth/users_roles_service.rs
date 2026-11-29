mod users_roles_service {
    use std::time::{SystemTime, UNIX_EPOCH};

    use sqlx::{MySqlPool, mysql::MySqlPoolOptions};

    use forgerust::{
        modules::{
            roles::{model::NewRole, service::RoleService},
            users::{model::NewUser, service::UserService},
        },
        shared::error::AppError,
    };

    /// Tạo kết nối MariaDB dành cho integration test.
    /// Create a MariaDB connection for integration testing.
    async fn create_test_pool() -> MySqlPool {
        dotenvy::dotenv().ok();

        let database_url = std::env::var("DATABASE_URL").expect("DATABASE_URL must be configured");

        MySqlPoolOptions::new()
            .max_connections(5)
            .connect(&database_url)
            .await
            .expect("Failed to connect to MariaDB")
    }

    /// Kiểm tra nghiệp vụ User và Role với MariaDB thật.
    /// Test User and Role business operations against a real MariaDB database.
    #[tokio::test]
    async fn users_roles_service_operations() {
        let pool = create_test_pool().await;

        sqlx::migrate!("./migrations")
            .run(&pool)
            .await
            .expect("Database migrations failed");

        let unique_id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();

        let username = format!("test_user_{unique_id}");
        let email = format!("test_{unique_id}@example.com");
        let role_key = format!("test_role_{unique_id}");

        let user_service = UserService::new(pool.clone());
        let role_service = RoleService::new(pool.clone());

        // 1. Create user.
        let new_user = NewUser {
            username: username.clone(),
            email: email.clone(),
            password_hash: "test_password_hash".to_string(),
        };

        let user = user_service
            .create(&new_user)
            .await
            .expect("User creation failed");

        assert!(user.id > 0);
        assert_eq!(user.username, username);
        assert_eq!(user.email, email);
        assert!(user.is_active);

        // 2. Find user by ID, username and email.
        let found_by_id = user_service
            .find_by_id(user.id)
            .await
            .expect("Find user by ID failed");

        assert_eq!(found_by_id.id, user.id);

        let found_by_username = user_service
            .find_by_username(&username)
            .await
            .expect("Find user by username failed");

        assert_eq!(found_by_username.id, user.id);

        let found_by_email = user_service
            .find_by_email(&email)
            .await
            .expect("Find user by email failed");

        assert_eq!(found_by_email.id, user.id);

        // 3. Duplicate username and email must return Conflict.
        let duplicate_username = NewUser {
            username: username.clone(),
            email: format!("other_{unique_id}@example.com"),
            password_hash: "test_hash".to_string(),
        };

        assert!(matches!(
            user_service.create(&duplicate_username).await,
            Err(AppError::Conflict(_))
        ));

        let duplicate_email = NewUser {
            username: format!("other_{unique_id}"),
            email: email.clone(),
            password_hash: "test_hash".to_string(),
        };

        assert!(matches!(
            user_service.create(&duplicate_email).await,
            Err(AppError::Conflict(_))
        ));

        // 4. Update user active status.
        user_service
            .update_active_status(user.id, false)
            .await
            .expect("Update user active status failed");

        let inactive_user = user_service
            .find_by_id(user.id)
            .await
            .expect("Find inactive user failed");

        assert!(!inactive_user.is_active);

        // 5. Update password hash.
        user_service
            .update_password_hash(user.id, "updated_test_hash")
            .await
            .expect("Update password hash failed");

        let updated_user = user_service
            .find_by_id(user.id)
            .await
            .expect("Find updated user failed");

        assert_eq!(updated_user.password_hash, "updated_test_hash");

        // 6. Find all users.
        let users = user_service
            .find_all()
            .await
            .expect("Find all users failed");

        assert!(users.iter().any(|item| item.id == user.id));

        // 7. Create role.
        let new_role = NewRole {
            role_key: role_key.clone(),
            name: "Test Role".to_string(),
            description: Some("Integration test role".to_string()),
        };

        let role = role_service
            .create(&new_role)
            .await
            .expect("Role creation failed");

        assert!(role.id > 0);
        assert_eq!(role.role_key, role_key);

        // 8. Find role by ID and key.
        let found_role_by_id = role_service
            .find_by_id(role.id)
            .await
            .expect("Find role by ID failed");

        assert_eq!(found_role_by_id.id, role.id);

        let found_role_by_key = role_service
            .find_by_key(&role_key)
            .await
            .expect("Find role by key failed");

        assert_eq!(found_role_by_key.id, role.id);

        // 9. Duplicate role key must return Conflict.
        assert!(matches!(
            role_service.create(&new_role).await,
            Err(AppError::Conflict(_))
        ));

        // 10. Find all roles.
        let roles = role_service
            .find_all()
            .await
            .expect("Find all roles failed");

        assert!(roles.iter().any(|item| item.id == role.id));

        // 11. Assign role to user.
        let assigned = role_service
            .assign_to_user(user.id, role.id)
            .await
            .expect("Assign role failed");

        assert!(assigned);

        // Assigning the same role again should be idempotent.
        let assigned_again = role_service
            .assign_to_user(user.id, role.id)
            .await
            .expect("Duplicate role assignment failed");

        assert!(!assigned_again);

        // 12. Find roles assigned to user.
        let user_roles = role_service
            .find_by_user_id(user.id)
            .await
            .expect("Find user roles failed");

        assert!(user_roles.iter().any(|item| item.id == role.id));

        // 13. Remove role from user.
        role_service
            .remove_from_user(user.id, role.id)
            .await
            .expect("Remove role failed");

        assert!(matches!(
            role_service.remove_from_user(user.id, role.id).await,
            Err(AppError::NotFound)
        ));

        // 14. Non-existent records must return NotFound.
        assert!(matches!(
            user_service.find_by_id(u64::MAX).await,
            Err(AppError::NotFound)
        ));

        assert!(matches!(
            role_service.find_by_id(u64::MAX).await,
            Err(AppError::NotFound)
        ));

        // 15. Clean up test records.
        sqlx::query("DELETE FROM users WHERE id = ?")
            .bind(user.id)
            .execute(&pool)
            .await
            .expect("Failed to clean up test user");

        sqlx::query("DELETE FROM roles WHERE id = ?")
            .bind(role.id)
            .execute(&pool)
            .await
            .expect("Failed to clean up test role");

        pool.close().await;
    }
}
