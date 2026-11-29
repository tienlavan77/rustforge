use chrono::NaiveDateTime;

/// Refresh Token được lưu trữ trong database.
/// Refresh Token record stored in the database.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct RefreshToken {
    /// ID của refresh token.
    /// Refresh token identifier.
    pub id: u64,

    /// ID người dùng sở hữu token.
    /// ID of the user who owns this token.
    pub user_id: u64,

    /// SHA-256 hash của refresh token.
    /// SHA-256 hash of the refresh token.
    pub token_hash: String,

    /// ID nhóm token phục vụ rotation và reuse detection.
    /// Token family identifier for rotation and reuse detection.
    pub token_family_id: String,

    /// Thời điểm refresh token hết hạn.
    /// Refresh token expiration timestamp.
    pub expires_at: NaiveDateTime,

    /// Thời điểm refresh token bị thu hồi.
    /// Refresh token revocation timestamp.
    pub revoked_at: Option<NaiveDateTime>,
}
