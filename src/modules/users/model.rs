use serde::{Deserialize, Serialize};

/// Đại diện cho tài khoản người dùng trong database.
/// Represents a user account stored in the database.
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct User {
    pub id: u64,
    pub username: String,
    pub email: String,
    pub password_hash: String,
    pub is_active: bool,
}

/// Dữ liệu cần thiết để tạo tài khoản người dùng mới.
/// Data required to create a new user account.
#[derive(Debug, Clone)]
pub struct NewUser {
    pub username: String,
    pub email: String,
    pub password_hash: String,
}
