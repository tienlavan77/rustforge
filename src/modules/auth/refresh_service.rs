use chrono::{Duration, Utc};
use sqlx::MySqlPool;
use uuid::Uuid;

use crate::{
    config::AuthSettings,
    modules::auth::{
        model::RefreshToken,
        refresh::{generate_refresh_token, hash_refresh_token},
        repository::{RefreshTokenRepository, RefreshTokenRotation},
    },
    shared::error::AppError,
};

/// Thông tin refresh token vừa được phát hành.
/// Information about a newly issued refresh token.
#[derive(Debug, Clone)]
pub struct IssuedRefreshToken {
    pub refresh_token: String,
    pub expires_in: u64,
    pub user_id: u64,
}

/// Service xử lý vòng đời của refresh token.
/// Service responsible for the refresh token lifecycle.
#[derive(Clone)]
pub struct RefreshTokenService {
    pool: MySqlPool,
    settings: AuthSettings,
}

impl RefreshTokenService {
    /// Khởi tạo Refresh Token Service.
    /// Create a new Refresh Token Service.
    pub fn new(pool: MySqlPool, settings: AuthSettings) -> Self {
        Self { pool, settings }
    }

    /// Phát hành refresh token mới và lưu hash vào database.
    /// Issue a new refresh token and store its hash in the database.
    pub async fn issue(&self, user_id: u64) -> Result<IssuedRefreshToken, AppError> {
        if user_id == 0 {
            return Err(AppError::BadRequest(
                "User ID must be greater than 0.".to_string(),
            ));
        }

        let ttl = i64::try_from(self.settings.refresh_token_ttl_secs).map_err(|_| {
            AppError::InternalServerError(
                "Refresh token TTL exceeds the supported range.".to_string(),
            )
        })?;

        let expires_at = Utc::now()
            .checked_add_signed(Duration::seconds(ttl))
            .ok_or_else(|| {
                AppError::InternalServerError(
                    "Could not calculate refresh token expiration.".to_string(),
                )
            })?
            .naive_utc();

        let refresh_token = generate_refresh_token();
        let token_hash = hash_refresh_token(&refresh_token);
        let token_family_id = Uuid::new_v4().to_string();

        RefreshTokenRepository::create(
            &self.pool,
            user_id,
            &token_hash,
            &token_family_id,
            expires_at,
        )
        .await
        .map_err(|error| {
            tracing::error!("Could not persist refresh token: {error}");
            AppError::InternalServerError("Could not issue refresh token.".to_string())
        })?;

        Ok(IssuedRefreshToken {
            refresh_token,
            expires_in: self.settings.refresh_token_ttl_secs,
            user_id,
        })
    }

    /// Kiểm tra refresh token và trả về bản ghi hợp lệ.
    /// Validate a refresh token and return its database record.
    pub async fn validate(&self, raw_token: &str) -> Result<RefreshToken, AppError> {
        if raw_token.trim().is_empty() {
            return Err(AppError::Unauthorized);
        }

        let token_hash = hash_refresh_token(raw_token);

        let token = RefreshTokenRepository::find_by_hash(&self.pool, &token_hash)
            .await
            .map_err(|error| {
                tracing::error!("Could not find refresh token: {error}");
                AppError::InternalServerError("Could not validate refresh token.".to_string())
            })?
            .ok_or(AppError::Unauthorized)?;

        if token.revoked_at.is_some() {
            return Err(AppError::Unauthorized);
        }

        if token.expires_at <= Utc::now().naive_utc() {
            return Err(AppError::Unauthorized);
        }

        Ok(token)
    }

