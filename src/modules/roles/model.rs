use serde::{Deserialize, Serialize};

/// Đại diện cho một vai trò trong database.
/// Represents a role stored in the database.
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Role {
    pub id: u64,
    pub role_key: String,
    pub name: String,
    pub description: Option<String>,
}

/// Dữ liệu cần thiết để tạo vai trò mới.
/// Data required to create a new role.
#[derive(Debug, Clone)]
pub struct NewRole {
    pub role_key: String,
    pub name: String,
    pub description: Option<String>,
}
