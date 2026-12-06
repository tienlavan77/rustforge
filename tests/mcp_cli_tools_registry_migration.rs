//! Registry migration contract tests.
//! Kiểm thử contract migration registry.

/// Keep the handler key migration explicit and reversible.
/// Giữ migration handler key rõ ràng và có thể rollback.
#[test]
fn handler_key_migration_files_exist() {
    assert!(
        std::path::Path::new("migrations/20261206000100_mcp_builtin_handler_keys.up.sql").exists()
    );
    assert!(
        std::path::Path::new("migrations/20261206000100_mcp_builtin_handler_keys.down.sql")
            .exists()
    );
}
