use chrono::NaiveDateTime;
use sqlx::MySqlPool;

use crate::modules::auth::model::RefreshToken;

/// Kết quả của thao tác refresh token rotation.
/// Result of a refresh token rotation operation.
#[derive(Debug)]
pub enum RefreshTokenRotation {
    Rotated(RefreshToken),
    ReuseDetected,
    Expired,
    InactiveUser,
    NotFound,
}

/// Repository cung cấp các thao tác truy cập bảng refresh_tokens.
/// Repository provides database operations for the refresh_tokens table.
pub struct RefreshTokenRepository;

impl RefreshTokenRepository {
    /// Tạo refresh token mới trong database.
    /// Create a new refresh token record in the database.
    pub async fn create(
        pool: &MySqlPool,
        user_id: u64,
        token_hash: &str,
        token_family_id: &str,
        expires_at: NaiveDateTime,
    ) -> Result<RefreshToken, sqlx::Error> {
        sqlx::query(
            r#"
            INSERT INTO refresh_tokens (
                user_id,
                token_hash,
                token_family_id,
                expires_at
            )
            VALUES (?, ?, ?, ?)
            "#,
        )
        .bind(user_id)
        .bind(token_hash)
        .bind(token_family_id)
        .bind(expires_at)
        .execute(pool)
        .await?;

        Self::find_by_hash(pool, token_hash)
            .await?
            .ok_or(sqlx::Error::RowNotFound)
    }

    /// Tìm refresh token theo SHA-256 hash.
    /// Find a refresh token by its SHA-256 hash.
    pub async fn find_by_hash(
        pool: &MySqlPool,
        token_hash: &str,
    ) -> Result<Option<RefreshToken>, sqlx::Error> {
        sqlx::query_as::<_, RefreshToken>(
            r#"
            SELECT
                id,
                user_id,
                token_hash,
                token_family_id,
                expires_at,
                revoked_at
            FROM refresh_tokens
            WHERE token_hash = ?
            LIMIT 1
            "#,
        )
        .bind(token_hash)
        .fetch_optional(pool)
        .await
    }

