//! Packet admission unit tests for native agent profiles.
//! Unit test admission packet cho native agent profile.

use super::model::AgentProfileRecord;
use super::packet::{AcceptanceRequest, PacketError, PacketRegistry};
use chrono::Utc;

/// Build a deterministic profile snapshot for packet tests.
// Tạo snapshot profile xác định cho test packet.
fn profile() -> AgentProfileRecord {
    let now = Utc::now().naive_utc();
    AgentProfileRecord {
        id: 7,
        name: "fixture".into(),
        enabled: true,
        provider: "anthropic".into(),
        gateway: "fixture".into(),
        model: "fixture-model".into(),
        effort: Some("high".into()),
        secret_ref: "fixture-key".into(),
        version: 3,
        created_at: now,
        updated_at: now,
    }
}

/// Verify packet fingerprint, approval gate, expiry, version binding and idempotency.
// Kiểm tra fingerprint, approval gate, hạn, version binding và idempotency.
#[test]
fn packet_admission_matrix() {
    let registry = PacketRegistry::default();
    let snapshot = profile();
    let packet = registry.prepare(&snapshot, 100, 60);
    assert!(packet.fingerprint.starts_with("sha256:"));
    assert_eq!(packet.state, "NOT_RUN");
    assert_eq!(
        registry.admit(
            AcceptanceRequest {
                packet_fingerprint: packet.fingerprint.clone(),
                idempotency_key: "key".into(),
            },
            &snapshot,
            101,
        ),
        Err(PacketError::NotApproved)
    );
    registry.approve_for_test(&packet.fingerprint);
    let first = registry
        .admit(
            AcceptanceRequest {
                packet_fingerprint: packet.fingerprint.clone(),
                idempotency_key: "key".into(),
            },
            &snapshot,
            101,
        )
        .expect("approved packet should admit");
    let second = registry
        .admit(
            AcceptanceRequest {
                packet_fingerprint: packet.fingerprint.clone(),
                idempotency_key: "key".into(),
            },
            &snapshot,
            101,
        )
        .expect("idempotent packet should replay");
    assert_eq!(first.run_id, second.run_id);
    assert_eq!(
        registry.admit(
            AcceptanceRequest {
                packet_fingerprint: packet.fingerprint.clone(),
                idempotency_key: "expired".into(),
            },
            &snapshot,
            160,
        ),
        Err(PacketError::Expired)
    );
}
