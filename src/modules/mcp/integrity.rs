//! Audit-chain digest calculation and bounded verification for MCP operations.
//! Tính digest chuỗi audit và verify có giới hạn cho vận hành MCP.

use futures_util::TryStreamExt;
use sha2::{Digest, Sha256};
use sqlx::{MySqlConnection, MySqlPool};

use super::error::McpAdminError;

/// Calculate a deterministic digest from safe audit metadata and the prior digest.
/// Tính digest deterministic từ metadata audit an toàn và digest trước đó.
pub(super) fn digest(
    previous: Option<&str>,
    mutation: &str,
    action: &str,
    outcome: &str,
    revision: u64,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(previous.unwrap_or(""));
    hasher.update([0]);
    hasher.update(mutation);
    hasher.update([0]);
    hasher.update(action);
    hasher.update([0]);
    hasher.update(outcome);
    hasher.update([0]);
    hasher.update(revision.to_string());
    format!("{:x}", hasher.finalize())
}

/// Verify sequence, previous digest and event digest without returning audit payloads.
/// Verify sequence, digest trước và digest event mà không trả payload audit.
pub(super) async fn verify(pool: &MySqlPool) -> Result<u64, McpAdminError> {
    let mut conn = pool.acquire().await?;
    verify_on(&mut conn).await
}

/// Stream one ordered snapshot through the verifier without a truncated prefix.
/// Kiểm tra tuần tự một snapshot mà không bỏ qua phần cuối chuỗi audit.
pub(super) async fn verify_on(conn: &mut MySqlConnection) -> Result<u64, McpAdminError> {
    type Row = (
        u64,
        String,
        String,
        String,
        u64,
        Option<String>,
        Option<String>,
    );
    let (total, legacy): (u64, u64) = sqlx::query_as(
        "SELECT CAST(COUNT(*) AS UNSIGNED), CAST(COUNT(CASE WHEN event_digest IS NULL AND previous_digest IS NULL THEN 1 END) AS UNSIGNED) FROM mcp_audit_events",
    )
    .fetch_one(&mut *conn)
    .await?;
    // Rows created before integrity metadata are accepted as legacy evidence.
    // Các row tạo trước metadata integrity được chấp nhận như bằng chứng legacy.
    if total > 0 && legacy == total {
        return Ok(total);
    }
    let incomplete: u64 = sqlx::query_scalar(
        "SELECT CAST(COUNT(*) AS UNSIGNED) FROM mcp_audit_events WHERE event_digest IS NULL OR (event_id > 1 AND previous_digest IS NULL)",
    )
    .fetch_one(&mut *conn)
    .await?;
    if incomplete > 0 {
        return Err(McpAdminError::Unavailable);
    }
    let mut rows = sqlx::query_as::<_, Row>(
        "SELECT event_id,mutation_id,action,outcome,CAST(COALESCE(registry_revision,0) AS UNSIGNED),previous_digest,event_digest FROM mcp_audit_events ORDER BY event_id ASC"
    ).fetch(conn);
    let mut previous = None;
    let mut count = 0;
    while let Some((event_id, mutation, action, outcome, revision, row_previous, row_digest)) =
        rows.try_next().await?
    {
        if event_id == 0 || row_previous != previous {
            return Err(McpAdminError::Unavailable);
        }
        let actual = digest(previous.as_deref(), &mutation, &action, &outcome, revision);
        if row_digest.as_deref() != Some(actual.as_str()) {
            return Err(McpAdminError::Unavailable);
        }
        previous = row_digest;
        count += 1;
    }
    Ok(count)
}
