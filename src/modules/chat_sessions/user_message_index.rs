//! Transactional user-message projection from verified canonical JSONL snapshots.
//! Projection user message theo transaction từ snapshot JSONL canonical đã xác minh.
use super::{
    model::{ChatSession, ChatTurn},
    repository,
    service::db_error,
};
use crate::{modules::files::checksum, shared::error::AppError};
use sqlx::{Acquire, MySqlConnection};

/// Publish metadata and its user-only search projection in one database transaction.
/// Publish metadata và search projection chỉ user trong cùng transaction database.
pub(super) async fn publish(
    conn: &mut MySqlConnection,
    row: &ChatSession,
    sha: &str,
    sequence: u64,
    turns: &[ChatTurn],
) -> Result<(), AppError> {
    let mut tx = conn.begin().await.map_err(db_error)?;
    let existing: Vec<(u64,String,String,String)> = sqlx::query_as("SELECT turn_sequence,CAST(request_id AS CHAR CHARACTER SET utf8mb4),content_sha256,CAST(CONCAT('sha256:',SHA2(content,256)) AS CHAR CHARACTER SET utf8mb4) FROM chat_user_messages WHERE owner_user_id=? AND project_id=? AND session_id=? ORDER BY turn_sequence")
        .bind(row.owner_user_id).bind(row.project_id).bind(&row.id).fetch_all(&mut *tx).await.map_err(db_error)?;
    let existing: std::collections::HashMap<_, _> = existing
        .into_iter()
        .map(|(sequence, request, digest, actual)| (sequence, (request, digest, actual)))
        .collect();
    if existing.len() > turns.len() {
        return Err(AppError::Conflict(
            "User message index extends beyond canonical snapshot".into(),
        ));
    }
    let mut participants: std::collections::HashMap<u64, Vec<&ChatTurn>> =
        std::collections::HashMap::new();
    for turn in turns {
        let digest = checksum::calculate(turn.owner.content.as_bytes());
        if let Some((request, hash, actual)) = existing.get(&turn.sequence) {
            if request != &turn.request_id || hash != &digest || actual != &digest {
                return Err(AppError::Conflict(
                    "User message index integrity mismatch".into(),
                ));
            }
        } else {
            sqlx::query("INSERT INTO chat_user_messages(session_id,owner_user_id,project_id,turn_sequence,request_id,content,content_sha256,created_at) VALUES(?,?,?,?,?,?,?,?)")
                .bind(&row.id).bind(row.owner_user_id).bind(row.project_id).bind(turn.sequence).bind(&turn.request_id).bind(&turn.owner.content).bind(digest).bind(&turn.owner.created_at).execute(&mut *tx).await.map_err(db_error)?;
        }
        if let Some(agent) = &turn.agent {
            participants.entry(agent.profile_id).or_default().push(turn);
        }
    }
    for (profile, turns) in participants {
        for turn in [turns.first(), turns.last()].into_iter().flatten() {
            if let Some(agent) = &turn.agent {
                participate(&mut tx, row, profile, turn.sequence, &agent.created_at).await?;
            }
        }
    }
    repository::finish(&mut tx, row, sha, sequence)
        .await
        .map_err(db_error)?;
    sqlx::query("INSERT INTO chat_user_message_index_state(session_id,owner_user_id,project_id,indexed_through_sequence,source_file_sha256) VALUES(?,?,?,?,?) ON DUPLICATE KEY UPDATE indexed_through_sequence=VALUES(indexed_through_sequence),source_file_sha256=VALUES(source_file_sha256)")
        .bind(&row.id).bind(row.owner_user_id).bind(row.project_id).bind(sequence).bind(sha).execute(&mut *tx).await.map_err(db_error)?;
    tx.commit().await.map_err(db_error)
}

/// Record participation only after actual provider response evidence is available.
/// Ghi participation chỉ khi có bằng chứng response provider thật.
pub(super) async fn participate(
    conn: &mut MySqlConnection,
    row: &ChatSession,
    profile: u64,
    sequence: u64,
    at: &str,
) -> Result<(), AppError> {
    sqlx::query("INSERT INTO chat_session_participants(session_id,owner_user_id,project_id,profile_id,first_sequence,last_sequence,first_participated_at,last_participated_at) VALUES(?,?,?,?,?,?,?,?) ON DUPLICATE KEY UPDATE first_participated_at=IF(VALUES(first_sequence)<first_sequence,VALUES(first_participated_at),first_participated_at),last_participated_at=IF(VALUES(last_sequence)>=last_sequence,VALUES(last_participated_at),last_participated_at),first_sequence=LEAST(first_sequence,VALUES(first_sequence)),last_sequence=GREATEST(last_sequence,VALUES(last_sequence))")
        .bind(&row.id).bind(row.owner_user_id).bind(row.project_id).bind(profile).bind(sequence).bind(sequence).bind(at).bind(at).execute(conn).await.map_err(db_error)?;
    Ok(())
}

/// Rebuild damaged derived rows under the caller's session lock, publishing atomically.
/// Rebuild row dẫn xuất hỏng dưới session lock của caller, publish nguyên tử.
pub(super) async fn rebuild(
    conn: &mut MySqlConnection,
    row: &ChatSession,
    sha: &str,
    turns: &[ChatTurn],
) -> Result<(), AppError> {
    let mut tx = conn.begin().await.map_err(db_error)?;
    sqlx::query(
        "DELETE FROM chat_user_messages WHERE owner_user_id=? AND project_id=? AND session_id=?",
    )
    .bind(row.owner_user_id)
    .bind(row.project_id)
    .bind(&row.id)
    .execute(&mut *tx)
    .await
    .map_err(db_error)?;
    publish(&mut tx, row, sha, row.last_sequence, turns).await?;
    tx.commit().await.map_err(db_error)
}
