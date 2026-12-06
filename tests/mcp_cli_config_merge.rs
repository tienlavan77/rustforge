//! MCP client configuration schema and safe-merge evidence.
//! Bằng chứng schema và merge an toàn cấu hình MCP client.

#[test]
/// Parse the two project-local schemas used by the adapters.
/// Parse hai schema project-local mà adapter sử dụng.
fn project_local_schemas_parse() {
    let claude: serde_json::Value = serde_json::from_str(r#"{"mcpServers":{"forgerust":{"type":"stdio","command":"/bin/forgerust","args":["mcp-server","--project-id","10"]}}}"#).unwrap();
    assert_eq!(claude["mcpServers"]["forgerust"]["args"][2], "10");
    let codex: toml::Value = toml::from_str("[mcp_servers.forgerust]\ncommand='/bin/forgerust'\nargs=['mcp-server','--project-id','10']\n").unwrap();
    assert_eq!(
        codex["mcp_servers"]["forgerust"]["args"][2].as_str(),
        Some("10")
    );
}
