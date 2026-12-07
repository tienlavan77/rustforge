//! Append-only, redacted MCP control-plane audit persistence and queries.
//! Persistence và truy vấn audit control plane MCP chỉ append, đã loại bí mật.

use sqlx::{MySqlConnection, MySqlPool};

use super::{error::McpAdminError, integrity};

/// Redacted audit record returned by the admin API.
/// Bản ghi audit đã lọc được trả bởi admin API.
#[derive(Debug, serde::Serialize, sqlx::FromRow)]
pub struct AuditEvent {
    pub event_id: u64,
    pub mutation_id: String,
    pub actor_id: Option<u64>,
    pub action: String,
    pub resource_type: String,
    pub resource_id: String,
    pub outcome: String,
    pub reason_code: String,
    pub registry_revision: Option<u64>,
    pub correlation_id: String,
}

/// Append one bounded control-plane event without storing request payloads or secrets.
/// Ghi một event control plane có giới hạn mà không lưu payload hay bí mật.
pub(super) async fn append(
    conn: &mut MySqlConnection,
    mutation_id: &str,
    actor_id: u64,
    action: &str,
    resource_id: &str,
    outcome: &str,
    reason_code: &str,
    registry_revision: u64,
    correlation_id: &str,
) -> Result<(), McpAdminError> {
    let previous: Option<Option<String>> = sqlx::query_scalar(
        "SELECT event_digest FROM mcp_audit_events ORDER BY event_id DESC LIMIT 1",
    )
    .fetch_optional(&mut *conn)
    .await?;
    let previous = previous.flatten();
    let event_digest = integrity::digest(
        previous.as_deref(),
        mutation_id,
        action,
        outcome,
        registry_revision,
    );
    let result = sqlx::query("INSERT INTO mcp_audit_events (mutation_id,actor_id,action,resource_type,resource_id,outcome,reason_code,registry_revision,correlation_id,previous_digest,event_digest) VALUES (?,?,?,'mcp_tool',?,?,?,?,?,?,?)")
        .bind(mutation_id).bind(actor_id).bind(action).bind(resource_id)
        .bind(outcome).bind(reason_code).bind(registry_revision).bind(correlation_id).bind(previous).bind(event_digest)
        .execute(conn).await;
    match result {
        Ok(_) => Ok(()),
        Err(sqlx::Error::Database(error))
            if outcome == "rejected" && error.is_unique_violation() =>
        {
            Ok(())
        }
        Err(error) => Err(error.into()),
    }
}

/// Return deterministic, bounded audit records for authenticated administrators.
/// Trả audit deterministic, có giới hạn cho administrator đã xác thực.
pub async fn list(
    pool: &MySqlPool,
    limit: u32,
    before: Option<u64>,
) -> Result<Vec<AuditEvent>, McpAdminError> {
    let limit = limit.clamp(1, 100);
    sqlx::query_as("SELECT event_id,mutation_id,actor_id,action,resource_type,resource_id,outcome,reason_code,registry_revision,correlation_id FROM mcp_audit_events WHERE event_id < ? AND archived_at IS NULL ORDER BY event_id DESC LIMIT ?")
        .bind(before.unwrap_or(u64::MAX)).bind(limit).fetch_all(pool).await.map_err(|_| McpAdminError::Unavailable)
}

/// Soft-archive bounded audit rows without deleting append-only evidence.
/// Soft-archive audit có giới hạn mà không xóa bằng chứng append-only.
pub(super) async fn archive_before(pool: &MySqlPool, before: u64) -> Result<u64, McpAdminError> {
    let mut tx = pool.begin().await?;
    // Serialize verification and retention with the existing audit writer lock.
    // Tuần tự hóa kiểm tra và retention bằng khóa hiện có của luồng ghi audit.
    sqlx::query("SELECT revision FROM mcp_registry_head WHERE singleton=1 FOR UPDATE")
        .fetch_one(&mut *tx)
        .await?;
    integrity::verify_on(&mut tx).await?;
    let result = sqlx::query(
        "UPDATE mcp_audit_events SET archived_at=UTC_TIMESTAMP(6)
        WHERE event_id < ? AND archived_at IS NULL
        AND created_at < CURRENT_TIMESTAMP(6) - INTERVAL 30 DAY ORDER BY event_id LIMIT 1000",
    )
    .bind(before)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(result.rows_affected())
}

/// Count only the fixed audit outcomes so stored text cannot become a metric label.
/// Chỉ đếm các outcome cố định để dữ liệu đã lưu không thành nhãn metric.
pub(super) async fn outcome_counts(pool: &MySqlPool) -> Result<serde_json::Value, McpAdminError> {
    let row: (i64, i64, i64) = sqlx::query_as(
        "SELECT COUNT(CASE WHEN outcome='committed' THEN 1 END),
            COUNT(CASE WHEN outcome='accepted' THEN 1 END), COUNT(CASE WHEN outcome='rejected' THEN 1 END)
            FROM mcp_audit_events"
    ).fetch_one(pool).await?;
    Ok(serde_json::json!({"committed":row.0,"accepted":row.1,"rejected":row.2}))
}
