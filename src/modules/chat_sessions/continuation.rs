//! Bounded provider-round continuation envelopes stored beside a session transcript.
//! Lưu envelope continuation bounded của từng vòng provider cạnh transcript session.

use crate::{
    modules::files::{error::FileServiceError, service::FileService},
    shared::error::AppError,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const MAX_BYTES: usize = 128 * 1024 * 1024;
const MAX_ENVELOPE: usize = 16 * 1024 * 1024;

/// Durable state for one provider request without retaining credentials or raw bodies.
/// Trạng thái bền vững của request, không giữ credential hay raw body không giới hạn.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Envelope {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<super::model::ChatUsage>,
    pub schema_version: u8,
    pub provider: String,
    pub request_id: String,
    pub round: u64,
    pub state: String,
    pub history_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history: Option<serde_json::Value>,
    #[serde(default)]
    pub profile_version: Option<u64>,
    #[serde(default)]
    pub catalog_sha256: Option<String>,
    #[serde(default)]
    pub final_text: Option<String>,
    #[serde(default)]
    pub workspace_open: bool,
    pub response_sha256: Option<String>,
    pub provider_message_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_projection: Option<serde_json::Value>,
    pub completed_tool_calls: Vec<String>,
    pub updated_at: String,
}

/// Read the last valid append-only transition for a session.
/// Đọc transition hợp lệ cuối cùng từ JSONL append-only của session.
pub(crate) async fn latest(
    files: &FileService,
    conn: &mut sqlx::MySqlConnection,
    row: &super::model::ChatSession,
) -> Result<Option<Envelope>, AppError> {
    let project_id = row.project_id;
    let session_id = &row.id;
    let bytes = match files
        .read_file_bounded(project_id, &path(session_id)?, MAX_BYTES)
        .await
    {
        Ok(bytes) => bytes,
        Err(FileServiceError::FileNotFound) => return Ok(None),
        Err(error) => return Err(AppError::InternalServerError(error.to_string())),
    };
    verify_anchor(conn, row, &bytes).await?;
    let mut latest = None;
    if !bytes.is_empty() && !bytes.ends_with(b"\n") {
        return Err(AppError::Conflict(
            "Continuation JSONL is incomplete".into(),
        ));
    }
    for line in bytes
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
    {
        if line.len() > MAX_ENVELOPE {
            return Err(AppError::Conflict(
                "Continuation envelope exceeds bound".into(),
            ));
        }
        latest = Some(
            serde_json::from_slice::<Envelope>(line)
                .map_err(|_| AppError::Conflict("Continuation JSONL is corrupt".into()))?,
        );
    }
    Ok(latest)
}

/// Resolve the generated continuation sidecar for a validated session ID.
/// Resolve sidecar continuation được sinh từ session ID đã kiểm tra.
pub(crate) fn path(session_id: &str) -> Result<String, AppError> {
    super::message_store::validate_id(session_id)?;
    Ok(format!(
        ".forgerust/messages/session-{session_id}.continuation.jsonl"
    ))
}

/// Calculate the stable digest used to bind a provider history snapshot.
/// Tính digest ổn định để bind snapshot lịch sử gửi provider.
pub(crate) fn digest(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("sha256:{:x}", hasher.finalize())
}

/// Validate complete wire pairs and binding before any provider-only replay.
/// Kiểm tra wire call/result đầy đủ và binding trước khi chỉ gửi lại provider.
pub(crate) fn resumable(
    saved: &Envelope,
    request: &str,
    provider: &str,
    version: Option<u64>,
) -> bool {
    if !matches!(provider, "anthropic" | "openai")
        || saved.schema_version != 1
        || saved.request_id != request
        || saved.provider != provider
        || saved.profile_version != version
        || saved.workspace_open
        || !matches!(saved.state.as_str(), "ready" | "dispatching" | "completed")
    {
        return false;
    }
    let Some(history) = &saved.history else {
        return false;
    };
    let Ok(bytes) = serde_json::to_vec(history) else {
        return false;
    };
    if digest(&bytes) != saved.history_sha256 {
        return false;
    }
    let Some(items) = history.as_array() else {
        return false;
    };
    let mut pending = std::collections::BTreeSet::new();
    for item in items {
        if provider == "openai" {
            if item["type"] == "function_call" {
                let Some(id) = item["call_id"].as_str() else {
                    return false;
                };
                if !pending.insert(id.to_owned()) {
                    return false;
                }
            } else if item["type"] == "function_call_output" {
                let Some(id) = item["call_id"].as_str() else {
                    return false;
                };
                if !pending.remove(id) {
                    return false;
                }
            }
        } else if provider == "anthropic" {
            if let Some(blocks) = item["content"].as_array() {
                for block in blocks {
                    if block["type"] == "tool_use" {
                        let Some(id) = block["id"].as_str() else {
                            return false;
                        };
                        if !pending.insert(id.to_owned()) {
                            return false;
                        }
                    } else if block["type"] == "tool_result" {
                        let Some(id) = block["tool_use_id"].as_str() else {
                            return false;
                        };
                        if !pending.remove(id) {
                            return false;
                        }
                    }
                }
            }
        } else {
            return false;
        }
    }
    pending.is_empty()
}

