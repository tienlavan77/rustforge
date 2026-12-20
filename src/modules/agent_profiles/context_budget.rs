//! Estimate the complete serialized chat request before provider I/O without altering its protocol.
//! Ước lượng request chat serialize đầy đủ trước provider I/O, không sửa protocol.

use crate::shared::error::AppError;
use serde_json::Value;

const WIRE_BYTES: usize = 8 * 1_048_576;
const FALLBACK_TRIGGER: usize = 262_144;
const POLICY_CEILING: usize = 400_000;
const SAFETY_MARGIN: usize = 8_192;
const PROTOCOL_ALLOWANCE: usize = 1_024;

/// Host configuration for an endpoint/model pair; no capability is inferred from model names.
/// Cấu hình host cho cặp endpoint/model; không suy capability từ tên model.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Capability {
    endpoint: String,
    model: String,
    context_window: usize,
}

/// Validate the exact payload with an explicitly labelled conservative byte-based token estimate.
/// Kiểm payload thật bằng ước lượng token từ byte bảo thủ có nhãn tường minh.
pub(crate) fn validate(body: &Value, endpoint: &str, model: &str) -> Result<(), AppError> {
    let window = match std::env::var("FORGERUST_CHAT_CONTEXT_CAPABILITIES") {
        Ok(config) => {
            let entries: Vec<Capability> = serde_json::from_str(&config).map_err(|_| {
                AppError::UnprocessableEntity(
                    "Invalid chat context capabilities configuration".into(),
                )
            })?;
            let matches: Vec<_> = entries
                .iter()
                .filter(|entry| entry.endpoint == endpoint && entry.model == model)
                .collect();
            if matches.len() > 1 {
                return Err(AppError::UnprocessableEntity(
                    "Duplicate chat context capability".into(),
                ));
            }
            matches.first().map(|entry| entry.context_window)
        }
        Err(std::env::VarError::NotPresent) => None,
        Err(_) => {
            return Err(AppError::UnprocessableEntity(
                "Invalid chat context capabilities configuration".into(),
            ));
        }
    };
    let bytes = serde_json::to_vec(body)
        .map_err(|_| AppError::UpstreamProtocol)?
        .len();
    let reserve = body
        .get("max_output_tokens")
        .or_else(|| body.get("max_tokens"))
        .and_then(Value::as_u64)
        .and_then(|value| usize::try_from(value).ok())
        .ok_or(AppError::UpstreamProtocol)?;
    check(bytes, reserve, window)
}

/// Check accounting with a separately testable host capability and strict trigger boundary.
/// Kiểm accounting với capability host test riêng được và ranh giới trigger nghiêm ngặt.
fn check(bytes: usize, reserve: usize, window: Option<usize>) -> Result<(), AppError> {
    let trigger = window.map_or(FALLBACK_TRIGGER, |window| {
        window.saturating_sub(SAFETY_MARGIN).min(POLICY_CEILING)
    });
    let estimate = bytes
        .checked_add(PROTOCOL_ALLOWANCE)
        .and_then(|count| count.checked_add(reserve))
        .ok_or(AppError::ContextBudgetExceeded)?;
    let accepted = bytes <= WIRE_BYTES && estimate < trigger;
    tracing::debug!(target: "forgerust::chat::context", counter_source="serialized_utf8_byte_upper_estimate_v1", capability_source=if window.is_some() {"host_endpoint_model_config"} else {"fallback_policy_not_model_window"}, wire_bytes=bytes, projected_tokens_estimate=estimate, output_reserve=reserve, trigger, accepted, "provider payload budget checked");
    if !accepted {
        return Err(AppError::ContextBudgetExceeded);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reproduce boundary accounting including tools, Unicode and output without mutating context.
    /// Tái hiện budget gồm tool, Unicode và output, không sửa context.
    #[test]
    fn budget_accounts_for_complete_payload() {
        let body = serde_json::json!({"messages":[{"role":"user","content":"xin chào"}],"tools":[],"max_tokens":4096});
        let before = body.clone();
        validate(
            &body,
            "https://fixture.invalid/v1/messages",
            "budget-fixture",
        )
        .unwrap();
        assert_eq!(body, before);
        let mut large = body;
        large["tools"] = serde_json::json!([{"description":"x".repeat(FALLBACK_TRIGGER)}]);
        assert!(matches!(
            validate(
                &large,
                "https://fixture.invalid/v1/messages",
                "budget-fixture"
            ),
            Err(AppError::ContextBudgetExceeded)
        ));
        large["tools"] = serde_json::json!([]);
        large["max_tokens"] = serde_json::json!(FALLBACK_TRIGGER);
        assert!(matches!(
            validate(
                &large,
                "https://fixture.invalid/v1/messages",
                "budget-fixture"
            ),
            Err(AppError::ContextBudgetExceeded)
        ));
    }

    /// Account for reserve and safety margin at below/equal/above 400K and smaller windows.
    /// Tính reserve và safety margin tại dưới/bằng/trên 400K và window nhỏ hơn.
    #[test]
    fn budget_trigger_boundaries_and_smaller_model() {
        let reserve = 4096;
        let window = Some(500_000);
        for projected in [399_999usize, 400_000, 400_001] {
            let bytes = projected - reserve - PROTOCOL_ALLOWANCE;
            assert_eq!(check(bytes, reserve, window).is_ok(), projected < 400_000);
        }
        let small_window = 32_768;
        let boundary = small_window - SAFETY_MARGIN - reserve - PROTOCOL_ALLOWANCE;
        assert!(check(boundary - 1, reserve, Some(small_window)).is_ok());
        assert!(matches!(
            check(boundary, reserve, Some(small_window)),
            Err(AppError::ContextBudgetExceeded)
        ));
        assert!(check(1, 1, Some(100)).is_err());
        assert!(check(WIRE_BYTES + 1, 1, Some(usize::MAX)).is_err());
    }
}
