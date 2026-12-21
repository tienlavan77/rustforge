//! Pure three-exchange provider projection; durable transcripts and active tool chains stay intact.
//! Projection provider thuần giữ ba lượt; không cắt transcript bền vững hoặc chuỗi tool đang chạy.

use super::model::ChatTurn;
use crate::{
    modules::agent_profiles::chat::{ChatMessage, ChatRequest, HISTORY_BYTES},
    shared::error::AppError,
};

pub(crate) const RECENT_EXCHANGES: usize = 3;
const ROUND_HISTORY_BYTES: usize = 8 * 1_048_576;

/// Preserve the active protocol chain verbatim and apply its existing serialized byte guard.
/// Giữ nguyên chuỗi protocol đang chạy và áp guard byte serialize hiện có.
pub(crate) fn round_history(history: &serde_json::Value) -> Result<Vec<u8>, AppError> {
    let bytes = serde_json::to_vec(history).map_err(|_| AppError::BadGateway)?;
    if bytes.len() > ROUND_HISTORY_BYTES {
        return Err(AppError::ContextBudgetExceeded);
    }
    Ok(bytes)
}

/// A bounded provider projection with content-free accounting for diagnostics.
/// Projection provider giới hạn với thống kê không chứa nội dung để chẩn đoán.
pub(crate) struct ContextPlan {
    pub request: ChatRequest,
    pub selected: usize,
    pub omitted: usize,
    pub bytes: usize,
    pub degraded: bool,
}

/// Select a contiguous suffix of at most three completed exchanges within the byte budget.
/// Chọn đuôi liên tiếp tối đa năm lượt hoàn chỉnh trong budget byte.
/// Reserve the current message first and stop at the first oversized exchange, never skip it.
/// Chừa chỗ message mới trước, dừng tại lượt không vừa đầu tiên, không nhảy qua để lấy lượt cũ hơn.
pub(crate) fn plan(
    turns: &[ChatTurn],
    current: &str,
    budget: usize,
) -> Result<ContextPlan, AppError> {
    plan_with_summary(turns, current, budget, None)
}

/// Project recent exchanges and an already-validated prefix summary into the current user message.
/// Chiếu các lượt gần đây và summary prefix đã xác thực vào message user hiện tại.
pub(crate) fn plan_with_summary(
    turns: &[ChatTurn],
    current: &str,
    budget: usize,
    summary: Option<&str>,
) -> Result<ContextPlan, AppError> {
    if current.trim().is_empty() {
        return Err(AppError::BadRequest("Message must not be empty".into()));
    }
    let budget = budget.min(HISTORY_BYTES);
    let current = match summary.filter(|value| !value.trim().is_empty()) {
        Some(value) => {
            format!("[Earlier conversation summary]\n{value}\n[Current user message]\n{current}")
        }
        None => current.to_owned(),
    };
    if current.len() > budget {
        return Err(AppError::ContextBudgetExceeded);
    }
    let eligible: Vec<_> = turns
        .iter()
        .filter(|turn| turn.status == "completed" && turn.agent.is_some())
        .collect();
    let mut selected = Vec::new();
    let mut bytes = current.len();
    let mut degraded = false;
    for turn in eligible.iter().rev().take(RECENT_EXCHANGES) {
        let agent = turn
            .agent
            .as_ref()
            .ok_or_else(|| AppError::Conflict("Session transcript is corrupt".into()))?;
        if turn.owner.content.trim().is_empty() || agent.content.trim().is_empty() {
            return Err(AppError::Conflict("Session transcript is corrupt".into()));
        }
        let fits = turn
            .owner
            .content
            .len()
            .checked_add(agent.content.len())
            .and_then(|size| bytes.checked_add(size));
        let Some(next) = fits.filter(|size| *size <= budget) else {
            degraded = true;
            break;
        };
        bytes = next;
        selected.push(*turn);
    }
    let count = selected.len();
    let mut messages = Vec::with_capacity(count * 2 + 1);
    for turn in selected.into_iter().rev() {
        let agent = turn
            .agent
            .as_ref()
            .ok_or_else(|| AppError::Conflict("Session transcript is corrupt".into()))?;
        messages.push(ChatMessage {
            role: "user".into(),
            content: turn.owner.content.clone(),
        });
        messages.push(ChatMessage {
            role: "assistant".into(),
            content: agent.content.clone(),
        });
    }
    messages.push(ChatMessage {
        role: "user".into(),
        content: current,
    });
    let request = ChatRequest { messages };
    request.validate()?;
    Ok(ContextPlan {
        request,
        selected: count,
        omitted: eligible.len() - count,
        bytes,
        degraded,
    })
}