    /// Xoay vòng refresh token trong một transaction.
    /// Rotate a refresh token atomically within one transaction.
    pub async fn rotate(
        pool: &MySqlPool,
        old_token_hash: &str,
        new_token_hash: &str,
        expires_at: NaiveDateTime,
    ) -> Result<RefreshTokenRotation, sqlx::Error> {
        let mut transaction = pool.begin().await?;

        // Khóa bản ghi cũ để ngăn hai request rotation đồng thời.
        // Lock the old record to prevent concurrent rotation requests.
        let old_token = sqlx::query_as::<_, RefreshToken>(
            r#"
            SELECT
                id,
                user_id,
                token_hash,
                token_family_id,
                expires_at,
                revoked_at
            FROM refresh_tokens
            WHERE token_hash = ?
            LIMIT 1
            FOR UPDATE
            "#,
        )
        .bind(old_token_hash)
        .fetch_optional(&mut *transaction)
        .await?;

        let Some(old_token) = old_token else {
            transaction.commit().await?;
            return Ok(RefreshTokenRotation::NotFound);
        };

        let is_active: Option<bool> =
            sqlx::query_scalar("SELECT is_active FROM users WHERE id = ? LIMIT 1")
                .bind(old_token.user_id)
                .fetch_optional(&mut *transaction)
                .await?;
        if is_active != Some(true) {
            transaction.commit().await?;
            return Ok(RefreshTokenRotation::InactiveUser);
        }

        // Phát hiện token đã thu hồi được sử dụng lại.
        // Detect reuse of an already revoked token.
        if old_token.revoked_at.is_some() {
            sqlx::query(
                r#"
                UPDATE refresh_tokens
                SET revoked_at = UTC_TIMESTAMP(6)
                WHERE token_family_id = ?
                  AND revoked_at IS NULL
                "#,
            )
            .bind(&old_token.token_family_id)
            .execute(&mut *transaction)
            .await?;

            transaction.commit().await?;
            return Ok(RefreshTokenRotation::ReuseDetected);
        }

        // Không cho phép xoay vòng token đã hết hạn.
        // Do not allow rotation of an expired token.
        let is_expired = sqlx::query_scalar::<_, bool>("SELECT ? <= UTC_TIMESTAMP(6)")
            .bind(old_token.expires_at)
            .fetch_one(&mut *transaction)
            .await?;

        if is_expired {
            transaction.commit().await?;
            return Ok(RefreshTokenRotation::Expired);
        }

        // Thu hồi token cũ trong transaction hiện tại.
        // Revoke the old token in the current transaction.
        let revoked = sqlx::query(
            r#"
            UPDATE refresh_tokens
            SET revoked_at = UTC_TIMESTAMP(6)
            WHERE id = ?
              AND revoked_at IS NULL
            "#,
        )
        .bind(old_token.id)
        .execute(&mut *transaction)
        .await?;

        if revoked.rows_affected() != 1 {
            transaction.rollback().await?;
            return Err(sqlx::Error::RowNotFound);
        }

        // Tạo token mới trong cùng family.
        // Create the new token in the same family.
        sqlx::query(
            r#"
            INSERT INTO refresh_tokens (
                user_id,
                token_hash,
                token_family_id,
                expires_at
            )
            VALUES (?, ?, ?, ?)
            "#,
        )
        .bind(old_token.user_id)
        .bind(new_token_hash)
        .bind(&old_token.token_family_id)
        .bind(expires_at)
        .execute(&mut *transaction)
        .await?;

        // Đọc lại bản ghi token mới trước khi commit.
        // Read the new token record before committing.
        let new_token = sqlx::query_as::<_, RefreshToken>(
            r#"
            SELECT
                id,
                user_id,
                token_hash,
                token_family_id,
                expires_at,
                revoked_at
            FROM refresh_tokens
            WHERE token_hash = ?
            LIMIT 1
            "#,
        )
        .bind(new_token_hash)
        .fetch_one(&mut *transaction)
        .await?;

        transaction.commit().await?;

        Ok(RefreshTokenRotation::Rotated(new_token))
    }

    /// Thu hồi refresh token theo ID.
    /// Revoke a refresh token by its ID.
    pub async fn revoke_by_id(pool: &MySqlPool, id: u64) -> Result<u64, sqlx::Error> {
        let result = sqlx::query(
            r#"
            UPDATE refresh_tokens
            SET revoked_at = UTC_TIMESTAMP(6)
            WHERE id = ?
              AND revoked_at IS NULL
            "#,
        )
        .bind(id)
        .execute(pool)
        .await?;

        Ok(result.rows_affected())
    }

    /// Thu hồi toàn bộ refresh token trong cùng một family.
    /// Revoke all refresh tokens belonging to the same family.
    pub async fn revoke_by_family_id(
        pool: &MySqlPool,
        token_family_id: &str,
    ) -> Result<u64, sqlx::Error> {
        let result = sqlx::query(
            r#"
            UPDATE refresh_tokens
            SET revoked_at = UTC_TIMESTAMP(6)
            WHERE token_family_id = ?
              AND revoked_at IS NULL
            "#,
        )
        .bind(token_family_id)
        .execute(pool)
        .await?;

        Ok(result.rows_affected())
    }

    /// Thu hồi toàn bộ refresh token của một người dùng.
    /// Revoke all refresh tokens belonging to a user.
    pub async fn revoke_all_by_user_id(pool: &MySqlPool, user_id: u64) -> Result<u64, sqlx::Error> {
        let result = sqlx::query(
            r#"
            UPDATE refresh_tokens
            SET revoked_at = UTC_TIMESTAMP(6)
            WHERE user_id = ?
              AND revoked_at IS NULL
            "#,
        )
        .bind(user_id)
        .execute(pool)
        .await?;

        Ok(result.rows_affected())
    }
}
