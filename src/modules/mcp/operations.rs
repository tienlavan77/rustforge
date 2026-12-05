//! Shared MariaDB admin request budgets and bounded operational counters.
//! Hạn mức quản trị MariaDB dùng chung và bộ đếm vận hành hữu hạn.

use super::error::McpAdminError;
use sqlx::MySqlPool;

pub(super) enum Budget {
    Mutation,
    Query,
    Tool,
}

/// Charge a trusted principal against a fixed UTC minute shared by all servers.
/// Tính request của principal vào cửa sổ phút UTC dùng chung giữa các server.
pub(super) async fn charge(db: &MySqlPool, user: u64, budget: Budget) -> Result<(), McpAdminError> {
    let (scope, limit): (_, u16) = match budget {
        Budget::Mutation => ("mutation", 30),
        Budget::Query => ("query", 60),
        Budget::Tool => ("tool", 120),
    };
    let mut tx = db.begin().await?;
    let minute: u64 = sqlx::query_scalar("SELECT CAST(FLOOR(UNIX_TIMESTAMP()/60) AS UNSIGNED)")
        .fetch_one(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO mcp_admin_rate_windows VALUES (?,?,?,1)
        ON DUPLICATE KEY UPDATE used=IF(window_minute < VALUES(window_minute),1,LEAST(used+1,?)),
        window_minute=GREATEST(window_minute,VALUES(window_minute))",
    )
    .bind(user)
    .bind(scope)
    .bind(minute)
    .bind(limit + 1)
    .execute(&mut *tx)
    .await?;
    let used: u16 =
        sqlx::query_scalar("SELECT used FROM mcp_admin_rate_windows WHERE user_id=? AND scope=?")
            .bind(user)
            .bind(scope)
            .fetch_one(&mut *tx)
            .await?;
    tx.commit().await?;
    if used > limit {
        return Err(McpAdminError::RateLimit(60));
    }
    Ok(())
}
