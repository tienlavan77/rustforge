//! Stdio dynamic projection contract tests.
//! Kiểm thử contract projection động của stdio.

/// Ensure runtime source is the persistent projection path.
/// Đảm bảo runtime dùng đường projection persistent.
#[test]
fn stdio_runtime_loads_projection() {
    let source = std::fs::read_to_string("src/modules/mcp/server.rs").unwrap();
    assert!(
        source.contains("persistence::initialize") || source.contains("persistence::projection")
    );
    assert!(source.contains("ToolRegistry::new()"));
}
