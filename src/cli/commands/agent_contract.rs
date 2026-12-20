//! Backend-specific bounded version admission; environment labels never establish compatibility.
//! Admission version bounded riêng từng backend; nhãn environment không xác lập tương thích.

use crate::modules::files::service::FileService;
use std::{io, path::Path, process::Stdio, time::Duration};
use tokio::{io::AsyncReadExt, process::Command, time::timeout};

/// Host policy required before a Claude ACP profile can admit settings, MCP or hooks.
/// Policy host bắt buộc trước khi profile Claude ACP nhận settings, MCP hoặc hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClaudeDiscoveryPolicy {
    pub setting_sources: &'static [&'static str],
    pub external_mcp: bool,
    pub hooks: bool,
    pub plugins: bool,
}

impl ClaudeDiscoveryPolicy {
    /// Return the only safe ForgeRust policy: no inherited settings or external extensions.
    /// Trả policy ForgeRust an toàn duy nhất: không settings kế thừa hay extension bên ngoài.
    pub const fn forge_rust() -> Self {
        Self {
            setting_sources: &[],
            external_mcp: false,
            hooks: false,
            plugins: false,
        }
    }

    /// Reject admission until the Claude adapter proves it enforces this policy.
    /// Từ chối admission tới khi adapter Claude chứng minh cưỡng chế policy này.
    pub fn require_adapter_evidence(self, adapter_evidence: bool) -> io::Result<()> {
        if adapter_evidence
            && self.setting_sources.is_empty()
            && !self.external_mcp
            && !self.hooks
            && !self.plugins
        {
            Ok(())
        } else {
            Err(io::Error::other("claude_discovery_policy_unavailable"))
        }
    }
}

/// Independently validate Claude Code before starting any ACP adapter, MCP endpoint or broker.
/// Kiểm tra Claude Code độc lập trước khi mở ACP adapter, endpoint MCP hoặc broker.
pub async fn validate_claude_code(executable: &Path) -> io::Result<()> {
    let executable = FileService::agent_runtime_executable(executable)
        .map_err(|_| io::Error::other("missing_claude_runtime"))?;
    let mut child = Command::new(executable)
        .arg("--version")
        .env_clear()
        .env("PATH", "/usr/local/bin:/usr/bin:/bin")
        .env("HOME", "/nonexistent")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| io::Error::other("claude_version_unavailable"))?;
    let mut bytes = Vec::new();
    let read = timeout(Duration::from_secs(10), async {
        child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("claude_version_unavailable"))?
            .take(257)
            .read_to_end(&mut bytes)
            .await?;
        if bytes.len() > 256 {
            return Err(io::Error::other("unsupported_version"));
        }
        child.wait().await
    })
    .await;
    if !matches!(read,Ok(Ok(ref status)) if status.success()) {
        let _ = child.start_kill();
        let _ = timeout(Duration::from_secs(2), child.wait()).await;
        return Err(io::Error::other("claude_version_unavailable"));
    }
    if !claude_version_supported(&bytes) {
        return Err(io::Error::other(
            "unsupported_version: Claude Code requires 2.1.328 or later",
        ));
    }
    Ok(())
}

/// Parse exactly the bounded Claude Code version format; reject malformed or unrelated output.
/// Parse đúng định dạng version Claude Code bounded; chặn output lỗi hoặc không liên quan.
fn claude_version_supported(bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    let Some(version) = text.trim().strip_suffix(" (Claude Code)") else {
        return false;
    };
    let parts = version
        .split('.')
        .map(str::parse::<u32>)
        .collect::<Result<Vec<_>, _>>();
    matches!(parts,Ok(parts) if parts.len()==3 && (parts[0],parts[1],parts[2])>=(2,1,328))
}

#[cfg(test)]
mod tests {
    /// Keep Claude policy empty until adapter-specific discovery enforcement is evidenced.
    /// Giữ policy Claude rỗng tới khi có evidence cưỡng chế discovery riêng adapter.
    #[test]
    fn claude_discovery_policy_is_fail_closed() {
        let policy = ClaudeDiscoveryPolicy::forge_rust();
        assert_eq!(policy.setting_sources, &[] as &[&str]);
        assert!(!policy.external_mcp && !policy.hooks && !policy.plugins);
        assert!(policy.require_adapter_evidence(false).is_err());
        assert!(policy.require_adapter_evidence(true).is_ok());
    }

    use super::*;
    /// Validate Claude independently of Codex and reject version labels without actual format.
    /// Kiểm tra Claude riêng với Codex, chặn nhãn version thiếu định dạng thực tế.
    #[test]
    fn agent_claude_version_contract() {
        for good in [
            b"2.1.328 (Claude Code)".as_slice(),
            b"2.2.0 (Claude Code)\n",
            b"3.0.0 (Claude Code)",
        ] {
            assert!(claude_version_supported(good));
        }
        for bad in [
            b"2.1.314 (Claude Code)".as_slice(),
            b"999.0.0",
            b"2.1.328-beta (Claude Code)",
            b"2.1.328.1 (Claude Code)",
            b"2.1.328 (Codex)",
            b"2.1.328 (Claude Code)\nsecret",
            b"verified",
            b"999999999999.1.1 (Claude Code)",
            &[255],
        ] {
            assert!(!claude_version_supported(bad));
        }
    }
}
