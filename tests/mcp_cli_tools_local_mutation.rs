//! Local MCP registry mutation boundary tests.
//! Kiểm thử ranh giới mutation registry MCP local.

/// Ensure local tool commands are routed without the HTTP admin executor.
/// Đảm bảo lệnh tool local không đi qua HTTP admin executor.
#[test]
fn local_tools_are_not_routed_to_admin_executor() {
    let source = std::fs::read_to_string("src/cli/commands/mcp.rs").unwrap();
    let start = source.find("McpCommand::Tools { command }").unwrap();
    let end = source[start..].find("McpCommand::Project").unwrap() + start;
    let local = &source[start..end];
    assert!(local.contains("local_tools_execute(command).await"));
    assert!(!local.contains("admin_execute(McpCommand::Admin"));
}

/// Keep the remote admin executor token check intact.
/// Giữ nguyên kiểm tra token của executor admin từ xa.
#[test]
fn admin_boundary_still_requires_token() {
    let source = std::fs::read_to_string("src/cli/commands/mcp.rs").unwrap();
    assert!(source.contains("MCP admin token is required"));
}
