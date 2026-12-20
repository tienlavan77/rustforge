//! Server-owned project binding contract for native agent admission.
//! Hợp đồng binding project thuộc server cho admission native agent.

use sha2::{Digest, Sha256};

/// Immutable project binding supplied by a trusted server resolver.
/// Binding project bất biến do resolver server tin cậy cung cấp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProjectBinding {
    pub profile_id: u64,
    pub profile_version: u64,
    pub actor_id: u64,
    pub project_id: u64,
    pub binding_version: u64,
    pub binding_checksum: String,
    pub enabled: bool,
}

/// Immutable invocation snapshot; it contains references and identities, never secrets or prompts.
/// Snapshot invocation bất biến; chỉ chứa reference và identity, không chứa secret hoặc prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BindingSnapshot {
    pub profile_id: u64,
    pub profile_version: u64,
    pub actor_id: u64,
    pub project_id: u64,
    pub binding_version: u64,
    pub binding_checksum: String,
    pub protocol: &'static str,
}

/// Fail-closed reasons for missing or stale server-owned project binding.
/// Lý do fail-closed khi binding server thiếu hoặc stale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BindingError {
    Missing,
    Disabled,
    Invalid,
    ActorMismatch,
    ProjectMismatch,
    ProfileMismatch,
    VersionMismatch,
    ChecksumMismatch,
}

/// Resolve an immutable binding snapshot without accepting project identity from the client.
/// Resolve snapshot binding bất biến, không nhận project identity tùy ý từ client.
pub(crate) fn resolve(
    binding: Option<&ProjectBinding>,
    actor_id: u64,
    profile_id: u64,
    profile_version: u64,
    expected_project_id: Option<u64>,
) -> Result<BindingSnapshot, BindingError> {
    let binding = binding.ok_or(BindingError::Missing)?;
    if !binding.enabled {
        return Err(BindingError::Disabled);
    }
    if binding.actor_id == 0 || binding.project_id == 0 || binding.binding_version == 0 {
        return Err(BindingError::Invalid);
    }
    if binding.actor_id != actor_id {
        return Err(BindingError::ActorMismatch);
    }
    if binding.profile_id != profile_id {
        return Err(BindingError::ProfileMismatch);
    }
    if binding.profile_version != profile_version {
        return Err(BindingError::VersionMismatch);
    }
    if expected_project_id.is_some_and(|project_id| project_id != binding.project_id) {
        return Err(BindingError::ProjectMismatch);
    }
    let expected_checksum = checksum(binding);
    if binding.binding_checksum != expected_checksum {
        return Err(BindingError::ChecksumMismatch);
    }
    Ok(BindingSnapshot {
        profile_id,
        profile_version,
        actor_id,
        project_id: binding.project_id,
        binding_version: binding.binding_version,
        binding_checksum: binding.binding_checksum.clone(),
        protocol: "anthropic-messages",
    })
}

/// Compute the canonical checksum for a server-owned binding.
/// Tính checksum canonical cho binding thuộc server.
pub(crate) fn checksum(binding: &ProjectBinding) -> String {
    let canonical = format!(
        "{}:{}:{}:{}:{}",
        binding.profile_id,
        binding.profile_version,
        binding.actor_id,
        binding.project_id,
        binding.binding_version
    );
    let mut digest = Sha256::new();
    digest.update(canonical.as_bytes());
    format!("sha256:{:x}", digest.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a valid deterministic binding fixture for fail-closed tests.
    /// Tạo fixture binding xác định cho các test fail-closed.
    fn binding() -> ProjectBinding {
        let mut value = ProjectBinding {
            profile_id: 7,
            profile_version: 3,
            actor_id: 11,
            project_id: 42,
            binding_version: 2,
            binding_checksum: String::new(),
            enabled: true,
        };
        value.binding_checksum = checksum(&value);
        value
    }

    /// Verify valid binding resolution produces an immutable Anthropic snapshot.
    /// Kiểm tra binding hợp lệ tạo snapshot Anthropic bất biến.
    #[test]
    fn valid_binding_snapshot() {
        let snapshot = resolve(Some(&binding()), 11, 7, 3, Some(42)).expect("binding");
        assert_eq!(snapshot.project_id, 42);
        assert_eq!(snapshot.protocol, "anthropic-messages");
    }

    /// Verify missing, disabled, actor, project, version and checksum failures reject admission.
    /// Kiểm tra thiếu, disabled, actor, project, version và checksum đều bị từ chối.
    #[test]
    fn binding_rejection_matrix() {
        let valid = binding();
        assert_eq!(resolve(None, 11, 7, 3, None), Err(BindingError::Missing));
        let mut disabled = valid.clone();
        disabled.enabled = false;
        assert_eq!(
            resolve(Some(&disabled), 11, 7, 3, None),
            Err(BindingError::Disabled)
        );
        assert_eq!(
            resolve(Some(&valid), 12, 7, 3, None),
            Err(BindingError::ActorMismatch)
        );
        assert_eq!(
            resolve(Some(&valid), 11, 7, 3, Some(99)),
            Err(BindingError::ProjectMismatch)
        );
        assert_eq!(
            resolve(Some(&valid), 11, 7, 4, None),
            Err(BindingError::VersionMismatch)
        );
        let mut tampered = valid;
        tampered.binding_checksum = "sha256:tampered".into();
        assert_eq!(
            resolve(Some(&tampered), 11, 7, 3, None),
            Err(BindingError::ChecksumMismatch)
        );
    }
}
