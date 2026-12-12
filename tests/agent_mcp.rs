//! Real bound MCP endpoints exercised by an offline ACP adapter and stdio bridge.
//! Endpoint MCP bind thật được kiểm tra qua adapter ACP offline và bridge stdio.

#[path = "support/mcp_http.rs"]
mod support;

use forgerust::modules::mcp::agent_session::BoundMcpSession;
use serde_json::{Value, json};
use std::time::Duration;
use support::{Fixture, test_tmp_root};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
    process::Command,
    time::timeout,
};

/// Persist exact host identity and sample bytes through FileService.
/// Lưu identity host chính xác và bytes mẫu qua FileService.
async fn project(f: &mut Fixture, label: &str, content: &[u8]) -> u64 {
    let root = test_tmp_root(label);
    let id = f.project(&root).await;
    f.state
        .files
        .write_file(
            id,
            ".forgerust/project.json",
            json!({"id":id,"root_path":root}).to_string().as_bytes(),
            None,
        )
        .await
        .unwrap();
    f.state
        .files
        .write_file(id, "sample.md", content, None)
        .await
        .unwrap();
    f.state
        .files
        .write_file(id, "range.md", b"first\nsecond\r\nlast", None)
        .await
        .unwrap();
    id
}

/// Extract only a loopback address for cleanup assertions, not a caller-provided endpoint.
/// Chỉ lấy địa chỉ loopback để assert cleanup, không nhận endpoint từ caller.
fn address(config: &Value) -> String {
    config["env"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "FORGERUST_ACP_MCP_ADDRESS")
        .unwrap()["value"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Run a literal fake ACP adapter that consumes the v1 declaration and launches the real MCP bridge.
/// Chạy adapter ACP giả literal nhận declaration v1 và mở bridge MCP thật.
fn fake_adapter(mode: &str) -> Command {
    let mut command = Command::new("/usr/bin/python3");
    command.args(["-u","-c",r#"
import json,sys,os,subprocess,time
mode=sys.argv[1]
staged=mode.startswith('staged-')
if staged: mode=mode[7:]
def receive(): return json.loads(sys.stdin.readline())
def emit(v): print(json.dumps(v),flush=True)
r=receive(); assert r['method']=='initialize'
emit({'jsonrpc':'2.0','id':1,'result':{'protocolVersion':1}})
r=receive(); assert r['method']=='session/new'
if mode=='skip-mcp':
    emit({'jsonrpc':'2.0','id':2,'result':{'sessionId':'offline-acp'}})
    assert sys.stdin.readline()==''
    sys.exit(0)
servers=r['params']['mcpServers']; assert len(servers)==1
server=servers[0]; assert server['name']=='forgerust' and 'type' not in server
assert server['args']==['agent-mcp-bridge']
env={'PATH':'/usr/bin:/bin',**{v['name']:v['value'] for v in server['env']}}
assert set(env)=={'PATH','FORGERUST_ACP_MCP_ADDRESS','FORGERUST_ACP_MCP_TOKEN'}
bridge=subprocess.Popen([server['command'],*server['args']],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True,env=env)
def rpc(i,m,p):
    bridge.stdin.write(json.dumps({'jsonrpc':'2.0','id':i,'method':m,'params':p})+'\n')
    bridge.stdin.flush()
    return json.loads(bridge.stdout.readline())
try:
    assert 'result' in rpc(1,'initialize',{'protocolVersion':'2025-06-18'})
    tools=rpc(2,'tools/list',{})['result']['tools']
    expected={'file_read','code_read','code_search','code_grep'}
    if staged: expected |= {'edit_begin','edit_status','edit_diff','edit_file','write_file','delete_file','apply_patch'}
    assert {v['name'] for v in tools}==expected
    if staged:
        first=rpc(6,'tools/call',{'name':'edit_begin','arguments':{}})['result']['structuredContent']
        second=rpc(7,'tools/call',{'name':'edit_begin','arguments':{}})['result']['structuredContent']
        assert first['workspace_id']==second['workspace_id']
        assert 'result' in rpc(8,'tools/call',{'name':'write_file','arguments':{'path':'sample.md','content':'staged only\n'}})
    for name in (['edit_commit','skills_discover','terminal','shell'] if staged else ['write_file','edit_commit','skills_discover','edit_begin','terminal','shell']):
        assert 'error' in rpc(3,'tools/call',{'name':name,'arguments':{}})
    for tool,args in [('file_read',{'path':'sample.md'}),('code_read',{'path':'sample.md','symbol':'x'}),('code_search',{'query':'secret_b'}),('code_grep',{'pattern':'secret_b'})]:
        for field in ['project_id','workspace_id','transaction_id','root_path','approval','endpoint']:
            assert 'error' in rpc(4,'tools/call',{'name':tool,'arguments':{**args,field:999}})
    for path in ['../sample.md','/etc/passwd','missing-private-path']:
        denied=rpc(4,'tools/call',{'name':'file_read','arguments':{'path':path}})
        assert 'error' in denied
        assert '/etc/passwd' not in json.dumps(denied) and 'missing-private-path' not in json.dumps(denied)
    assert 'error' in rpc(4,'tools/call',{'name':'file_read','arguments':{'path':'x'*34000}})
    result=rpc(5,'tools/call',{'name':'file_read','arguments':{'path':'sample.md','include_line_numbers':False}})['result']['structuredContent']
    assert result['content']==('staged only\n' if staged else 'project A\n')
    assert result['source']==('staged' if staged else 'disk')
    page=rpc(10,'tools/call',{'name':'file_read','arguments':{'path':'sample.md','start_line':1,'end_line':1,'max_bytes':4,'include_line_numbers':True}})['result']['structuredContent']
    assert page['content']==('stag' if staged else 'proj')
    assert page['bytes_returned']==4 and page['total_lines']==1
    assert page['start_line']==1 and page['end_line']==1
    assert page['next_line']==1 and page['next_byte_offset']==4 and page['truncated']
    assert page['numbered_content']==('1: stag' if staged else '1: proj')
    assert page['sha256']==result['sha256'] and page['source']==result['source']
    middle=rpc(13,'tools/call',{'name':'file_read','arguments':{'path':'range.md','start_line':2,'end_line':2,'max_bytes':32,'include_line_numbers':True}})['result']['structuredContent']
    assert middle['content']=='second\r\n' and middle['numbered_content']=='2: second\r\n'
    assert middle['start_line']==2 and middle['end_line']==2 and middle['total_lines']==3
    assert middle['next_line']==3 and middle['next_byte_offset']==14 and middle['truncated']
    assert middle['source']=='disk'
    assert 'error' in rpc(11,'tools/call',{'name':'file_read','arguments':{'path':'sample.md','start_line':2,'end_line':2}})
    assert 'error' in rpc(12,'tools/call',{'name':'file_read','arguments':{'path':'sample.md','max_bytes':65537}})
    emit({'jsonrpc':'2.0','id':2,'result':{'sessionId':'offline-acp'}})
    r=receive();assert r['method']=='session/prompt'
    emit({'jsonrpc':'2.0','method':'session/update','params':{'sessionId':'offline-acp','update':{'sessionUpdate':'agent_message_chunk','content':{'type':'text','text':'fixture verified'}}}})
    if mode=='protocol':
        print('not-json',flush=True)
        time.sleep(30)
    if mode=='mcp-eof':
        bridge.stdin.close()
        bridge.wait(timeout=5)
        time.sleep(30)
    if mode=='eof':
        os.close(1)
        time.sleep(0.1)
        sys.exit(0)
    if mode=='error':
        emit({'jsonrpc':'2.0','id':3,'error':{'code':-1,'message':'private'}})
    elif mode in ['timeout','cancel']:
        if mode=='timeout': time.sleep(30)
        r=receive();assert r['method']=='session/cancel'
        emit({'jsonrpc':'2.0','id':3,'result':{'stopReason':'cancelled'}})
    else:
        emit({'jsonrpc':'2.0','id':3,'result':{'stopReason':'end_turn'}})
finally:
    if not bridge.stdin.closed: bridge.stdin.close()
    bridge.wait(timeout=5)
"#, mode]);
    command
}

/// Prove endpoint ownership, registry admission, FileService isolation and child EOF cleanup.
/// Chứng minh ownership endpoint, admission registry, isolation FileService và cleanup EOF child.
#[tokio::test]
async fn agent_owned_mcp_bridge_and_backend_declarations() {
    let mut f = Fixture::isolated().await;
    let a = project(&mut f, "acp-mcp-a", b"project A\n").await;
    let b = project(&mut f, "acp-mcp-b", b"project B\n").await;
    let executable = std::path::Path::new(env!("CARGO_BIN_EXE_forgerust"));
    for backend in ["codex", "claude"] {
        let bound = BoundMcpSession::create(f.state.db.clone(), a, Duration::from_secs(30))
            .await
            .unwrap();
        let config = if backend == "codex" {
            bound.codex_declaration(executable)
        } else {
            bound.claude_declaration(executable)
        }
        .unwrap();
        let addr = address(&config);
        let mut output = Vec::new();
        forgerust::cli::commands::agent::supervised_bound(
            fake_adapter("ok"),
            "public fixture",
            Duration::from_secs(10),
            &mut output,
            std::future::pending(),
            bound,
            backend,
            executable,
        )
        .await
        .unwrap();
        assert_eq!(output, b"fixture verified");
        assert!(TcpStream::connect(addr).await.is_err());
    }
    for mode in [
        "eof",
        "error",
        "timeout",
        "cancel",
        "spawn-failure",
        "skip-mcp",
        "mcp-eof",
        "protocol",
    ] {
        let bound = BoundMcpSession::create(f.state.db.clone(), a, Duration::from_secs(30))
            .await
            .unwrap();
        let addr = address(&bound.codex_declaration(executable).unwrap());
        let command = if mode == "spawn-failure" {
            Command::new("/nonexistent/acp-fixture")
        } else {
            fake_adapter(mode)
        };
        let mut output = Vec::new();
        let cancel = async {
            if mode == "cancel" {
                tokio::time::sleep(Duration::from_millis(600)).await;
            } else {
                std::future::pending::<()>().await;
            }
        };
        let result = forgerust::cli::commands::agent::supervised_bound(
            command,
            "public fixture",
            Duration::from_secs(1),
            &mut output,
            cancel,
            bound,
            "codex",
            executable,
        )
        .await;
        assert!(result.is_err(), "{mode}");
        if !matches!(mode, "spawn-failure" | "skip-mcp") {
            assert_eq!(output, b"fixture verified", "{mode}");
        }
        if mode == "skip-mcp" {
            assert!(
                result
                    .as_ref()
                    .unwrap_err()
                    .to_string()
                    .contains("MCP session not verified")
            );
        }
        let message = result.as_ref().unwrap_err().to_string();
        let expected = match mode {
            "eof" => "closed before completion",
            "error" => "prompt rejected",
            "timeout" => "turn timed out",
            "cancel" => "cancelled",
            "spawn-failure" => "could not be started",
            "skip-mcp" => "MCP session not verified",
            "mcp-eof" => "mcp_unavailable",
            "protocol" => "invalid JSON",
            _ => unreachable!(),
        };
        assert!(message.contains(expected), "{mode}: {message}");
        assert!(TcpStream::connect(addr).await.is_err(), "{mode}");
    }
    // Wrong session credentials must not authenticate to a different project's endpoint.
    // Credential sai session không được xác thực endpoint project khác.
    let mut first = BoundMcpSession::create(f.state.db.clone(), a, Duration::from_secs(30))
        .await
        .unwrap();
    let mut second = BoundMcpSession::create(f.state.db.clone(), b, Duration::from_secs(30))
        .await
        .unwrap();
    let ca = first.codex_declaration(executable).unwrap();
    let cb = second.codex_declaration(executable).unwrap();
    let token = ca["env"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "FORGERUST_ACP_MCP_TOKEN")
        .unwrap()["value"]
        .as_str()
        .unwrap();
    let mut socket = TcpStream::connect(address(&cb)).await.unwrap();
    socket
        .write_all(format!("{}\n", json!({"token":token})).as_bytes())
        .await
        .unwrap();
    let mut line = String::new();
    assert_eq!(
        timeout(
            Duration::from_secs(5),
            BufReader::new(socket).read_line(&mut line)
        )
        .await
        .unwrap()
        .unwrap(),
        0
    );
    first.close().await.unwrap();
    second.close().await.unwrap();
    let mut expired = BoundMcpSession::create(f.state.db.clone(), a, Duration::from_millis(10))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(30)).await;
    assert!(expired.codex_declaration(executable).is_err());
    expired.close().await.unwrap();
    assert_eq!(
        f.state
            .files
            .read_file(a, "sample.md")
            .await
            .unwrap()
            .content,
        b"project A\n"
    );
    f.state.files.remove_project_root(a).await.unwrap();
    f.state.files.remove_project_root(b).await.unwrap();
    f.cleanup().await;
}

/// Authenticate using only the exact opaque credential issued by the fixture host.
/// Xác thực chỉ bằng credential opaque chính xác do host fixture cấp.
async fn connect_bound(config: &Value) -> BufReader<TcpStream> {
    let token = config["env"]
        .as_array()
        .unwrap()
        .iter()
        .find(|value| value["name"] == "FORGERUST_ACP_MCP_TOKEN")
        .unwrap()["value"]
        .as_str()
        .unwrap();
    let mut socket = TcpStream::connect(address(config)).await.unwrap();
    socket
        .write_all(format!("{}\n", json!({"token":token})).as_bytes())
        .await
        .unwrap();
    let mut reader = BufReader::new(socket);
    let mut line = String::new();
    timeout(Duration::from_secs(5), reader.read_line(&mut line))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&line).unwrap(),
        json!({"ready":true})
    );
    reader
}

/// Send a bounded fixture request through the production MCP admission path.
/// Gửi request fixture bounded qua admission MCP production.
async fn rpc(reader: &mut BufReader<TcpStream>, method: &str, params: Value) -> Value {
    reader
        .get_mut()
        .write_all(
            format!(
                "{}\n",
                json!({"jsonrpc":"2.0","id":1,"method":method,"params":params})
            )
            .as_bytes(),
        )
        .await
        .unwrap();
    let mut line = String::new();
    timeout(Duration::from_secs(5), reader.read_line(&mut line))
        .await
        .unwrap()
        .unwrap();
    serde_json::from_str(&line).unwrap()
}

/// Prove authentication failures, single use, explicit revocation and malformed-frame cleanup.
/// Chứng minh lỗi xác thực, dùng một lần, thu hồi và cleanup frame sai.
#[tokio::test]
async fn agent_mcp_negative_endpoint_matrix() {
    let mut f = Fixture::isolated().await;
    let id = project(&mut f, "acp-r7-negative", b"project A\n").await;
    let exe = std::path::Path::new(env!("CARGO_BIN_EXE_forgerust"));
    let mut bound = BoundMcpSession::create(f.state.db.clone(), id, Duration::from_secs(30))
        .await
        .unwrap();
    let config = bound.codex_declaration(exe).unwrap();
    bound
        .validate_declarations(std::slice::from_ref(&config), exe)
        .unwrap();
    for field in ["name", "command", "args", "env"] {
        let mut changed = config.clone();
        changed[field] = json!("external-server");
        assert!(
            bound.validate_declarations(&[changed], exe).is_err(),
            "{field}"
        );
    }
    assert!(
        bound
            .validate_declarations(&[config.clone(), config.clone()], exe)
            .is_err()
    );
    assert!(bound.validate_declarations(&[], exe).is_err());
    for bytes in [
        b"{\"token\":\"\"}\n".to_vec(),
        format!("{}\n", json!({"token":"g".repeat(64)})).into_bytes(),
    ] {
        let mut socket = TcpStream::connect(address(&config)).await.unwrap();
        socket.write_all(&bytes).await.unwrap();
        let mut line = String::new();
        assert_eq!(
            timeout(
                Duration::from_secs(5),
                BufReader::new(socket).read_line(&mut line)
            )
            .await
            .unwrap()
            .unwrap(),
            0
        );
    }
    // A silent probe times out without consuming the legitimate credential.
    // Probe im lặng timeout mà không tiêu thụ credential hợp lệ.
    let socket = TcpStream::connect(address(&config)).await.unwrap();
    let mut line = String::new();
    assert_eq!(
        timeout(
            Duration::from_secs(5),
            BufReader::new(socket).read_line(&mut line)
        )
        .await
        .unwrap()
        .unwrap(),
        0
    );
    let mut client = connect_bound(&config).await;
    rpc(&mut client, "tools/list", json!({})).await;
    assert!(
        bound.verify_ready().is_err(),
        "initialize must precede catalog"
    );
    rpc(&mut client, "initialize", json!({})).await;
    let listed = rpc(&mut client, "tools/list", json!({})).await;
    let names = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        vec!["code_grep", "code_read", "code_search", "file_read"]
    );
    bound.verify_ready().unwrap();
    // No second authenticated connection is served while the first owns the session.
    // Không phục vụ connection xác thực thứ hai khi connection đầu sở hữu session.
    let mut second = TcpStream::connect(address(&config)).await.unwrap();
    second
        .write_all(format!("{}\n", json!({"token":config["env"][1]["value"]})).as_bytes())
        .await
        .unwrap();
    let mut probe = BufReader::new(second);
    let mut line = String::new();
    assert!(
        timeout(Duration::from_millis(100), probe.read_line(&mut line))
            .await
            .is_err()
    );
    drop(client);
    timeout(Duration::from_secs(3), bound.wait_closed())
        .await
        .unwrap();
    assert!(TcpStream::connect(address(&config)).await.is_err());
    bound.close().await.unwrap();
    bound.close().await.unwrap();
    for bad in [vec![b'x'; 65537], b"not-json\n".to_vec()] {
        let mut bad_bound =
            BoundMcpSession::create(f.state.db.clone(), id, Duration::from_secs(30))
                .await
                .unwrap();
        let bad_config = bad_bound.codex_declaration(exe).unwrap();
        let mut reader = connect_bound(&bad_config).await;
        let _ = reader.get_mut().write_all(&bad).await;
        timeout(Duration::from_secs(3), bad_bound.wait_closed())
            .await
            .unwrap();
        assert!(bad_bound.verify_ready().is_err());
        assert!(bad_bound.close().await.is_err());
        bad_bound.close().await.unwrap();
        assert!(TcpStream::connect(address(&bad_config)).await.is_err());
    }
    let dropped = BoundMcpSession::create(f.state.db.clone(), id, Duration::from_secs(30))
        .await
        .unwrap();
    let config = dropped.codex_declaration(exe).unwrap();
    let _pending = TcpStream::connect(address(&config)).await.unwrap();
    drop(dropped);
    timeout(Duration::from_secs(3), async {
        while TcpStream::connect(address(&config)).await.is_ok() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    f.state.files.remove_project_root(id).await.unwrap();
    f.cleanup().await;
}

/// Index distinct A/B sources through the parser and exercise all readers over MCP.
/// Index source A/B khác nhau qua parser và chạy mọi reader qua MCP.
#[tokio::test]
async fn agent_mcp_readers_keep_project_scope() {
    use forgerust::modules::code_index::{
        file_scanner::parse_scanned_file, index_repository::replace_file,
        parser_registry::ParserRegistry, scope::CodeIndexScope,
    };
    let mut f = Fixture::isolated().await;
    let a = project(&mut f, "acp-r7-read-a", b"project A\n").await;
    let b = project(&mut f, "acp-r7-read-b", b"project B\n").await;
    for (id, source) in [
        (
            a,
            b"//! Alpha reader.\npub fn alpha_reader() {}\n".as_slice(),
        ),
        (
            b,
            b"//! Beta private.\npub fn beta_private() {}\n".as_slice(),
        ),
    ] {
        f.state
            .files
            .write_file(id, "src/lib.rs", source, None)
            .await
            .unwrap();
        let parsed = parse_scanned_file(
            &ParserRegistry::with_supported_languages(),
            "src/lib.rs",
            forgerust::modules::files::checksum::calculate(source),
            source,
        )
        .unwrap();
        replace_file(CodeIndexScope::new(id).unwrap(), &f.state.db, &parsed)
            .await
            .unwrap();
        sqlx::query(
            "UPDATE code_index_metadata SET status='ready',index_version=1 WHERE project_id=?",
        )
        .bind(id)
        .execute(&f.state.db)
        .await
        .unwrap();
    }
    let mut bound = BoundMcpSession::create(f.state.db.clone(), a, Duration::from_secs(30))
        .await
        .unwrap();
    let exe = std::path::Path::new(env!("CARGO_BIN_EXE_forgerust"));
    let config = bound.codex_declaration(exe).unwrap();
    let mut client = connect_bound(&config).await;
    rpc(&mut client, "initialize", json!({})).await;
    rpc(&mut client, "tools/list", json!({})).await;
    let found = rpc(
        &mut client,
        "tools/call",
        json!({"name":"code_search","arguments":{"query":"alpha_reader"}}),
    )
    .await;
    let result = &found["result"]["structuredContent"];
    assert_eq!(result["project_id"], a, "{found}");
    assert!(!result["results"].as_array().unwrap().is_empty(), "{found}");
    let hit = &result["results"][0];
    let read=rpc(&mut client,"tools/call",json!({"name":"code_read","arguments":{"path":hit["path"],"symbol":hit["symbol_key"],"expected_sha256":hit["sha256"]}})).await;
    assert!(
        read["result"]["structuredContent"]["content"]
            .as_str()
            .unwrap()
            .contains("alpha_reader"),
        "{read}"
    );
    let private = rpc(
        &mut client,
        "tools/call",
        json!({"name":"code_search","arguments":{"query":"beta_private"}}),
    )
    .await;
    assert!(
        private["result"]["structuredContent"]["results"]
            .as_array()
            .unwrap()
            .is_empty(),
        "{private}"
    );
    let grep=rpc(&mut client,"tools/call",json!({"name":"code_grep","arguments":{"mode":"matches","pattern":"alpha_reader","path":"src/lib.rs"}})).await;
    assert!(grep.get("result").is_some(), "{grep}");
    assert!(grep.to_string().contains("alpha_reader"), "{grep}");
    let private=rpc(&mut client,"tools/call",json!({"name":"code_grep","arguments":{"mode":"matches","pattern":"beta_private","path":"src/lib.rs"}})).await;
    assert!(
        private["result"]["structuredContent"]["matches"]
            .as_array()
            .unwrap()
            .is_empty(),
        "{private}"
    );
    for name in ["file_read", "code_read", "code_search", "code_grep"] {
        let denied = rpc(
            &mut client,
            "tools/call",
            json!({"name":name,"arguments":{"project_id":b,"path":"src/lib.rs"}}),
        )
        .await;
        assert_eq!(denied["error"]["message"], "scope_override_denied");
    }
    bound.close().await.unwrap();
    f.state.files.remove_project_root(a).await.unwrap();
    f.state.files.remove_project_root(b).await.unwrap();
    f.cleanup().await;
}

/// Stage all supported mutations, require exact host approval, and reject cross-session grants.
/// Stage mọi mutation hỗ trợ, yêu cầu approval host chính xác và chặn grant khác session.
#[tokio::test]
async fn agent_staged_edits_require_host_snapshot_approval() {
    let mut f = Fixture::isolated().await;
    let a = project(&mut f, "acp-r8-a", b"project A\n").await;
    let b = project(&mut f, "acp-r8-b", b"project B\n").await;
    f.state
        .files
        .write_file(a, "delete.md", b"remove me\n", None)
        .await
        .unwrap();
    let exe = std::path::Path::new(env!("CARGO_BIN_EXE_forgerust"));
    let (mut bound, host) =
        BoundMcpSession::create_staged(f.state.db.clone(), a, Duration::from_secs(120))
            .await
            .unwrap();
    let (mut other, other_host) =
        BoundMcpSession::create_staged(f.state.db.clone(), b, Duration::from_secs(120))
            .await
            .unwrap();
    let config = bound.codex_declaration(exe).unwrap();
    let mut client = connect_bound(&config).await;
    let mut foreign = connect_bound(&other.codex_declaration(exe).unwrap()).await;
    rpc(&mut client, "initialize", json!({})).await;
    let list = rpc(&mut client, "tools/list", json!({})).await;
    let names = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        vec![
            "apply_patch",
            "code_grep",
            "code_read",
            "code_search",
            "delete_file",
            "edit_begin",
            "edit_diff",
            "edit_file",
            "edit_status",
            "file_read",
            "write_file"
        ]
    );
    rpc(&mut foreign, "initialize", json!({})).await;
    rpc(&mut foreign, "tools/list", json!({})).await;
    let begin = rpc(
        &mut client,
        "tools/call",
        json!({"name":"edit_begin","arguments":{}}),
    )
    .await;
    let again = rpc(
        &mut client,
        "tools/call",
        json!({"name":"edit_begin","arguments":{}}),
    )
    .await;
    assert_eq!(begin["result"], again["result"]);
    for (name, args) in [
        ("write_file", json!({"path":"new.md","content":"created\n"})),
        (
            "edit_file",
            json!({"path":"sample.md","old_string":"project A","new_string":"staged A"}),
        ),
        ("delete_file", json!({"path":"delete.md"})),
        (
            "apply_patch",
            json!({"patch":"--- a/new.md\n+++ b/new.md\n@@ -1,1 +1,1 @@\n-created\n+patched\n"}),
        ),
    ] {
        let result = rpc(
            &mut client,
            "tools/call",
            json!({"name":name,"arguments":args}),
        )
        .await;
        assert!(result.get("result").is_some(), "{name}: {result}");
    }
    assert_eq!(
        f.state
            .files
            .read_file(a, "sample.md")
            .await
            .unwrap()
            .content,
        b"project A\n"
    );
    assert!(f.state.files.read_file(a, "new.md").await.is_err());
    assert_eq!(
        f.state
            .files
            .read_file(a, "delete.md")
            .await
            .unwrap()
            .content,
        b"remove me\n"
    );
    let status = rpc(
        &mut client,
        "tools/call",
        json!({"name":"edit_status","arguments":{}}),
    )
    .await;
    assert_eq!(status["result"]["structuredContent"]["modified"], 1);
    let diff = rpc(
        &mut client,
        "tools/call",
        json!({"name":"edit_diff","arguments":{}}),
    )
    .await;
    assert!(diff.to_string().contains("patched"));
    assert!(
        !rpc(
            &mut foreign,
            "tools/call",
            json!({"name":"edit_diff","arguments":{}})
        )
        .await
        .to_string()
        .contains("patched")
    );
    let overlay = rpc(
        &mut client,
        "tools/call",
        json!({"name":"file_read","arguments":{"path":"new.md","include_line_numbers":false}}),
    )
    .await;
    assert_eq!(
        overlay["result"]["structuredContent"]["content"],
        "patched\n"
    );
    for args in [
        json!({"path":"../outside","content":"x"}),
        json!({"path":"/etc/passwd","content":"x"}),
        json!({"path":".git/config","content":"x"}),
        json!({"path":"new.md","content":"x","project_id":b}),
        json!({"path":"new.md","content":"x","workspace_id":begin["result"]["structuredContent"]["workspace_id"]}),
    ] {
        assert!(
            rpc(
                &mut client,
                "tools/call",
                json!({"name":"write_file","arguments":args})
            )
            .await
            .get("error")
            .is_some()
        );
    }
    let denied = rpc(
        &mut client,
        "tools/call",
        json!({"name":"edit_commit","arguments":{}}),
    )
    .await;
    assert_eq!(denied["error"]["message"], "capability_denied");
    assert!(
        rpc(
            &mut client,
            "tools/call",
            json!({"name":"edit_commit","arguments":{"approval":true}})
        )
        .await
        .get("error")
        .is_some()
    );
    let wrong = host
        .approve(host.review().await.unwrap(), Duration::from_secs(10))
        .await
        .unwrap();
    assert!(other_host.commit(wrong).await.is_err());
    let stale_review = host.review().await.unwrap();
    rpc(
        &mut client,
        "tools/call",
        json!({"name":"write_file","arguments":{"path":"new.md","content":"new generation\n"}}),
    )
    .await;
    assert!(
        host.approve(stale_review, Duration::from_secs(10))
            .await
            .is_err()
    );
    let stale = host
        .approve(host.review().await.unwrap(), Duration::from_secs(10))
        .await
        .unwrap();
    rpc(&mut client,"tools/call",json!({"name":"write_file","arguments":{"path":"new.md","content":"approved generation\n"}})).await;
    assert!(host.commit(stale).await.is_err());
    let expired = host
        .approve(host.review().await.unwrap(), Duration::from_millis(5))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(15)).await;
    assert!(host.commit(expired).await.is_err());
    let superseded = host
        .approve(host.review().await.unwrap(), Duration::from_secs(10))
        .await
        .unwrap();
    let current = host
        .approve(host.review().await.unwrap(), Duration::from_secs(10))
        .await
        .unwrap();
    assert!(host.commit(superseded).await.is_err());
    // A failed/replayed approval consumes its slot; obtain a fresh host-reviewed grant.
    // Approval lỗi/replay tiêu thụ slot; lấy grant mới đã được host review.
    assert!(host.commit(current).await.is_err());
    let approval = host
        .approve(host.review().await.unwrap(), Duration::from_secs(10))
        .await
        .unwrap();
    let result = host.commit(approval).await.unwrap();
    assert_eq!(result["status"]["state"], "committed");
    assert!(result["receipt"].is_object());
    assert_eq!(
        f.state
            .files
            .read_file(a, "sample.md")
            .await
            .unwrap()
            .content,
        b"staged A\n"
    );
    assert_eq!(
        f.state.files.read_file(a, "new.md").await.unwrap().content,
        b"approved generation\n"
    );
    assert!(f.state.files.read_file(a, "delete.md").await.is_err());
    assert_eq!(
        f.state
            .files
            .read_file(b, "sample.md")
            .await
            .unwrap()
            .content,
        b"project B\n"
    );
    assert!(host.review().await.is_err());
    other_host.discard().await.unwrap();
    assert!(other_host.review().await.is_err());
    bound.close().await.unwrap();
    other.close().await.unwrap();
    f.state.files.remove_project_root(a).await.unwrap();
    f.state.files.remove_project_root(b).await.unwrap();
    f.cleanup().await;
}

