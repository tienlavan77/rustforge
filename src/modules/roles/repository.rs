use sqlx::MySqlPool;

use crate::modules::roles::model::{NewRole, Role};

/// Repository cung cấp các thao tác truy cập bảng roles và user_roles.
/// Repository provides database operations for roles and user_roles.
pub struct RoleRepository;

impl RoleRepository {
    /// Tạo một vai trò mới.
    /// Create a new role.
    pub async fn create(pool: &MySqlPool, role: &NewRole) -> Result<Role, sqlx::Error> {
        let result = sqlx::query(
            r#"
            INSERT INTO roles (role_key, name, description)
            VALUES (?, ?, ?)
            "#,
        )
        .bind(&role.role_key)
        .bind(&role.name)
        .bind(&role.description)
        .execute(pool)
        .await?;

        Self::find_by_id(pool, result.last_insert_id())
            .await?
            .ok_or(sqlx::Error::RowNotFound)
    }

    /// Tìm vai trò theo ID.
    /// Find a role by ID.
    pub async fn find_by_id(pool: &MySqlPool, id: u64) -> Result<Option<Role>, sqlx::Error> {
        sqlx::query_as::<_, Role>(
            r#"
            SELECT id, role_key, name, description
            FROM roles
            WHERE id = ?
            LIMIT 1
            "#,
        )
        .bind(id)
        .fetch_optional(pool)
        .await
    }

    /// Tìm vai trò theo mã role.
    /// Find a role by its key.
    pub async fn find_by_key(
        pool: &MySqlPool,
        role_key: &str,
    ) -> Result<Option<Role>, sqlx::Error> {
        sqlx::query_as::<_, Role>(
            r#"
            SELECT id, role_key, name, description
            FROM roles
            WHERE role_key = ?
            LIMIT 1
            "#,
        )
        .bind(role_key)
        .fetch_optional(pool)
        .await
    }

    /// Lấy danh sách tất cả vai trò.
    /// Retrieve all roles.
    pub async fn find_all(pool: &MySqlPool) -> Result<Vec<Role>, sqlx::Error> {
        sqlx::query_as::<_, Role>(
            r#"
            SELECT id, role_key, name, description
            FROM roles
            ORDER BY id ASC
            "#,
        )
        .fetch_all(pool)
        .await
    }

    /// Gán vai trò cho người dùng.
    /// Assign a role to a user.
    pub async fn assign_to_user(
        pool: &MySqlPool,
        user_id: u64,
        role_id: u64,
    ) -> Result<bool, sqlx::Error> {
        let result = sqlx::query(
            r#"
            INSERT IGNORE INTO user_roles (user_id, role_id)
            VALUES (?, ?)
            "#,
        )
        .bind(user_id)
        .bind(role_id)
        .execute(pool)
        .await?;

        Ok(result.rows_affected() > 0)
    }

    /// Gỡ vai trò khỏi người dùng.
    /// Remove a role from a user.
    pub async fn remove_from_user(
        pool: &MySqlPool,
        user_id: u64,
        role_id: u64,
    ) -> Result<bool, sqlx::Error> {
        let result = sqlx::query(
            r#"
            DELETE FROM user_roles
            WHERE user_id = ? AND role_id = ?
            "#,
        )
        .bind(user_id)
        .bind(role_id)
        .execute(pool)
        .await?;

        Ok(result.rows_affected() > 0)
    }

    /// Lấy danh sách vai trò của một người dùng.
    /// Retrieve all roles assigned to a user.
    pub async fn find_by_user_id(pool: &MySqlPool, user_id: u64) -> Result<Vec<Role>, sqlx::Error> {
        sqlx::query_as::<_, Role>(
            r#"
            SELECT r.id, r.role_key, r.name, r.description
            FROM roles r
            INNER JOIN user_roles ur ON ur.role_id = r.id
            WHERE ur.user_id = ?
            ORDER BY r.id ASC
            "#,
        )
        .bind(user_id)
        .fetch_all(pool)
        .await
    }
}
