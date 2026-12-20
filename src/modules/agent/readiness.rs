//! Fail-closed live-readiness and operator-consent validation for native acceptance.
//! Xác minh readiness live và consent operator theo cơ chế fail-closed cho nghiệm thu native.

use super::provenance::{EvidencePacket, ReportStatus, validate_packet};

/// Readiness states separate retrospective correction, preflight, approval and live evidence.
/// Trạng thái tách report correction, preflight, approval và live evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Readiness {
    ReportCorrected,
    Preparing,
    ReadyForOperator,
    Approved,
    LivePass,
    Blocked,
    NotVerified,
    Unconfirmed,
}

/// Immutable operator consent facts bound to one packet and all live caps.
/// Facts consent operator bất biến gắn với một packet và toàn bộ cap live.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsentRecord {
    pub fingerprint: String,
    pub operator: u64,
    pub protocol: String,
    pub endpoint_path: String,
    pub quota_reference: String,
    pub max_cost_microusd: u64,
    pub requests: u32,
    pub max_tokens: u32,
    pub expires_at: u64,
}

/// Validate exact consent facts before provider admission; reject placeholders and partial binding.
/// Xác minh consent chính xác trước provider; chặn placeholder và binding từng phần.
pub fn validate_consent(
    consent: &ConsentRecord,
    packet: &EvidencePacket,
    expected_fingerprint: &str,
    expected_operator: u64,
    now: u64,
) -> Result<(), &'static str> {
    validate_packet(
        packet,
        &packet.binary_sha256,
        &packet.source_manifest_sha256,
    )?;
    let quota = packet.quota_reference.as_deref().unwrap_or_default();
    let quota_lower = quota.to_ascii_lowercase();
    let quota_is_placeholder = quota.is_empty()
        || ["preflight-only", "unverified", "unknown", "placeholder"]
            .iter()
            .any(|marker| quota_lower == *marker || quota_lower.contains(marker));
    if quota_is_placeholder {
        return Err("QUOTA_REFERENCE_UNVERIFIED");
    }
    if consent.fingerprint != expected_fingerprint
        || consent.operator != expected_operator
        || consent.protocol != packet.protocol
        || consent.endpoint_path != packet.endpoint_path
        || consent.quota_reference != quota
        || consent.max_cost_microusd != packet.max_cost_microusd
        || consent.requests == 0
        || consent.requests > 4
        || consent.max_tokens == 0
        || consent.max_tokens > 4096
        || consent.expires_at <= now
    {
        return Err("CONSENT_MISMATCH");
    }
    Ok(())
}

/// Reduce one event without allowing report correction or preflight to become live approval.
/// Giảm một event mà không cho report correction/preflight tự thành approval live.
pub fn reduce(current: Readiness, event: Readiness) -> Result<Readiness, &'static str> {
    use Readiness::*;
    match (current, event) {
        (ReportCorrected, Preparing) | (Preparing, ReadyForOperator) => Ok(event),
        (ReadyForOperator, Approved) => Ok(Approved),
        (Approved, LivePass) => Ok(LivePass),
        (_, Blocked) | (_, NotVerified) | (_, Unconfirmed) => Ok(event),
        (a, b) if a == b => Ok(a),
        (ReportCorrected, Approved | LivePass)
        | (Preparing, Approved | LivePass)
        | (ReadyForOperator, LivePass)
        | (LivePass, _) => Err("READINESS_TRANSITION_BLOCKED"),
        _ => Err("READINESS_TRANSITION_INVALID"),
    }
}

/// Require a packet to be provenance-valid before exposing operator readiness.
/// Yêu cầu packet hợp lệ provenance trước khi đưa ra operator readiness.
pub fn validate_ready(
    packet: &EvidencePacket,
    actual_binary: &str,
    actual_manifest: &str,
) -> Result<(), &'static str> {
    super::provenance::validate_packet(packet, actual_binary, actual_manifest)?;
    if packet.status != ReportStatus::NotRun || packet.requests != Some(0) || !packet.cleanup {
        return Err("PREFLIGHT_STATE_INVALID");
    }
    if packet.quota_reference.as_deref().is_none_or(str::is_empty) {
        return Err("QUOTA_REFERENCE_MISSING");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::agent::provenance::ReportStatus;

    /// Keep invalid promotions blocked and allow only the ordered readiness path.
    /// Chặn promotion không hợp lệ và chỉ cho phép readiness theo đúng thứ tự.
    #[test]
    fn native_r17_readiness_matrix() {
        assert_eq!(
            reduce(Readiness::ReportCorrected, Readiness::Preparing),
            Ok(Readiness::Preparing)
        );
        assert_eq!(
            reduce(Readiness::Preparing, Readiness::ReadyForOperator),
            Ok(Readiness::ReadyForOperator)
        );
        assert_eq!(
            reduce(Readiness::ReadyForOperator, Readiness::LivePass),
            Err("READINESS_TRANSITION_BLOCKED")
        );
        assert_eq!(
            reduce(Readiness::ReadyForOperator, Readiness::Blocked),
            Ok(Readiness::Blocked)
        );
    }

    /// Validate exact consent and reject fingerprint, protocol, expiry, caps and quota mismatches.
    /// Xác minh consent chính xác và chặn sai fingerprint, protocol, expiry, cap và quota.
    #[test]
    fn native_r19_consent_matrix() {
        let packet = EvidencePacket {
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
            quota_reference: Some("quota-scope-window".into()),
            max_cost_microusd: 1_000_000,
            requests: Some(0),
            cleanup: true,
        };
        let consent = ConsentRecord {
            fingerprint: packet.fingerprint.clone(),
            operator: 43,
            protocol: packet.protocol.clone(),
            endpoint_path: packet.endpoint_path.clone(),
            quota_reference: "quota-scope-window".into(),
            max_cost_microusd: 1_000_000,
            requests: 4,
            max_tokens: 4096,
            expires_at: 200,
        };
        assert_eq!(
            validate_consent(&consent, &packet, &packet.fingerprint, 43, 100),
            Ok(())
        );
        let mut bad = consent.clone();
        bad.fingerprint.push('x');
        assert_eq!(
            validate_consent(&bad, &packet, &packet.fingerprint, 43, 100),
            Err("CONSENT_MISMATCH")
        );
        let mut bad = consent.clone();
        bad.protocol = "openai-responses".into();
        assert_eq!(
            validate_consent(&bad, &packet, &packet.fingerprint, 43, 100),
            Err("CONSENT_MISMATCH")
        );
        let mut bad = consent.clone();
        bad.expires_at = 100;
        assert_eq!(
            validate_consent(&bad, &packet, &packet.fingerprint, 43, 100),
            Err("CONSENT_MISMATCH")
        );
        let mut bad = consent.clone();
        bad.requests = 5;
        assert_eq!(
            validate_consent(&bad, &packet, &packet.fingerprint, 43, 100),
            Err("CONSENT_MISMATCH")
        );
        let mut bad = consent.clone();
        bad.quota_reference = "preflight-only".into();
        let mut placeholder_packet = packet.clone();
        placeholder_packet.quota_reference = Some("preflight-only".into());
        assert_eq!(
            validate_consent(
                &bad,
                &placeholder_packet,
                &placeholder_packet.fingerprint,
                43,
                100
            ),
            Err("QUOTA_REFERENCE_UNVERIFIED")
        );
    }
}
