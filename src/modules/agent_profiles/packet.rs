//! Redacted immutable acceptance packets and idempotent admission guards.
//! Packet nghiệm thu bất biến đã lọc và guard admission chống trùng.

use crate::modules::agent_profiles::model::AgentProfileRecord;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};
use uuid::Uuid;

/// Client body for acceptance submission; it cannot select a provider or prompt.
/// Body submit acceptance; không thể chọn provider hoặc prompt.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcceptanceRequest {
    pub packet_fingerprint: String,
    pub idempotency_key: String,
}

/// Redacted packet metadata bound to one immutable profile snapshot.
/// Metadata packet đã lọc, gắn với một snapshot profile bất biến.
#[derive(Debug, Clone, serde::Serialize)]
pub struct AcceptancePacket {
    pub packet_id: Uuid,
    pub fingerprint: String,
    pub profile_id: u64,
    pub profile_version: u64,
    pub gateway: String,
    pub protocol: String,
    pub model: String,
    pub effort: Option<String>,
    pub state: &'static str,
    pub request_count: u32,
    pub expires_at: u64,
    pub owner_approved: bool,
}

/// Admission result that never contains provider payload or credentials.
/// Kết quả admission không chứa payload provider hoặc credential.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct AcceptanceAdmission {
    pub run_id: Uuid,
    pub packet_fingerprint: String,
    pub idempotency_key: String,
    pub status: &'static str,
}

/// In-memory packet owner; runtime history is never persisted in MariaDB.
/// Owner packet trong memory; lịch sử runtime không lưu vào MariaDB.
#[derive(Clone, Default)]
pub struct PacketRegistry {
    packets: Arc<Mutex<BTreeMap<String, AcceptancePacket>>>,
    idempotency: Arc<Mutex<BTreeMap<(String, String), AcceptanceAdmission>>>,
}

impl PacketRegistry {
    /// Create a packet from the exact profile snapshot and fixed Claude protocol.
    /// Tạo packet từ snapshot profile chính xác và protocol Claude cố định.
    pub fn prepare(
        &self,
        profile: &AgentProfileRecord,
        now: u64,
        ttl_secs: u64,
    ) -> AcceptancePacket {
        let packet_id = Uuid::new_v4();
        let canonical = format!(
            "{}:{}:{}:{}:{:?}:anthropic_messages:/v1/messages",
            profile.id, profile.version, profile.gateway, profile.model, profile.effort
        );
        let mut digest = Sha256::new();
        digest.update(canonical.as_bytes());
        let fingerprint = format!("sha256:{:x}", digest.finalize());
        let packet = AcceptancePacket {
            packet_id,
            fingerprint: fingerprint.clone(),
            profile_id: profile.id,
            profile_version: profile.version,
            gateway: profile.gateway.clone(),
            protocol: "anthropic_messages:/v1/messages".to_string(),
            model: profile.model.clone(),
            effort: profile.effort.clone(),
            state: "NOT_RUN",
            request_count: 0,
            expires_at: now.saturating_add(ttl_secs),
            owner_approved: false,
        };
        self.packets
            .lock()
            .expect("packet registry poisoned")
            .insert(fingerprint, packet.clone());
        packet
    }

    /// Submit one packet exactly once; require owner approval and current profile version.
    /// Submit packet đúng một lần; yêu cầu owner approval và version profile hiện hành.
    pub fn admit(
        &self,
        request: AcceptanceRequest,
        profile: &AgentProfileRecord,
        now: u64,
    ) -> Result<AcceptanceAdmission, PacketError> {
        if request.packet_fingerprint.is_empty() || request.idempotency_key.is_empty() {
            return Err(PacketError::Invalid);
        }
        if let Some(existing) = self
            .idempotency
            .lock()
            .expect("packet registry poisoned")
            .get(&(
                request.packet_fingerprint.clone(),
                request.idempotency_key.clone(),
            ))
            .cloned()
        {
            return Ok(existing);
        }
        let packet = self
            .packets
            .lock()
            .expect("packet registry poisoned")
            .get(&request.packet_fingerprint)
            .cloned()
            .ok_or(PacketError::NotFound)?;
        if packet.expires_at <= now {
            return Err(PacketError::Expired);
        }
        if packet.profile_id != profile.id || packet.profile_version != profile.version {
            return Err(PacketError::Mismatch);
        }
        if !packet.owner_approved {
            return Err(PacketError::NotApproved);
        }
        let admission = AcceptanceAdmission {
            run_id: Uuid::new_v4(),
            packet_fingerprint: packet.fingerprint,
            idempotency_key: request.idempotency_key.clone(),
            status: "ADMITTED",
        };
        self.idempotency
            .lock()
            .expect("packet registry poisoned")
            .insert(
                (request.packet_fingerprint, request.idempotency_key),
                admission.clone(),
            );
        Ok(admission)
    }

    /// Approve a packet only through an explicit owner-side method; HTTP submit cannot self-approve.
    /// Chỉ approve qua method owner tường minh; HTTP submit không tự approve.
    #[cfg(test)]
    pub fn approve_for_test(&self, fingerprint: &str) {
        if let Some(packet) = self
            .packets
            .lock()
            .expect("packet registry poisoned")
            .get_mut(fingerprint)
        {
            packet.owner_approved = true;
        }
    }
}

/// Fail-closed packet admission reasons mapped by the service boundary.
/// Lý do admission packet fail-closed được map tại service boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketError {
    Invalid,
    NotFound,
    Expired,
    Mismatch,
    NotApproved,
}
