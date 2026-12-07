//! Dynamic registry safety and catalog contract tests.
//! Kiểm thử an toàn registry động và contract catalog.

use forgerust::modules::mcp::registry::{ToolHandler, handler_from_key, handler_key};

/// Keep built-in handler resolution allowlisted and reversible.
/// Giữ việc phân giải handler built-in trong allowlist và hai chiều.
#[test]
fn builtin_handler_catalog_is_reversible() {
    for handler in [
        ToolHandler::SkillsDiscover,
        ToolHandler::SkillsLoad,
        ToolHandler::SkillsDiscoverAndLoad,
        ToolHandler::CodeSearch,
    ] {
        assert_eq!(handler_from_key(handler_key(handler)), Some(handler));
    }
    assert!(handler_from_key("sh").is_none());
    assert!(handler_from_key("/bin/sh").is_none());
}
