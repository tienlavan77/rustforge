//! Deterministic additive summaries for older chat exchanges.
//! Summary deterministic bổ sung cho các lượt chat cũ hơn.
//!
//! The checkpoint is an optimization and never replaces the canonical JSONL transcript.
//! Checkpoint chỉ là tối ưu hóa và không bao giờ thay transcript JSONL canonical.

use super::{message_store, model::ChatTurn};
use crate::shared::error::AppError;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub(crate) const POLICY_VERSION: &str = "deterministic_prefix_v1";
pub(crate) const COUNTER_SOURCE: &str = "utf8_bytes_v1";
const MAX_SUMMARY_BYTES: usize = 65_536;
const SNIPPET_BYTES: usize = 256;

/// Persisted deterministic checkpoint metadata bound to one owner/project/session.
/// Metadata checkpoint deterministic gắn với owner/project/session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Checkpoint {
    pub policy_version: String,
    pub generation: u64,
    pub covered_through_sequence: u64,
    pub prefix_digest: String,
    pub summary_checksum: String,
    pub summary: String,
    pub estimated_bytes: u64,
    pub counter_source: String,
}

/// Build a bounded summary for the completed prefix outside the recent raw window.
/// Tạo summary bounded cho prefix đã hoàn tất nằm ngoài cửa sổ raw gần nhất.
pub(crate) fn build(turns: &[ChatTurn], generation: u64) -> Option<Checkpoint> {
    let completed: Vec<&ChatTurn> = turns
        .iter()
        .filter(|turn| turn.status == "completed" && turn.agent.is_some())
        .collect();
    let omitted = completed
        .len()
        .saturating_sub(super::context::RECENT_EXCHANGES);
    if omitted == 0 {
        return None;
    }
    let prefix_end = completed[omitted - 1].sequence;
    let prefix_turns: Vec<&ChatTurn> = turns
        .iter()
        .filter(|turn| turn.sequence <= prefix_end)
        .collect();
    let prefix_bytes = message_store::encode(
        &prefix_turns
            .iter()
            .map(|turn| (*turn).clone())
            .collect::<Vec<_>>(),
    )
    .ok()?;
    let mut lines = Vec::new();
    for turn in completed.into_iter().take(omitted) {
        let agent = turn.agent.as_ref()?;
        lines.push(serde_json::json!({
            "sequence": turn.sequence,
            "user": snippet(&turn.owner.content),
            "assistant": snippet(&agent.content),
        }));
    }
    let mut summary = serde_json::to_string(&serde_json::json!({
        "schema_version": 1,
        "policy_version": POLICY_VERSION,
        "exchanges": lines,
    }))
    .ok()?;
    if summary.len() > MAX_SUMMARY_BYTES {
        return None;
    }
    // Keep checksum independent from SQL formatting and ensure byte accounting is explicit.
    // Checksum độc lập với format SQL và giữ thống kê byte tường minh.
    let summary_checksum = digest(summary.as_bytes());
    Some(Checkpoint {
        policy_version: POLICY_VERSION.into(),
        generation,
        covered_through_sequence: prefix_end,
        prefix_digest: digest(&prefix_bytes),
        summary_checksum,
        estimated_bytes: summary.len() as u64,
        counter_source: COUNTER_SOURCE.into(),
        summary: std::mem::take(&mut summary),
    })
}

/// Validate a checkpoint against the unchanged transcript prefix before reuse.
/// Xác thực checkpoint với prefix transcript không đổi trước khi dùng lại.
pub(crate) fn validate(checkpoint: &Checkpoint, turns: &[ChatTurn]) -> bool {
    if checkpoint.policy_version != POLICY_VERSION
        || checkpoint.counter_source != COUNTER_SOURCE
        || checkpoint.summary.len() > MAX_SUMMARY_BYTES
        || checkpoint.estimated_bytes != checkpoint.summary.len() as u64
        || digest(checkpoint.summary.as_bytes()) != checkpoint.summary_checksum
    {
        return false;
    }
    let prefix: Vec<ChatTurn> = turns
        .iter()
        .filter(|turn| turn.sequence <= checkpoint.covered_through_sequence)
        .cloned()
        .collect();
    let Ok(bytes) = message_store::encode(&prefix) else {
        return false;
    };
    digest(&bytes) == checkpoint.prefix_digest
}

