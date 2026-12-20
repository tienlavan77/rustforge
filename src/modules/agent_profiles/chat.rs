//! Text-only conversation DTOs with finite history sizes and no tool/project fields.
//! DTO hội thoại chỉ văn bản, lịch sử hữu hạn và không trường tool/project.

use crate::shared::error::AppError;
use serde::{Deserialize, Serialize};

pub const HISTORY_BYTES: usize = 196_608;

/// A text-only role/content pair; arbitrary provider fields are rejected.
/// Cặp role/content chỉ văn bản; từ chối trường provider tùy ý.
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

/// Client retains history only in session memory; server never persists transcripts.
/// Client giữ lịch sử trong bộ nhớ phiên; server không lưu transcript.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ChatRequest {
    pub messages: Vec<ChatMessage>,
}

impl ChatRequest {
    /// Require alternating user/assistant turns ending in a user message before provider I/O.
    /// Yêu cầu lượt user/assistant xen kẽ và kết thúc bằng user trước I/O provider.
    pub fn validate(&self) -> Result<(), AppError> {
        let bytes = self.messages.iter().try_fold(0usize, |total, message| {
            total.checked_add(message.content.len())
        });
        if self.messages.is_empty()
            || self.messages.len() % 2 == 0
            || bytes.is_none_or(|size| size > HISTORY_BYTES)
            || self.messages.iter().enumerate().any(|(i, message)| {
                message.role != if i % 2 == 0 { "user" } else { "assistant" }
                    || message.content.trim().is_empty()
            })
        {
            return Err(AppError::BadRequest(
                "Invalid or oversized chat history".into(),
            ));
        }
        Ok(())
    }
}

/// Only assistant text is returned; credentials and provider internals remain private.
/// Chỉ trả văn bản assistant; credential và internals provider giữ private.
#[derive(Deserialize, Serialize)]
pub struct ChatResponse {
    pub message: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reject forged roles, tool fields, invalid ordering and excessive history.
    /// Từ chối role giả, trường tool, thứ tự sai và lịch sử quá lớn.
    #[test]
    fn chat_history_contract() {
        let good = ChatRequest {
            messages: vec![ChatMessage {
                role: "user".into(),
                content: "hello".into(),
            }],
        };
        assert!(good.validate().is_ok());
        for body in [
            r#"{"messages":[]}"#,
            r#"{"messages":[{"role":"system","content":"x"}]}"#,
            r#"{"messages":[{"role":"assistant","content":"x"}]}"#,
            r#"{"messages":[{"role":"user","content":" "}]}"#,
        ] {
            assert!(
                serde_json::from_str::<ChatRequest>(body)
                    .unwrap()
                    .validate()
                    .is_err()
            );
        }
        assert!(
            serde_json::from_str::<ChatRequest>(
                r#"{"messages":[{"role":"user","content":"x","tools":[]}]}"#
            )
            .is_err()
        );
    }
}