/// Replace the bounded continuation sidecar atomically through FileService.
/// Thay sidecar continuation bounded atomic qua FileService.
pub(crate) async fn append(
    files: &FileService,
    conn: &mut sqlx::MySqlConnection,
    row: &super::model::ChatSession,
    envelope: &Envelope,
) -> Result<(), AppError> {
    let project_id = row.project_id;
    let session_id = &row.id;
    let line = serde_json::to_vec(envelope)
        .map_err(|_| AppError::InternalServerError("Continuation encoding failed".into()))?;
    if line.len() > MAX_ENVELOPE {
        return Err(AppError::TooManyRequests);
    }
    let relative = path(session_id)?;
    let old = match files
        .read_file_bounded(project_id, &relative, MAX_BYTES)
        .await
    {
        Ok(old) => old,
        Err(FileServiceError::FileNotFound) => Vec::new(),
        Err(error) => return Err(AppError::InternalServerError(error.to_string())),
    };
    if !old.is_empty() {
        verify_anchor(conn, row, &old).await?;
    }
    let expected = (!old.is_empty()).then(|| digest(&old));
    let mut bytes = old;
    bytes.extend_from_slice(&line);
    bytes.push(b'\n');
    if bytes.len() > MAX_BYTES {
        return Err(AppError::TooManyRequests);
    }
    let sha = digest(&bytes);
    sqlx::query("INSERT INTO chat_continuations(session_id,owner_user_id,project_id,pending_sha256) VALUES(?,?,?,?) ON DUPLICATE KEY UPDATE pending_sha256=VALUES(pending_sha256)")
        .bind(&row.id).bind(row.owner_user_id).bind(row.project_id).bind(&sha)
        .execute(&mut *conn).await.map_err(super::service::db_error)?;
    files
        .write_file(project_id, &relative, &bytes, expected.as_deref())
        .await
        .map_err(|_| AppError::Conflict("Continuation sidecar changed".into()))?;
    verify_anchor(conn, row, &bytes).await?;
    Ok(())
}

