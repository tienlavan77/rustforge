//! MCP CLI authorization boundary tests.
//! Kiểm thử ranh giới authorization của MCP CLI.

/// Keep client installation independent from the admin token boundary.
/// Giữ cài đặt client độc lập với ranh giới admin token.
#[test]
fn client_install_is_not_admin_route() {
    let source = std::fs::read_to_string("src/cli/commands/mcp.rs").unwrap();
    let client = source.find("McpCommand::Client").unwrap();
    let admin = source.find("admin_execute").unwrap();
    assert!(client < admin);
    assert!(source.contains("MCP admin token is required"));
}