/// Verify real disk conflicts reject host commit and discard/Drop do not publish pending bytes.
/// Kiểm tra conflict disk thật chặn host commit và discard/Drop không publish bytes pending.
#[tokio::test]
async fn agent_staged_conflict_discard_and_drop() {
    let mut f = Fixture::isolated().await;
    let id = project(&mut f, "acp-r8-conflict", b"base\n").await;
    let exe = std::path::Path::new(env!("CARGO_BIN_EXE_forgerust"));
    let (mut bound, host) =
        BoundMcpSession::create_staged(f.state.db.clone(), id, Duration::from_secs(60))
            .await
            .unwrap();
    let mut client = connect_bound(&bound.codex_declaration(exe).unwrap()).await;
    rpc(
        &mut client,
        "tools/call",
        json!({"name":"write_file","arguments":{"path":"sample.md","content":"pending\n"}}),
    )
    .await;
    let approval = host
        .approve(host.review().await.unwrap(), Duration::from_secs(10))
        .await
        .unwrap();
    f.state
        .files
        .write_file(
            id,
            "sample.md",
            b"external\n",
            Some(&forgerust::modules::files::checksum::calculate(b"base\n")),
        )
        .await
        .unwrap();
    assert!(host.commit(approval).await.is_err());
    host.discard().await.unwrap();
    assert_eq!(
        f.state
            .files
            .read_file(id, "sample.md")
            .await
            .unwrap()
            .content,
        b"external\n"
    );
    bound.close().await.unwrap();
    let (bound, host) =
        BoundMcpSession::create_staged(f.state.db.clone(), id, Duration::from_secs(60))
            .await
            .unwrap();
    let mut client = connect_bound(&bound.codex_declaration(exe).unwrap()).await;
    rpc(
        &mut client,
        "tools/call",
        json!({"name":"write_file","arguments":{"path":"sample.md","content":"drop pending\n"}}),
    )
    .await;
    let approval = host
        .approve(host.review().await.unwrap(), Duration::from_secs(10))
        .await
        .unwrap();
    drop(bound);
    assert!(host.commit(approval).await.is_err());
    assert_eq!(
        f.state
            .files
            .read_file(id, "sample.md")
            .await
            .unwrap()
            .content,
        b"external\n"
    );
    f.state.files.remove_project_root(id).await.unwrap();
    f.cleanup().await;
}

