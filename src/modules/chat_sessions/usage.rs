//! Provider usage normalization, per-round accounting and durable display helpers.
//! Chuẩn hóa usage provider, thống kê từng round và helper hiển thị bền vững.
use super::model::ChatUsage;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One response's counters; input includes cache tokens for a consistent provider-independent total.
/// Bộ đếm một response; input gồm token cache để tổng nhất quán giữa provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatRoundUsage {
    pub round: u64,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub cache_read_tokens: Option<u64>,
    pub cache_write_tokens: Option<u64>,
    pub latency_ms: u64,
}

impl ChatUsage {
    /// Add each round at most once, preserving missing values and explicit provider zeroes.
    /// Cộng mỗi round tối đa một lần, giữ giá trị thiếu và số không provider trả rõ.
    pub(crate) fn record(&mut self, round: u64, value: &Value, anthropic: bool, latency_ms: u64) {
        if self.round_usage.iter().any(|r| r.round == round) {
            return;
        }
        let u = &value["usage"];
        let read = if anthropic {
            u["cache_read_input_tokens"].as_u64()
        } else {
            u["input_tokens_details"]["cached_tokens"]
                .as_u64()
                .or_else(|| u["prompt_tokens_details"]["cached_tokens"].as_u64())
        };
        let write = if anthropic {
            u["cache_creation_input_tokens"].as_u64()
        } else {
            None
        };
        let raw = u["input_tokens"]
            .as_u64()
            .or_else(|| u["prompt_tokens"].as_u64());
        // Anthropic reports uncached input separately; OpenAI includes cached input in input_tokens.
        // Anthropic tách input chưa cache; OpenAI đã gồm cache trong input_tokens.
        let input = raw.map(|v| {
            if anthropic {
                v.saturating_add(read.unwrap_or(0))
                    .saturating_add(write.unwrap_or(0))
            } else {
                v
            }
        });
        let item = ChatRoundUsage {
            round,
            input_tokens: input,
            output_tokens: u["output_tokens"]
                .as_u64()
                .or_else(|| u["completion_tokens"].as_u64()),
            cache_read_tokens: read,
            cache_write_tokens: write,
            latency_ms,
        };
        add(&mut self.input_tokens, item.input_tokens);
        add(&mut self.output_tokens, item.output_tokens);
        add(&mut self.cache_read_tokens, item.cache_read_tokens);
        add(&mut self.cache_write_tokens, item.cache_write_tokens);
        add(&mut self.provider_latency_ms, Some(latency_ms));
        self.round_usage.push(item);
        self.rounds = self.round_usage.len() as u64;
    }

    /// Merge normalized observed rounds once, keeping accumulated totals across recovery.
    /// Gộp round quan sát đã chuẩn hóa đúng một lần, giữ tổng khi recovery.
    pub(crate) fn absorb(&mut self, observed: Self) {
        for item in observed.round_usage {
            if self.round_usage.iter().any(|r| r.round == item.round) {
                continue;
            }
            add(&mut self.input_tokens, item.input_tokens);
            add(&mut self.output_tokens, item.output_tokens);
            add(&mut self.cache_read_tokens, item.cache_read_tokens);
            add(&mut self.cache_write_tokens, item.cache_write_tokens);
            add(&mut self.provider_latency_ms, Some(item.latency_ms));
            self.round_usage.push(item);
        }
        self.rounds = self.round_usage.len() as u64;
    }

    /// Display saved usage without turning unsupported cache counters into zeroes.
    /// Hiển thị usage đã lưu, không biến cache không hỗ trợ thành số không.
    pub fn footer(&self) -> String {
        let token = |v: Option<u64>| {
            v.map(|n| n.to_string())
                .unwrap_or_else(|| "unavailable".into())
        };
        let time = self
            .turn_elapsed_ms
            .map(|ms| format!("{:.1}s", ms as f64 / 1000.0))
            .unwrap_or_else(|| "unavailable".into());
        let partial = self.incomplete
            || self
                .round_usage
                .iter()
                .any(|r| r.input_tokens.is_none() || r.output_tokens.is_none());
        format!(
            "[time: {time} | input: {} | output: {} | cache read: {} | cache write: {} | rounds: {}{}]",
            token(self.input_tokens),
            token(self.output_tokens),
            token(self.cache_read_tokens),
            token(self.cache_write_tokens),
            self.rounds,
            if partial { " | partial" } else { "" }
        )
    }
}

/// Saturating addition of observed values only; absent counters remain absent.
/// Cộng bão hòa chỉ giá trị quan sát được; bộ đếm thiếu vẫn thiếu.
fn add(total: &mut Option<u64>, value: Option<u64>) {
    if let Some(v) = value {
        *total = Some(total.unwrap_or(0).saturating_add(v));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    /// Old messages without metrics deserialize and retain their canonical text unchanged.
    /// Message cũ thiếu metrics vẫn deserialize và giữ nguyên text canonical.
    #[test]
    fn usage_legacy_jsonl() {
        let raw = json!({"schema_version":1,"sequence":1,"request_id":"abcdefabcdef","owner":{"content":"hello","created_at":"now"},"agent":{"content":"reply","profile_id":1,"provider":"openai","model":"fixture","created_at":"now"},"status":"completed"});
        let turn: crate::modules::chat_sessions::model::ChatTurn =
            serde_json::from_value(raw).unwrap();
        assert!(turn.usage.is_none());
        assert!(turn.agent.unwrap().usage.is_none());
    }

    /// Normalize provider cache semantics, deduplicate replay and preserve unavailable fields.
    /// Chuẩn hóa semantics cache, chống cộng replay và giữ trường unavailable.
    #[test]
    fn usage_round_accounting() {
        let mut a = ChatUsage::default();
        let raw = json!({"usage":{"input_tokens":10,"output_tokens":3,"cache_read_input_tokens":20,"cache_creation_input_tokens":5}});
        a.record(1, &raw, true, 100);
        a.record(1, &raw, true, 100);
        assert_eq!(a.input_tokens, Some(35));
        assert_eq!(a.rounds, 1);
        let mut restored: ChatUsage =
            serde_json::from_value(serde_json::to_value(a).unwrap()).unwrap();
        restored.record(2,&json!({"usage":{"input_tokens":40,"output_tokens":4,"input_tokens_details":{"cached_tokens":30}}}),false,200);
        assert_eq!(restored.input_tokens, Some(75));
        assert_eq!(restored.output_tokens, Some(7));
        assert_eq!(restored.cache_read_tokens, Some(50));
        assert_eq!(restored.provider_latency_ms, Some(300));
        restored.record(3, &json!({}), false, 50);
        assert!(restored.footer().contains("partial"));
        let mut missing = ChatUsage::default();
        missing.record(
            1,
            &json!({"usage":{"input_tokens":2,"output_tokens":0}}),
            false,
            1,
        );
        assert_eq!(missing.cache_write_tokens, None);
        assert_eq!(missing.output_tokens, Some(0));
        assert!(missing.footer().contains("cache write: unavailable"));
    }
}
