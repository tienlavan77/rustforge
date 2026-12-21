//! Scoped SQL metadata operations; JSONL contents never enter SQL.
//! Thao tác SQL metadata đúng scope; nội dung JSONL không đưa vào SQL.

use super::model::ChatSession;
use sqlx::{Acquire, MySqlConnection, MySqlPool};

const COLUMNS: &str = "CAST(id AS CHAR(12)) AS id,owner_user_id,project_id,profile_id,profile_version,title,status,message_file,file_sha256,last_sequence,timeline_sequence,timeline_sha256,timeline_pending_sha256,timeline_pending_sequence,deleting,pending_sha256,pending_sequence";

/// Look up exact owner/project/session metadata on the session lock connection.
/// Tra metadata đúng owner/project/session trên connection khóa session.
pub(super) async fn find(
    conn: &mut MySqlConnection,
    owner: u64,
    project: u64,
    id: &str,
) -> Result<Option<ChatSession>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM chat_sessions WHERE id=? AND owner_user_id=? AND project_id=?"
    ))
    .bind(id)
    .bind(owner)
    .bind(project)
    .fetch_optional(conn)
    .await
}

/// Return only a bounded page owned by this user/project.
/// Chỉ trả trang bounded thuộc user/project này.
pub(super) async fn list(
    pool: &MySqlPool,
    owner: u64,
    project: u64,
    offset: u64,
) -> Result<Vec<ChatSession>, sqlx::Error> {
    sqlx::query_as(&format!("SELECT {COLUMNS} FROM chat_sessions WHERE owner_user_id=? AND project_id=? ORDER BY updated_at DESC,id DESC LIMIT 50 OFFSET ?"))
        .bind(owner).bind(project).bind(offset).fetch_all(pool).await
}

/// Reserve a globally unique ID before any file is created.
/// Giữ ID duy nhất toàn hệ thống trước khi tạo file.
pub(super) async fn insert(
    conn: &mut MySqlConnection,
    input: &super::model::CreateChatSession,
    id: &str,
    path: &str,
    profile_version: u64,
) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO chat_sessions(id,owner_user_id,project_id,profile_id,profile_version,title,message_file) VALUES(?,?,?,?,?,?,?)")
        .bind(id).bind(input.owner_user_id).bind(input.project_id).bind(input.profile_id)
        .bind(profile_version).bind(input.title.as_deref()).bind(path).execute(conn).await?;
    Ok(())
}

/// Set a durable file-write intent, containing checksums only.
/// Đặt intent ghi file bền vững, chỉ chứa checksum.
pub(super) async fn intent(
    conn: &mut MySqlConnection,
    row: &ChatSession,
    checksum: &str,
    sequence: u64,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE chat_sessions SET pending_sha256=?,pending_sequence=? WHERE id=? AND owner_user_id=? AND project_id=?")
        .bind(checksum).bind(sequence).bind(&row.id).bind(row.owner_user_id).bind(row.project_id).execute(conn).await?;
    Ok(())
}

/// Commit a verified file snapshot and clear pending intent.
/// Commit snapshot file đã xác minh và xóa intent pending.
pub(super) async fn finish(
    conn: &mut MySqlConnection,
    row: &ChatSession,
    checksum: &str,
    sequence: u64,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE chat_sessions SET file_sha256=?,last_sequence=?,pending_sha256=NULL,pending_sequence=NULL,updated_at=CURRENT_TIMESTAMP(6) WHERE id=? AND owner_user_id=? AND project_id=?")
        .bind(checksum).bind(sequence).bind(&row.id).bind(row.owner_user_id).bind(row.project_id).execute(conn).await?;
    Ok(())
}

/// Clear an intent whose file replacement never happened.
/// Xóa intent khi thao tác thay file chưa xảy ra.
pub(super) async fn clear_intent(
    conn: &mut MySqlConnection,
    row: &ChatSession,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE chat_sessions SET pending_sha256=NULL,pending_sequence=NULL WHERE id=? AND owner_user_id=? AND project_id=?")
        .bind(&row.id).bind(row.owner_user_id).bind(row.project_id).execute(conn).await?;
    Ok(())
}