/// Exercise staged ACP lifecycle through the real bridge and prove every exit discards pending bytes.
/// Chạy lifecycle ACP staged qua bridge thật và chứng minh mọi exit bỏ bytes pending.
#[tokio::test]
async fn agent_staged_acp_never_commits_implicitly() {
    let mut f = Fixture::isolated().await;
    let id = project(&mut f, "acp-r8-lifecycle", b"project A\n").await;
    let exe = std::path::Path::new(env!("CARGO_BIN_EXE_forgerust"));
    for mode in [
        "ok",
        "error",
        "eof",
        "mcp-eof",
        "protocol",
        "timeout",
        "cancel",
        "skip-mcp",
        "spawn-failure",
    ] {
        let (bound, host) =
            BoundMcpSession::create_staged(f.state.db.clone(), id, Duration::from_secs(30))
                .await
                .unwrap();
        let addr = address(&bound.codex_declaration(exe).unwrap());
        let command = if mode == "spawn-failure" {
            Command::new("/nonexistent/acp-fixture")
        } else {
            fake_adapter(&format!("staged-{mode}"))
        };
        let mut output = Vec::new();
        let cancel = async {
            if mode == "cancel" {
                tokio::time::sleep(Duration::from_millis(600)).await;
            } else {
                std::future::pending::<()>().await;
            }
        };
        let result = forgerust::cli::commands::agent::supervised_bound(
            command,
            "public staged fixture",
            Duration::from_secs(1),
            &mut output,
            cancel,
            bound,
            "codex",
            exe,
        )
        .await;
        assert_eq!(result.is_ok(), mode == "ok", "{mode}: {result:?}");
        assert!(
            host.review().await.is_err(),
            "{mode}: overlay must be revoked"
        );
        assert_eq!(
            f.state
                .files
                .read_file(id, "sample.md")
                .await
                .unwrap()
                .content,
            b"project A\n",
            "{mode}"
        );
        assert!(TcpStream::connect(addr).await.is_err(), "{mode}");
    }
    f.state.files.remove_project_root(id).await.unwrap();
    f.cleanup().await;
}

