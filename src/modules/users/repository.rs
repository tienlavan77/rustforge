use sqlx::MySqlPool;

use crate::modules::users::model::{NewUser, User};

/// Repository cung cấp các thao tác truy cập bảng users.
/// Repository provides database operations for the users table.
pub struct UserRepository;

impl UserRepository {
    /// Tạo tài khoản người dùng mới.
    /// Create a new user account.
    pub async fn create(pool: &MySqlPool, user: &NewUser) -> Result<User, sqlx::Error> {
        let result = sqlx::query(
            r#"
            INSERT INTO users (username, email, password_hash)
            VALUES (?, ?, ?)
            "#,
        )
        .bind(&user.username)
        .bind(&user.email)
        .bind(&user.password_hash)
        .execute(pool)
        .await?;

        Self::find_by_id(pool, result.last_insert_id())
            .await?
            .ok_or(sqlx::Error::RowNotFound)
    }

    /// Tìm tài khoản theo ID.
    /// Find a user account by ID.
    pub async fn find_by_id(pool: &MySqlPool, id: u64) -> Result<Option<User>, sqlx::Error> {
        sqlx::query_as::<_, User>(
            r#"
            SELECT id, username, email, password_hash, is_active
            FROM users
            WHERE id = ?
            LIMIT 1
            "#,
        )
        .bind(id)
        .fetch_optional(pool)
        .await
    }

    /// Tìm tài khoản theo username.
    /// Find a user account by username.
    pub async fn find_by_username(
        pool: &MySqlPool,
        username: &str,
    ) -> Result<Option<User>, sqlx::Error> {
        sqlx::query_as::<_, User>(
            r#"
            SELECT id, username, email, password_hash, is_active
            FROM users
            WHERE username = ?
            LIMIT 1
            "#,
        )
        .bind(username)
        .fetch_optional(pool)
        .await
    }

    /// Tìm tài khoản theo email.
    /// Find a user account by email.
    pub async fn find_by_email(pool: &MySqlPool, email: &str) -> Result<Option<User>, sqlx::Error> {
        sqlx::query_as::<_, User>(
            r#"
            SELECT id, username, email, password_hash, is_active
            FROM users
            WHERE email = ?
            LIMIT 1
            "#,
        )
        .bind(email)
        .fetch_optional(pool)
        .await
    }

    /// Lấy danh sách tất cả tài khoản người dùng.
    /// Retrieve all user accounts.
    pub async fn find_all(pool: &MySqlPool) -> Result<Vec<User>, sqlx::Error> {
        sqlx::query_as::<_, User>(
            r#"
            SELECT id, username, email, password_hash, is_active
            FROM users
            ORDER BY id ASC
            "#,
        )
        .fetch_all(pool)
        .await
    }

    /// Cập nhật trạng thái hoạt động của tài khoản.
    /// Update the active status of a user account.
    pub async fn update_active_status(
        pool: &MySqlPool,
        id: u64,
        is_active: bool,
    ) -> Result<bool, sqlx::Error> {
        let mut transaction = pool.begin().await?;
        let result = sqlx::query(
            r#"
            UPDATE users
            SET is_active = ?
            WHERE id = ?
            "#,
        )
        .bind(is_active)
        .bind(id)
        .execute(&mut *transaction)
        .await?;

        if result.rows_affected() > 0 && !is_active {
            sqlx::query(
                "UPDATE refresh_tokens SET revoked_at = UTC_TIMESTAMP(6) WHERE user_id = ? AND revoked_at IS NULL",
            )
            .bind(id)
            .execute(&mut *transaction)
            .await?;
        }

        transaction.commit().await?;

        Ok(result.rows_affected() > 0)
    }

    /// Cập nhật mật khẩu đã được hash của tài khoản.
    /// Update the hashed password of a user account.
    pub async fn update_password_hash(
        pool: &MySqlPool,
        id: u64,
        password_hash: &str,
    ) -> Result<bool, sqlx::Error> {
        let result = sqlx::query(
            r#"
            UPDATE users
            SET password_hash = ?
            WHERE id = ?
            "#,
        )
        .bind(password_hash)
        .bind(id)
        .execute(pool)
        .await?;

        Ok(result.rows_affected() > 0)
    }
}
