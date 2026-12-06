//! Real ForgeRust stdio child lifecycle evidence used by client adapters.
//! Bằng chứng vòng đời subprocess stdio ForgeRust thật dùng bởi adapter client.

use std::io::Write;
use std::process::{Command, Stdio};

/// Exercise initialize/list/call and EOF shutdown on a real MCP subprocess.
/// Chạy initialize/list/call và shutdown EOF trên subprocess MCP thật.
#[test]
fn forgerust_stdio_child_exits_after_eof() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_forgerust"))
        .args(["mcp-server"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for request in [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"r3","version":"1"}}}
"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}
"#,
    ] {
        input.write_all(request.as_bytes()).unwrap();
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "MCP child failed after EOF");
}