/// Return a bounded UTF-8 snippet without splitting a code point.
/// Trả snippet UTF-8 bounded mà không cắt giữa code point.
fn snippet(value: &str) -> String {
    if value.len() <= SNIPPET_BYTES {
        return value.to_owned();
    }
    let mut end = SNIPPET_BYTES;
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &value[..end])
}

/// Calculate the stable checksum used by checkpoint and transcript bindings.
/// Tính checksum ổn định dùng để ràng buộc checkpoint và transcript.
fn digest(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("sha256:{:x}", hasher.finalize())
}

/// Read a checkpoint only inside the authenticated session scope.
/// Đọc checkpoint chỉ trong scope session đã xác thực.
pub(crate) async fn load(
    conn: &mut sqlx::MySqlConnection,
    owner: u64,
    project: u64,
    session_id: &str,
) -> Result<Option<Checkpoint>, AppError> {
    let row: Option<(String, u64, u64, String, String, String, u64, String)> =
        sqlx::query_as("SELECT policy_version,generation,covered_through_sequence,prefix_digest,summary_checksum,summary,estimated_bytes,counter_source FROM chat_context_checkpoints WHERE session_id=? AND owner_user_id=? AND project_id=?")
            .bind(session_id).bind(owner).bind(project).fetch_optional(&mut *conn)
            .await.map_err(super::service::db_error)?;
    Ok(row.map(
        |(policy_version, generation, covered, prefix, checksum, summary, bytes, source)| {
            Checkpoint {
                policy_version,
                generation,
                covered_through_sequence: covered,
                prefix_digest: prefix,
                summary_checksum: checksum,
                summary,
                estimated_bytes: bytes,
                counter_source: source,
            }
        },
    ))
}

/// Publish a checkpoint with an owner/project/session upsert and no transcript rewrite.
/// Publish checkpoint bằng upsert đúng owner/project/session, không rewrite transcript.
pub(crate) async fn save(
    conn: &mut sqlx::MySqlConnection,
    owner: u64,
    project: u64,
    session_id: &str,
    checkpoint: &Checkpoint,
) -> Result<(), AppError> {
    sqlx::query("INSERT INTO chat_context_checkpoints(session_id,owner_user_id,project_id,policy_version,generation,covered_through_sequence,prefix_digest,summary_checksum,summary,estimated_bytes,counter_source) VALUES(?,?,?,?,?,?,?,?,?,?,?) ON DUPLICATE KEY UPDATE policy_version=VALUES(policy_version),generation=VALUES(generation),covered_through_sequence=VALUES(covered_through_sequence),prefix_digest=VALUES(prefix_digest),summary_checksum=VALUES(summary_checksum),summary=VALUES(summary),estimated_bytes=VALUES(estimated_bytes),counter_source=VALUES(counter_source)")
        .bind(session_id).bind(owner).bind(project).bind(&checkpoint.policy_version)
        .bind(checkpoint.generation).bind(checkpoint.covered_through_sequence)
        .bind(&checkpoint.prefix_digest).bind(&checkpoint.summary_checksum)
        .bind(&checkpoint.summary).bind(checkpoint.estimated_bytes).bind(&checkpoint.counter_source)
        .execute(conn).await.map_err(super::service::db_error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::chat_sessions::model::{ChatTurnAgent, ChatTurnOwner};

    /// Build a deterministic checkpoint and reject a stale transcript checksum.
    /// Tạo checkpoint deterministic và từ chối checksum transcript đã stale.
    #[test]
    fn checkpoint_is_bounded_and_stale_safe() {
        let turns = (1..=7)
            .map(|sequence| ChatTurn {
                usage: None,
                schema_version: 1,
                sequence,
                request_id: format!("{sequence:012x}"),
                owner: ChatTurnOwner {
                    content: format!("question {sequence}"),
                    created_at: "now".into(),
                },
                agent: Some(ChatTurnAgent {
                    content: format!("answer {sequence}"),
                    profile_id: 1,
                    provider: "openai".into(),
                    model: "test".into(),
                    created_at: "now".into(),
                    usage: None,
                }),
                status: "completed".into(),
                error_code: None,
            })
            .collect::<Vec<_>>();
        let checkpoint = build(&turns, 1).expect("seven exchanges create a prefix checkpoint");
        assert_eq!(checkpoint.covered_through_sequence, 2);
        assert!(validate(&checkpoint, &turns));
        let mut stale = turns.clone();
        stale[1].owner.content.push('x');
        assert!(!validate(&checkpoint, &stale));
        assert_eq!(checkpoint, build(&turns, 1).unwrap());
    }
}