/// Drop the supervising future only after staged tool output, then verify revocation and unchanged disk.
/// Chỉ drop future giám sát sau output tool staged, rồi kiểm tra thu hồi và disk giữ nguyên.
#[tokio::test]
async fn agent_staged_future_drop_discards_overlay() {
    use tokio::io::AsyncReadExt;
    let mut f = Fixture::isolated().await;
    let id = project(&mut f, "acp-r8-abort", b"project A\n").await;
    let exe = std::path::Path::new(env!("CARGO_BIN_EXE_forgerust"));
    let (bound, host) =
        BoundMcpSession::create_staged(f.state.db.clone(), id, Duration::from_secs(60))
            .await
            .unwrap();
    let addr = address(&bound.codex_declaration(exe).unwrap());
    let (mut output, mut input) = tokio::io::duplex(4096);
    let mut run = Box::pin(forgerust::cli::commands::agent::supervised_bound(
        fake_adapter("staged-timeout"),
        "public staged fixture",
        Duration::from_secs(30),
        &mut output,
        std::future::pending(),
        bound,
        "codex",
        exe,
    ));
    let mut visible = [0u8; 16];
    tokio::select! {
        result=&mut run=>panic!("adapter must still be waiting: {result:?}"),
        result=timeout(Duration::from_secs(15),input.read_exact(&mut visible))=>{result.unwrap().unwrap();}
    }
    assert_eq!(&visible, b"fixture verified");
    assert!(
        host.review()
            .await
            .unwrap()
            .diff()
            .to_string()
            .contains("staged only")
    );
    drop(run);
    assert!(host.review().await.is_err());
    timeout(Duration::from_secs(3), async {
        while TcpStream::connect(&addr).await.is_ok() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        f.state
            .files
            .read_file(id, "sample.md")
            .await
            .unwrap()
            .content,
        b"project A\n"
    );
    f.state.files.remove_project_root(id).await.unwrap();
    f.cleanup().await;
}
