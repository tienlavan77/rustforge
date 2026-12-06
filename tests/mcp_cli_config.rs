//! Project-local MCP settings merge and policy boundary tests.
//! Kiểm thử merge settings MCP project-local và boundary policy.

#[test]
/// Ensure the CLI contract exposes project-local lifecycle and tool commands.
/// Đảm bảo contract CLI có lifecycle project-local và lệnh policy tool.
fn client_commands_are_documented_by_cli() {
    use clap::CommandFactory;
    let command = forgerust::cli::command::Cli::command();
    let mcp = command.find_subcommand("mcp").unwrap();
    let client = mcp.find_subcommand("client").unwrap();
    assert!(client.find_subcommand("install").is_some());
    assert!(client.find_subcommand("tools").is_some());
}