/// Delete one owner/project session row after the file has been removed.
/// Xóa row session đúng owner/project sau khi file đã được xóa.
pub(super) async fn delete(
    conn: &mut MySqlConnection,
    row: &ChatSession,
) -> Result<(), sqlx::Error> {
    let mut tx = conn.begin().await?;
    for table in [
        "chat_user_messages",
        "chat_user_message_index_state",
        "chat_session_participants",
    ] {
        sqlx::query(&format!(
            "DELETE FROM {table} WHERE session_id=? AND owner_user_id=? AND project_id=?"
        ))
        .bind(&row.id)
        .bind(row.owner_user_id)
        .bind(row.project_id)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("DELETE FROM chat_sessions WHERE id=? AND owner_user_id=? AND project_id=?")
        .bind(&row.id)
        .bind(row.owner_user_id)
        .bind(row.project_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Set open/closed state while holding the same session lock as message writes.
/// Đặt trạng thái open/closed trong cùng khóa session dùng ghi message.
pub(super) async fn status(
    conn: &mut MySqlConnection,
    row: &ChatSession,
    status: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE chat_sessions SET status=?,closed_at=IF(?='closed',CURRENT_TIMESTAMP(6),NULL),updated_at=CURRENT_TIMESTAMP(6) WHERE id=? AND owner_user_id=? AND project_id=?")
        .bind(status).bind(status).bind(&row.id).bind(row.owner_user_id).bind(row.project_id).execute(conn).await?;
    Ok(())
}

/// Set the first user message as the session title without changing an existing title.
/// Đặt message user đầu tiên làm tiêu đề nếu session chưa có title.
pub(super) async fn set_initial_title(
    conn: &mut MySqlConnection,
    row: &ChatSession,
    title: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE chat_sessions SET title=? WHERE id=? AND owner_user_id=? AND project_id=? AND (title IS NULL OR title='')")
        .bind(title)
        .bind(&row.id)
        .bind(row.owner_user_id)
        .bind(row.project_id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Persist the next timeline snapshot intent under the existing session lock.
/// Lưu intent snapshot timeline kế tiếp dưới khóa session hiện có.
pub(super) async fn timeline_intent(
    conn: &mut MySqlConnection,
    row: &ChatSession,
    sha: &str,
    sequence: u64,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE chat_sessions SET timeline_pending_sha256=?,timeline_pending_sequence=? WHERE id=? AND owner_user_id=? AND project_id=?")
        .bind(sha).bind(sequence).bind(&row.id).bind(row.owner_user_id).bind(row.project_id).execute(conn).await?;
    Ok(())
}

/// Publish only a verified canonical timeline checkpoint; keep turn sequence separate.
/// Chỉ publish checkpoint canonical đã xác minh; giữ sequence lượt riêng.
pub(super) async fn timeline_finish(
    conn: &mut MySqlConnection,
    row: &ChatSession,
    sha: &str,
    sequence: u64,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE chat_sessions SET timeline_sha256=?,timeline_sequence=?,timeline_pending_sha256=NULL,timeline_pending_sequence=NULL WHERE id=? AND owner_user_id=? AND project_id=?")
        .bind(sha).bind(sequence).bind(&row.id).bind(row.owner_user_id).bind(row.project_id).execute(conn).await?;
    Ok(())
}

/// Abandon an intent only when the old canonical snapshot still matches.
/// Bỏ intent chỉ khi snapshot canonical cũ vẫn khớp.
pub(super) async fn timeline_clear(
    conn: &mut MySqlConnection,
    row: &ChatSession,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE chat_sessions SET timeline_pending_sha256=NULL,timeline_pending_sequence=NULL WHERE id=? AND owner_user_id=? AND project_id=?")
        .bind(&row.id).bind(row.owner_user_id).bind(row.project_id).execute(conn).await?;
    Ok(())
}

/// Mark deletion durably so interrupted file removal can be retried without recreating history.
/// Đánh dấu xóa bền vững để retry không tái tạo lịch sử sau gián đoạn.
pub(super) async fn mark_deleting(
    conn: &mut MySqlConnection,
    row: &ChatSession,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE chat_sessions SET deleting=1 WHERE id=? AND owner_user_id=? AND project_id=?",
    )
    .bind(&row.id)
    .bind(row.owner_user_id)
    .bind(row.project_id)
    .execute(conn)
    .await?;
    Ok(())
}
