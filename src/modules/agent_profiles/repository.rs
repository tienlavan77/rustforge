//! Database access for agent profiles with pagination and version guards.
//! Truy cập database cho profile với phân trang và khóa version.

use super::model::{AgentProfileRecord, CreateAgentProfile, UpdateAgentProfile};

const COLUMNS: &str = "id, name, enabled, provider, gateway, model, effort, secret_ref, version, CAST(created_at AS DATETIME(6)) AS created_at, CAST(updated_at AS DATETIME(6)) AS updated_at";

/// Repository for Admin agent profile persistence.
/// Repository lưu hồ sơ agent cho Admin.
pub struct AgentProfileRepository;

impl AgentProfileRepository {
    /// Insert a new profile and return its database record.
    /// Chèn profile mới và trả về bản ghi database.
    pub async fn create(
        pool: &sqlx::MySqlPool,
        input: &CreateAgentProfile,
    ) -> Result<AgentProfileRecord, sqlx::Error> {
        let mut transaction = pool.begin().await?;
        let result = sqlx::query("INSERT INTO agents (name, enabled, provider, gateway, model, effort, secret_ref) VALUES (?, ?, ?, ?, ?, ?, ?)")
            .bind(input.name.trim()).bind(input.enabled.unwrap_or(false)).bind(input.provider.trim())
            .bind(input.gateway.trim()).bind(input.model.trim()).bind(input.effort.as_deref().map(str::trim)).bind(input.secret_ref.trim())
            .execute(&mut *transaction).await?;
        let row = sqlx::query_as(&format!("SELECT {COLUMNS} FROM agents WHERE id=?"))
            .bind(result.last_insert_id())
            .fetch_one(&mut *transaction)
            .await?;
        transaction.commit().await?;
        Ok(row)
    }

    /// List one bounded page and the total row count.
    /// Lấy một trang có giới hạn và tổng số bản ghi.
    pub async fn list_page(
        pool: &sqlx::MySqlPool,
        page: u64,
        limit: u64,
    ) -> Result<(Vec<AgentProfileRecord>, u64), sqlx::Error> {
        let total = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM agents")
            .fetch_one(pool)
            .await? as u64;
        let offset = page.saturating_sub(1).saturating_mul(limit);
        let rows = sqlx::query_as(&format!(
            "SELECT {COLUMNS} FROM agents ORDER BY id ASC LIMIT ? OFFSET ?"
        ))
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await?;
        Ok((rows, total))
    }

    /// Find one profile by ID.
    /// Tìm một profile theo ID.
    pub async fn find_by_id(
        pool: &sqlx::MySqlPool,
        id: u64,
    ) -> Result<Option<AgentProfileRecord>, sqlx::Error> {
        sqlx::query_as(&format!(
            "SELECT {COLUMNS} FROM agents WHERE id = ? LIMIT 1"
        ))
        .bind(id)
        .fetch_optional(pool)
        .await
    }

    /// Replace a profile only when the caller version is still current.
    /// Thay profile chỉ khi version client vẫn còn hiện hành.
    pub async fn update(
        pool: &sqlx::MySqlPool,
        id: u64,
        input: &UpdateAgentProfile,
    ) -> Result<Option<AgentProfileRecord>, sqlx::Error> {
        let mut transaction = pool.begin().await?;
        let result = sqlx::query("UPDATE agents SET name = ?, enabled = ?, provider = ?, gateway = ?, model = ?, effort = ?, secret_ref = ?, version = version + 1, updated_at = CURRENT_TIMESTAMP(6) WHERE id = ? AND version = ?")
            .bind(input.name.trim()).bind(input.enabled).bind(input.provider.trim()).bind(input.gateway.trim()).bind(input.model.trim())
            .bind(input.effort.as_deref().map(str::trim)).bind(input.secret_ref.trim()).bind(id).bind(input.version)
            .execute(&mut *transaction).await?;
        if result.rows_affected() == 0 {
            return Ok(None);
        }
        let row = sqlx::query_as(&format!("SELECT {COLUMNS} FROM agents WHERE id=?"))
            .bind(id)
            .fetch_one(&mut *transaction)
            .await?;
        transaction.commit().await?;
        Ok(Some(row))
    }

    /// Delete a profile by ID and report whether it existed.
    /// Xóa profile theo ID và báo profile có tồn tại hay không.
    pub async fn delete(pool: &sqlx::MySqlPool, id: u64) -> Result<bool, sqlx::Error> {
        Ok(sqlx::query("DELETE FROM agents WHERE id = ?")
            .bind(id)
            .execute(pool)
            .await?
            .rows_affected()
            == 1)
    }
}