/// Reconcile exact old/new file checksums against a scoped durable SQL intent.
/// Đối soát checksum file cũ/mới với intent SQL bền vững đúng scope.
async fn verify_anchor(
    conn: &mut sqlx::MySqlConnection,
    row: &super::model::ChatSession,
    bytes: &[u8],
) -> Result<(), AppError> {
    let anchor: Option<(Option<String>, Option<String>)> = sqlx::query_as("SELECT sha256,pending_sha256 FROM chat_continuations WHERE session_id=? AND owner_user_id=? AND project_id=?")
        .bind(&row.id).bind(row.owner_user_id).bind(row.project_id).fetch_optional(&mut *conn).await.map_err(super::service::db_error)?;
    let actual = digest(bytes);
    let Some((sha, pending)) = anchor else {
        return Err(AppError::Conflict(
            "Continuation checksum anchor missing".into(),
        ));
    };
    if sha.as_deref() != Some(&actual) && pending.as_deref() != Some(&actual) {
        return Err(AppError::Conflict("Continuation checksum mismatch".into()));
    }
    sqlx::query("UPDATE chat_continuations SET sha256=?,pending_sha256=NULL WHERE session_id=? AND owner_user_id=? AND project_id=?")
        .bind(actual).bind(&row.id).bind(row.owner_user_id).bind(row.project_id).execute(conn).await.map_err(super::service::db_error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Require exact checksums, profile binding and complete pairs for both wire protocols.
    /// Bắt buộc checksum/binding chính xác và cặp wire đầy đủ ở cả hai giao thức.
    #[test]
    fn resume_matrix_rejects_ambiguous_state_without_replay() {
        for (provider, history) in [
            (
                "openai",
                serde_json::json!([
                    {"type":"function_call","call_id":"call1","name":"file_read","arguments":"{}"},
                    {"type":"function_call_output","call_id":"call1","output":"ok"}
                ]),
            ),
            (
                "anthropic",
                serde_json::json!([
                    {"role":"assistant","content":[{"type":"thinking","thinking":"opaque","signature":"signature"},{"type":"tool_use","id":"call1","name":"file_read","input":{}}]},
                    {"role":"user","content":[{"type":"tool_result","tool_use_id":"call1","content":"ok"}]}
                ]),
            ),
        ] {
            let mut saved = Envelope {
                usage: None,
                schema_version: 1,
                provider: provider.into(),
                request_id: "abcdefabcdef".into(),
                round: 1,
                state: "ready".into(),
                history_sha256: digest(&serde_json::to_vec(&history).unwrap()),
                history: Some(history),
                profile_version: Some(1),
                catalog_sha256: Some("catalog".into()),
                final_text: None,
                workspace_open: false,
                response_sha256: None,
                provider_message_id: None,
                provider_projection: None,
                completed_tool_calls: vec!["call1".into()],
                updated_at: "now".into(),
            };
            assert!(resumable(&saved, "abcdefabcdef", provider, Some(1)));
            assert!(!resumable(&saved, "000000000000", provider, Some(1)));
            assert!(!resumable(&saved, "abcdefabcdef", provider, Some(2)));
            saved.workspace_open = true;
            assert!(!resumable(&saved, "abcdefabcdef", provider, Some(1)));
            saved.workspace_open = false;
            saved.state = "response_received".into();
            assert!(!resumable(&saved, "abcdefabcdef", provider, Some(1)));
            saved.state = "dispatching".into();
            assert!(resumable(&saved, "abcdefabcdef", provider, Some(1)));
            saved
                .history
                .as_mut()
                .unwrap()
                .as_array_mut()
                .unwrap()
                .pop();
            // Even a valid checksum cannot authorize a missing tool result.
            // Checksum hợp lệ cũng không cấp quyền resume khi thiếu tool result.
            saved.history_sha256 =
                digest(&serde_json::to_vec(saved.history.as_ref().unwrap()).unwrap());
            assert!(!resumable(&saved, "abcdefabcdef", provider, Some(1)));
            saved.history_sha256 = "tampered".into();
            assert!(!resumable(&saved, "abcdefabcdef", provider, Some(1)));
        }
    }

    #[test]
    fn digest_is_stable_and_path_is_confined() {
        assert_eq!(digest(b"x"), digest(b"x"));
        assert!(path("../../escape").is_err());
    }

    #[test]
    fn envelope_has_provider_and_round_state() {
        let value = serde_json::to_value(Envelope {
            usage: None,
            schema_version: 1,
            provider: "openai".into(),
            request_id: "abcdefabcdef".into(),
            round: 2,
            state: "response_received".into(),
            history_sha256: digest(b"history"),
            history: Some(serde_json::json!([])),
            profile_version: Some(1),
            catalog_sha256: None,
            final_text: None,
            workspace_open: false,
            response_sha256: None,
            provider_message_id: Some("resp_1".into()),
            provider_projection: Some(serde_json::json!([])),
            completed_tool_calls: vec![],
            updated_at: "now".into(),
        })
        .unwrap();
        assert_eq!(value["provider"], "openai");
        assert_eq!(value["round"], 2);
    }

    /// Reject missing history or an intermediate response state before automatic resume.
    /// Từ chối history thiếu hoặc state response trung gian trước automatic resume.
    #[test]
    fn resume_rejects_missing_history_and_intermediate_state() {
        let history = serde_json::json!([
            {"type":"function_call","call_id":"call1","name":"file_read","arguments":"{}"},
            {"type":"function_call_output","call_id":"call1","output":"ok"}
        ]);
        let mut saved = Envelope {
            usage: None,
            schema_version: 1,
            provider: "openai".into(),
            request_id: "abcdefabcdef".into(),
            round: 1,
            state: "completed".into(),
            history_sha256: digest(&serde_json::to_vec(&history).unwrap()),
            history: Some(history),
            profile_version: Some(1),
            catalog_sha256: Some("catalog".into()),
            final_text: Some("done".into()),
            workspace_open: false,
            response_sha256: None,
            provider_message_id: None,
            provider_projection: None,
            completed_tool_calls: vec!["call1".into()],
            updated_at: "now".into(),
        };
        assert!(resumable(&saved, "abcdefabcdef", "openai", Some(1)));
        saved.history = None;
        assert!(!resumable(&saved, "abcdefabcdef", "openai", Some(1)));
        saved.history = Some(serde_json::json!([]));
        saved.history_sha256 =
            digest(&serde_json::to_vec(saved.history.as_ref().unwrap()).unwrap());
        saved.state = "response_received".into();
        assert!(!resumable(&saved, "abcdefabcdef", "openai", Some(1)));
    }
}
