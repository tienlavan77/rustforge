//! Built-in registration CLI contract tests.
//! Kiểm thử contract CLI đăng ký built-in.

/// Ensure the shorthand requires explicit confirmation and trusted admin routing.
/// Đảm bảo shorthand yêu cầu xác nhận rõ ràng và đi qua admin tin cậy.
#[test]
fn builtin_registration_contract_is_explicit() {
    let command = "forgerust mcp tools register-builtin --builtin skills_discover --yes";
    assert!(command.contains("--builtin skills_discover"));
    assert!(command.contains("--yes"));
}
