//! Offline ACP protocol and owned-process lifecycle regression tests; never call a model.
//! Test ACP protocol và lifecycle process offline; không gọi model bên ngoài.

use super::*;
use tokio::io::AsyncReadExt;

/// Use a literal offline Python fixture, never caller-supplied code or project files.
/// Dùng fixture Python offline literal, không nhận code caller hoặc file project.
fn fake(mode: &str) -> Command {
    let mut command = Command::new("/usr/bin/python3");
    command.args(["-u", "-c", r#"
import json, os, sys, subprocess, time
mode=sys.argv[1]
def emit(value): print(json.dumps(value),flush=True)
r=json.loads(sys.stdin.readline())
assert r['params']['protocolVersion']==1
assert 'SENTINEL_SECRET' not in os.environ
assert 'OPENAI_BASE_URL' not in os.environ
if mode=='handshake':
    emit({'jsonrpc':'2.0','id':r['id'],'error':{'code':-1,'message':'PRIVATE_SENTINEL'}})
    sys.exit(0)
emit({'jsonrpc':'2.0','id':1,'result':{'protocolVersion':1}})
r=json.loads(sys.stdin.readline())
assert r['params']['cwd']==os.getcwd()
assert r['params']['mcpServers']==[]
assert os.listdir(os.getcwd())==[]
emit({'jsonrpc':'2.0','id':2,'result':{'sessionId':'session-a'}})
r=json.loads(sys.stdin.readline())
assert r['method']=='session/prompt'
if mode=='oversized':
    print('x'*1048578,flush=True)
    time.sleep(30)
if mode=='permission':
    emit({'jsonrpc':'2.0','id':99,'method':'session/request_permission','params':{}})
    r=json.loads(sys.stdin.readline())
    assert r['result']['outcome']['outcome']=='cancelled'
    time.sleep(30)
if mode=='descendant':
    child=subprocess.Popen(['/usr/bin/sleep','30'])
    text='PID='+str(child.pid)+' CWD='+os.getcwd()+'\n'
else:
    text='safe text\n'
emit({'jsonrpc':'2.0','method':'session/update','params':{'sessionId':'foreign-session','update':{'sessionUpdate':'agent_message_chunk','content':{'type':'text','text':'WRONG_PROJECT'}}}})
emit({'jsonrpc':'2.0','method':'session/update','params':{'sessionId':'session-a','update':{'sessionUpdate':'agent_message_chunk','content':{'type':'text','text':text}}}})
if mode=='eof': sys.exit(0)
if mode in ['cancel','ignore','descendant']:
    r=json.loads(sys.stdin.readline())
    assert r['method']=='session/cancel' and r['params']['sessionId']=='session-a'
    assert 'id' not in r
    if mode=='ignore': time.sleep(30)
    emit({'jsonrpc':'2.0','id':3,'result':{'stopReason':'cancelled'}})
    time.sleep(30)
if mode=='timeout': time.sleep(30)
if mode=='wrong-id':
    emit({'jsonrpc':'2.0','id':77,'result':{'stopReason':'end_turn'}})
else:
    emit({'jsonrpc':'2.0','id':3,'result':{'stopReason':'end_turn'}})
"#, mode]);
    command
}

/// Validate prompts and backend names before any child or filesystem operation.
/// Kiểm tra prompt và tên backend trước mọi child hoặc filesystem operation.
#[test]
fn adapter_policy_is_fail_closed() {
    assert!(adapter_executable("bash").is_err());
    assert!(version_at_least("2.1.328", 2, 1, 328));
    assert!(version_at_least("2.1.329", 2, 1, 328));
    assert!(!version_at_least("2.1.invalid", 2, 1, 328));
    assert!(validate_prompt(" ").is_err());
    assert!(validate_prompt(&"x".repeat(MAX_PROMPT + 1)).is_err());
}

/// Verify safe completed stdio, session filtering and EOF/error rejection separately.
/// Kiểm tra stdio hoàn tất an toàn, lọc session và từ chối EOF/lỗi riêng biệt.
#[tokio::test]
async fn agent_stdio_protocol_matrix() {
    for (mode, success, message) in [
        ("ok", true, ""),
        ("eof", false, "closed before completion"),
        ("handshake", false, "initialization/session rejected"),
        ("wrong-id", false, "unexpected response identity"),
        ("oversized", false, "exceeds frame limit"),
        ("permission", false, "capability denied"),
        ("timeout", false, "turn timed out"),
    ] {
        let mut output = Vec::new();
        let result = supervised(
            fake(mode),
            "public fixture",
            Duration::from_millis(300),
            &mut output,
            std::future::pending(),
        )
        .await;
        assert_eq!(result.is_ok(), success, "{mode}: {result:?}");
        if !success {
            assert!(result.unwrap_err().to_string().contains(message), "{mode}");
        }
        let text = String::from_utf8(output).unwrap();
        assert!(!text.contains("WRONG_PROJECT"));
        assert!(!text.contains("PRIVATE_SENTINEL"));
    }
}

/// Synchronize on flushed text before cancelling the still-open prompt and force cleanup if ignored.
/// Đồng bộ text đã flush trước khi cancel prompt còn mở và cưỡng chế cleanup nếu bị lờ.
#[tokio::test]
async fn agent_stream_before_completion_cancel_and_descendants() {
    for mode in ["cancel", "ignore", "descendant"] {
        let (mut writer, mut reader) = tokio::io::duplex(4096);
        let (tx, rx) = tokio::sync::oneshot::channel();
        let cancel = async {
            let _ = rx.await;
        };
        let run = supervised(
            fake(mode),
            "public fixture",
            Duration::from_secs(5),
            &mut writer,
            cancel,
        );
        let observe = async {
            let mut line = String::new();
            let mut reader = BufReader::new(&mut reader);
            timeout(Duration::from_secs(5), reader.read_line(&mut line))
                .await
                .unwrap()
                .unwrap();
            assert!(
                !line.is_empty(),
                "text must arrive before cancel/completion"
            );
            tx.send(()).unwrap();
            line
        };
        let (result, line) = tokio::join!(run, observe);
        assert!(result.unwrap_err().to_string().contains("cancelled"));
        if mode == "descendant" {
            let pid: i32 = line
                .split_whitespace()
                .next()
                .unwrap()
                .strip_prefix("PID=")
                .unwrap()
                .parse()
                .unwrap();
            // SAFETY: signal zero only probes the PID supplied by our owned disposable child.
            // AN TOÀN: signal zero chỉ probe PID từ child disposable do test sở hữu.
            let alive = unsafe { libc::kill(pid, 0) } == 0;
            if alive {
                // A killed orphan may remain a zombie until PID 1 reaps it; it cannot run or hold descriptors.
                // Orphan bị kill có thể còn zombie tới khi PID 1 reap; không thể chạy hoặc giữ descriptor.
                let status =
                    std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
                assert!(
                    status.contains(") Z"),
                    "owned descendant must no longer execute"
                );
            }
            let cwd = line.trim().split(" CWD=").nth(1).unwrap();
            assert!(
                !Path::new(cwd).exists(),
                "scratch removed only after group cleanup"
            );
        }
    }
}

/// Reject malformed and unbounded frames without waiting for a line terminator.
/// Từ chối frame sai hoặc không bounded mà không đợi ký tự kết thúc dòng.
#[tokio::test]
async fn agent_frame_and_terminal_control_policy() {
    for bytes in [
        b"not-json\n".to_vec(),
        vec![b'x'; MAX_FRAME + 1],
        b"{}\n".to_vec(),
    ] {
        let mut reader = BufReader::new(std::io::Cursor::new(bytes));
        assert!(next_frame(&mut reader).await.is_err());
    }
    assert_eq!(sanitize("a\u{001b}\u{0007}\u{202e}\u{009b}\n\t"), "a\n\t");
}

/// Verify output is flushed while completion is deliberately withheld on a duplex transport.
/// Kiểm tra output flush khi cố ý giữ lại completion trên duplex transport.
#[tokio::test]
async fn agent_delta_is_visible_before_final_response() {
    let (mut transport_write, transport_read) = tokio::io::duplex(4096);
    let mut reader = BufReader::new(transport_read);
    let (mut output, mut visible) = tokio::io::duplex(4096);
    let mut deny = Vec::new();
    let consume = prompt_updates(&mut reader, &mut deny, "a", &mut output);
    let producer = async {
        send(&mut transport_write, json!({"jsonrpc":"2.0","method":"session/update","params":{
            "sessionId":"a","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"first"}}}
        })).await.unwrap();
        let mut bytes = [0; 5];
        timeout(Duration::from_secs(2), visible.read_exact(&mut bytes))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(&bytes, b"first");
        send(
            &mut transport_write,
            json!({"jsonrpc":"2.0","id":3,"result":{"stopReason":"end_turn"}}),
        )
        .await
        .unwrap();
    };
    let (result, ()) = tokio::join!(consume, producer);
    result.unwrap();
}
