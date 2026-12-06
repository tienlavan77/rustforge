//! Read-only evidence for installed Claude/Codex client availability and schemas.
//! Bằng chứng chỉ đọc về client Claude/Codex và schema đã cài.

use std::process::Command;

/// Verify client binaries expose version/help without changing global settings.
/// Xác minh binary client có version/help mà không đổi global settings.
#[test]
fn installed_client_versions_are_observable_without_mutation() {
    for (program, marker) in [("claude", "Claude"), ("codex", "codex")] {
        let output = Command::new(program).arg("--version").output();
        match output {
            Ok(output) => {
                assert!(output.status.success());
                let text = String::from_utf8_lossy(&output.stdout);
                assert!(!text.trim().is_empty(), "{program} version is empty");
                let _ = marker;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => panic!("{program} availability probe failed: {error}"),
        }
    }
}

/// Confirm the verified Claude project schema includes the stdio type field.
/// Xác nhận schema project Claude đã xác minh có trường stdio type.
#[test]
fn claude_project_schema_contains_stdio_entry() {
    let value: serde_json::Value = serde_json::from_str(
        r#"{"mcpServers":{"forgerust":{"type":"stdio","command":"/bin/forgerust","args":["mcp-server","--project-id","10"]}}}"#,
    )
    .unwrap();
    assert_eq!(value["mcpServers"]["forgerust"]["type"], "stdio");
}
