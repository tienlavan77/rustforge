use sqlx::MySqlPool;

use crate::{
    modules::roles::{
        model::{NewRole, Role},
        repository::RoleRepository,
    },
    shared::error::AppError,
};

/// Service xử lý nghiệp vụ quản lý vai trò và phân quyền.
/// Service handles role management and role assignment business logic.
#[derive(Clone)]
pub struct RoleService {
    pool: MySqlPool,
}

impl RoleService {
    /// Khởi tạo RoleService với kết nối database.
    /// Initialize RoleService with a database connection.
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    /// Tạo vai trò mới.
    /// Create a new role.
    pub async fn create(&self, role: &NewRole) -> Result<Role, AppError> {
        if role.role_key.trim().is_empty() {
            return Err(AppError::BadRequest("Role key cannot be empty".to_string()));
        }

        if role.name.trim().is_empty() {
            return Err(AppError::BadRequest(
                "Role name cannot be empty".to_string(),
            ));
        }

        RoleRepository::create(&self.pool, role)
            .await
            .map_err(Self::map_database_error)
    }

    /// Tìm vai trò theo ID.
    /// Find a role by ID.
    pub async fn find_by_id(&self, id: u64) -> Result<Role, AppError> {
        RoleRepository::find_by_id(&self.pool, id)
            .await
            .map_err(Self::map_database_error)?
            .ok_or(AppError::NotFound)
    }

    /// Tìm vai trò theo mã role.
    /// Find a role by its key.
    pub async fn find_by_key(&self, role_key: &str) -> Result<Role, AppError> {
        RoleRepository::find_by_key(&self.pool, role_key)
            .await
            .map_err(Self::map_database_error)?
            .ok_or(AppError::NotFound)
    }

    /// Lấy danh sách tất cả vai trò.
    /// Retrieve all roles.
    pub async fn find_all(&self) -> Result<Vec<Role>, AppError> {
        RoleRepository::find_all(&self.pool)
            .await
            .map_err(Self::map_database_error)
    }

    /// Gán vai trò cho người dùng.
    /// Assign a role to a user.
    pub async fn assign_to_user(&self, user_id: u64, role_id: u64) -> Result<bool, AppError> {
        RoleRepository::assign_to_user(&self.pool, user_id, role_id)
            .await
            .map_err(Self::map_database_error)
    }

    /// Gỡ vai trò khỏi người dùng.
    /// Remove a role from a user.
    pub async fn remove_from_user(&self, user_id: u64, role_id: u64) -> Result<(), AppError> {
        let removed = RoleRepository::remove_from_user(&self.pool, user_id, role_id)
            .await
            .map_err(Self::map_database_error)?;

        if !removed {
            return Err(AppError::NotFound);
        }

        Ok(())
    }

    /// Lấy danh sách vai trò của người dùng.
    /// Retrieve all roles assigned to a user.
    pub async fn find_by_user_id(&self, user_id: u64) -> Result<Vec<Role>, AppError> {
        RoleRepository::find_by_user_id(&self.pool, user_id)
            .await
            .map_err(Self::map_database_error)
    }

    /// Chuyển lỗi SQLx thành lỗi ứng dụng.
    /// Convert SQLx errors into application errors.
    fn map_database_error(error: sqlx::Error) -> AppError {
        match error {
            sqlx::Error::Database(database_error) => {
                if database_error.is_unique_violation() {
                    tracing::warn!("Role creation failed because role key already exists");

                    AppError::Conflict("Role key already exists".to_string())
                } else {
                    tracing::error!(
                        error = %database_error,
                        "Role database operation failed"
                    );

                    AppError::InternalServerError("Database operation failed".to_string())
                }
            }

            sqlx::Error::RowNotFound => AppError::NotFound,

            other => {
                tracing::error!(
                    error = %other,
                    "Role database operation failed"
                );

                AppError::InternalServerError("Database operation failed".to_string())
            }
        }
    }
}
