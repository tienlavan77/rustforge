//! Bounded MCP control-plane backup and restore verification helpers.
//! Helper backup và verify restore control plane MCP có giới hạn.

use serde::Serialize;
use sqlx::MySqlPool;

use super::{error::McpAdminError, integrity};

#[derive(Debug, Serialize)]
pub(super) struct BackupManifest {
    pub revision: u64,
    pub tools: u64,
    pub audit_events: u64,
    pub integrity_events: u64,
    /// Declare that the MCP endpoint is metadata-only and never a dump channel.
    /// Khẳng định endpoint MCP chỉ metadata và không phải kênh xuất bản dump.
    pub scope: &'static str,
    /// Delegate physical backup, encryption, and retention ownership to deployment operators.
    /// Giao quyền backup vật lý, mã hóa và retention cho operator triển khai.
    pub physical_backup_owner: &'static str,
}

/// Produce metadata-only backup evidence without exporting secrets or content.
/// Tạo bằng chứng backup chỉ metadata, không export bí mật hoặc content.
pub(super) async fn manifest(pool: &MySqlPool) -> Result<BackupManifest, McpAdminError> {
    let revision: u64 = sqlx::query_scalar(
        "SELECT CAST(revision AS UNSIGNED) FROM mcp_registry_head WHERE singleton=1",
    )
    .fetch_one(pool)
    .await?;
    let tools: u64 = sqlx::query_scalar("SELECT CAST(COUNT(*) AS UNSIGNED) FROM mcp_tools")
        .fetch_one(pool)
        .await?;
    let audit_events: u64 =
        sqlx::query_scalar("SELECT CAST(COUNT(*) AS UNSIGNED) FROM mcp_audit_events")
            .fetch_one(pool)
            .await?;
    let integrity_events = integrity::verify(pool).await?;
    Ok(BackupManifest {
        revision,
        tools,
        audit_events,
        integrity_events,
        scope: "metadata_only",
        physical_backup_owner: "database_operator",
    })
}