    /// Thu hồi một refresh token theo giá trị token gốc.
    /// Revoke one refresh token using its raw token value.
    pub async fn revoke(&self, raw_token: &str) -> Result<bool, AppError> {
        if raw_token.trim().is_empty() {
            return Err(AppError::BadRequest(
                "Refresh token must not be empty.".to_string(),
            ));
        }

        let token_hash = hash_refresh_token(raw_token);

        let Some(token) = RefreshTokenRepository::find_by_hash(&self.pool, &token_hash)
            .await
            .map_err(|error| {
                tracing::error!("Could not find refresh token for revocation: {error}");
                AppError::InternalServerError("Could not revoke refresh token.".to_string())
            })?
        else {
            return Ok(false);
        };

        let affected = RefreshTokenRepository::revoke_by_id(&self.pool, token.id)
            .await
            .map_err(|error| {
                tracing::error!("Could not revoke refresh token: {error}");
                AppError::InternalServerError("Could not revoke refresh token.".to_string())
            })?;

        Ok(affected > 0)
    }

    /// Thu hồi toàn bộ refresh token thuộc một family.
    /// Revoke all refresh tokens belonging to one family.
    pub async fn revoke_family(&self, token_family_id: &str) -> Result<u64, AppError> {
        if token_family_id.trim().is_empty() {
            return Err(AppError::BadRequest(
                "Token family ID must not be empty.".to_string(),
            ));
        }

        RefreshTokenRepository::revoke_by_family_id(&self.pool, token_family_id)
            .await
            .map_err(|error| {
                tracing::error!("Could not revoke refresh token family: {error}");
                AppError::InternalServerError("Could not revoke refresh token family.".to_string())
            })
    }

    /// Thu hồi tất cả refresh token của một user.
    /// Revoke all refresh tokens belonging to one user.
    pub async fn revoke_all_for_user(&self, user_id: u64) -> Result<u64, AppError> {
        if user_id == 0 {
            return Err(AppError::BadRequest(
                "User ID must be greater than 0.".to_string(),
            ));
        }

        RefreshTokenRepository::revoke_all_by_user_id(&self.pool, user_id)
            .await
            .map_err(|error| {
                tracing::error!("Could not revoke user refresh tokens: {error}");
                AppError::InternalServerError("Could not revoke user refresh tokens.".to_string())
            })
    }

    /// Xoay vòng refresh token và phát hiện việc sử dụng lại token cũ.
    /// Rotate a refresh token and detect reuse of an old token.
    pub async fn rotate(&self, raw_token: &str) -> Result<IssuedRefreshToken, AppError> {
        if raw_token.trim().is_empty() {
            return Err(AppError::Unauthorized);
        }

        let ttl = i64::try_from(self.settings.refresh_token_ttl_secs).map_err(|_| {
            AppError::InternalServerError(
                "Refresh token TTL exceeds the supported range.".to_string(),
            )
        })?;

        let expires_at = Utc::now()
            .checked_add_signed(Duration::seconds(ttl))
            .ok_or_else(|| {
                AppError::InternalServerError(
                    "Could not calculate refresh token expiration.".to_string(),
                )
            })?
            .naive_utc();

        let old_token_hash = hash_refresh_token(raw_token);
        let new_refresh_token = generate_refresh_token();
        let new_token_hash = hash_refresh_token(&new_refresh_token);

        let rotation = RefreshTokenRepository::rotate(
            &self.pool,
            &old_token_hash,
            &new_token_hash,
            expires_at,
        )
        .await
        .map_err(|error| {
            tracing::error!("Could not rotate refresh token: {error}");
            AppError::InternalServerError("Could not rotate refresh token.".to_string())
        })?;

        match rotation {
            RefreshTokenRotation::Rotated(rotated_token) => Ok(IssuedRefreshToken {
                refresh_token: new_refresh_token,
                expires_in: self.settings.refresh_token_ttl_secs,
                user_id: rotated_token.user_id,
            }),

            // Token cũ bị sử dụng lại: repository đã thu hồi toàn bộ family.
            // Reused old token: repository has already revoked the entire family.
            RefreshTokenRotation::ReuseDetected => Err(AppError::Unauthorized),

            RefreshTokenRotation::Expired
            | RefreshTokenRotation::InactiveUser
            | RefreshTokenRotation::NotFound => Err(AppError::Unauthorized),
        }
    }
}
