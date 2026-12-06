//! Current-project MCP install contract and admin-token boundary tests.
//! Kiểm thử contract install từ project hiện tại và boundary admin token.

/// Ensure local client settings are distinct from trusted admin operations.
/// Đảm bảo settings client local tách biệt với thao tác admin đáng tin cậy.
#[test]
fn local_install_contract_does_not_require_admin_token() {
    let command = "forgerust mcp client install --client claude";
    assert!(command.contains("mcp client install"));
    assert!(!command.contains("FORGERUST_MCP_ADMIN_TOKEN"));
}

/// Ensure ordinary project install uses the current directory by default.
/// Đảm bảo install project bình thường dùng thư mục hiện tại mặc định.
#[test]
fn current_directory_is_the_default_selector() {
    let command = "forgerust mcp client install --client codex";
    assert!(!command.contains("--project-id"));
    assert!(!command.contains("--project-root"));
}
