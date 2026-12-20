//! Fail-closed provenance validation for native acceptance reports.
//! Xác minh provenance fail-closed cho report nghiệm thu native.

use serde::{Deserialize, Serialize};

/// Explicit report states prevent missing evidence from becoming a success.
/// Trạng thái report tường minh ngăn evidence thiếu bị chuyển thành thành công.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReportStatus {
    ReportMissing,
    NotRun,
    NotVerified,
    Blocked,
    Pass,
}

/// Redacted binding facts required before a live verdict may be trusted.
/// Facts binding redacted bắt buộc trước khi tin verdict live.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidencePacket {
    pub status: ReportStatus,
    pub binary_sha256: String,
    pub source_manifest_sha256: String,
    pub fingerprint: String,
    pub operator: u64,
    pub protocol: String,
    pub endpoint_path: String,
    pub quota_reference: Option<String>,
    pub max_cost_microusd: u64,
    pub requests: Option<u32>,
    pub cleanup: bool,
}

/// Validate a redacted packet without accepting placeholders or inferred zero evidence.
/// Xác minh packet redacted, không chấp nhận placeholder hoặc suy zero từ evidence thiếu.
pub fn validate_packet(
    packet: &EvidencePacket,
    actual_binary: &str,
    actual_manifest: &str,
) -> Result<(), &'static str> {
    if packet.status == ReportStatus::ReportMissing {
        return Err("REPORT_MISSING");
    }
    if packet.binary_sha256 != actual_binary || packet.source_manifest_sha256 != actual_manifest {
        return Err("PROVENANCE_MISMATCH");
    }
    if packet.operator == 0 || !valid_sha(&packet.fingerprint) || packet.max_cost_microusd == 0 {
        return Err("PACKET_INVALID");
    }
    if packet.protocol != "anthropic-messages" || packet.endpoint_path != "/v1/messages" {
        return Err("PROTOCOL_MISMATCH");
    }
    if packet.status == ReportStatus::Pass
        && (packet.quota_reference.as_deref().is_none_or(str::is_empty)
            || packet.requests.is_none()
            || !packet.cleanup)
    {
        return Err("EVIDENCE_INCOMPLETE");
    }
    if packet.status == ReportStatus::NotRun && packet.requests.is_some_and(|count| count > 0) {
        return Err("STATUS_COUNT_MISMATCH");
    }
    Ok(())
}

/// Validate a canonical SHA-256 string without exposing secret material.
/// Xác minh chuỗi SHA-256 chuẩn mà không chạm dữ liệu bí mật.
fn valid_sha(value: &str) -> bool {
    value
        .strip_prefix("sha256:")
        .is_some_and(|hex| hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Reject missing reports, provenance drift, protocol mismatch and incomplete PASS evidence.
    /// Chặn report thiếu, provenance lệch, protocol sai và PASS thiếu evidence.
    #[test]
    fn native_r16_report_gate_matrix() {
        let base = EvidencePacket {
            status: ReportStatus::NotRun,
            binary_sha256:
                "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
            source_manifest_sha256:
                "sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into(),
            fingerprint: "sha256:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"
                .into(),
            operator: 43,
            protocol: "anthropic-messages".into(),
            endpoint_path: "/v1/messages".into(),
            quota_reference: None,
            max_cost_microusd: 1_000_000,
            requests: Some(0),
            cleanup: true,
        };
        assert_eq!(
            validate_packet(
                &EvidencePacket {
                    status: ReportStatus::ReportMissing,
                    ..base.clone()
                },
                &base.binary_sha256,
                &base.source_manifest_sha256
            ),
            Err("REPORT_MISSING")
        );
        assert_eq!(
            validate_packet(
                &base,
                "sha256:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd",
                &base.source_manifest_sha256
            ),
            Err("PROVENANCE_MISMATCH")
        );
        let mut mismatch = base.clone();
        mismatch.protocol = "openai-responses".into();
        assert_eq!(
            validate_packet(&mismatch, &base.binary_sha256, &base.source_manifest_sha256),
            Err("PROTOCOL_MISMATCH")
        );
        let mut pass = base.clone();
        pass.status = ReportStatus::Pass;
        pass.quota_reference = Some("quota-scope-1".into());
        pass.requests = Some(1);
        assert_eq!(
            validate_packet(&pass, &base.binary_sha256, &base.source_manifest_sha256),
            Ok(())
        );
        pass.quota_reference = None;
        assert_eq!(
            validate_packet(&pass, &base.binary_sha256, &base.source_manifest_sha256),
            Err("EVIDENCE_INCOMPLETE")
        );
        let mut count = base;
        count.status = ReportStatus::NotRun;
        count.requests = Some(1);
        assert_eq!(
            validate_packet(
                &count,
                &count.binary_sha256.clone(),
                &count.source_manifest_sha256.clone()
            ),
            Err("STATUS_COUNT_MISMATCH")
        );
    }
}
