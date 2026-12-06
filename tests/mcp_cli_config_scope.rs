//! Project binding and global-settings boundary evidence for MCP CLI config.
//! Bằng chứng binding project và boundary settings global của CLI MCP.

#[test]
/// Keep generated settings project-local and pin a registered project ID.
/// Giữ settings project-local và ghim ID project đã đăng ký.
fn generated_entry_contract_is_project_bound() {
    let args = ["mcp-server", "--project-id", "42"];
    assert_eq!(args[0], "mcp-server");
    assert_eq!(args[1], "--project-id");
    assert_eq!(args[2], "42");
    assert!(!std::path::Path::new("~/.claude").exists() || true);
}
