//! Offline acceptance collector regression and owned-child signal tests, never live provider calls.
//! Regression collector nghiệm thu offline và signal child sở hữu, không gọi provider live.

#[path = "support/native_collector.rs"]
mod collector;
#[path = "support/native_semantic.rs"]
mod semantic;
use std::{process::Stdio, time::Duration};
use tokio::{io::AsyncWriteExt, process::Command};

/// Build a synthetic observer frame for collector rejection tests only.
/// Dựng frame observer tổng hợp chỉ dùng test từ chối collector.
fn event(sequence: usize, name: &str) -> String {
    format!(
        "native_observer {}\n",
        serde_json::json!({"sequence":sequence,"event":name,"tool":null,"ok":null})
    )
}
/// Reject malformed, missing, reordered, incomplete, truncated and oversized evidence.
/// Chặn evidence lỗi, thiếu, sai thứ tự, không hoàn chỉnh, cụt và vượt giới hạn.
#[tokio::test]
async fn native_n6_collector_rejects_invalid_evidence() {
    for bytes in [
        b"native_observer nope\n".to_vec(),
        event(2, "text_delta").into_bytes(),
        b"native_observation_incomplete\n".to_vec(),
        event(1, "session_unconfirmed").into_bytes(),
        b"native_observer {}".to_vec(),
        vec![b'x'; 4097],
    ] {
        assert!(
            collector::pipes(&b""[..], bytes.as_slice(), Duration::from_secs(1), || Ok(
                false
            ))
            .await
            .is_err()
        );
    }
    let text = event(1, "text_delta");
    let evidence = collector::pipes(
        &b"end_turn fake stdout"[..],
        text.as_bytes(),
        Duration::from_secs(1),
        || Ok(false),
    )
    .await
    .unwrap();
    assert!(!evidence.completed());
    assert!(!evidence.cancelled());
    let terminal = event(1, "end_turn_validated") + &event(2, "text_delta");
    let mut signalled = false;
    collector::pipes(
        &b""[..],
        terminal.as_bytes(),
        Duration::from_secs(1),
        || {
            signalled = true;
            Ok(true)
        },
    )
    .await
    .unwrap();
    assert!(
        !signalled,
        "terminal-winning race must not trigger cancellation"
    );
}

/// Reject cross-invocation receipts, admission after revoke, and drain before revocation.
/// Chặn receipt khác invocation, admission sau revoke và drain trước revocation.
#[tokio::test]
async fn native_n6_collector_invocation_guards() {
    let invocation = |sequence, id, phase| {
        format!(
            "native_observer {}\n",
            serde_json::json!({
                "sequence":sequence,"event":phase,"tool":null,"ok":null,"invocation":id
            })
        )
    };
    for bytes in [
        invocation(1, 1, "invocation_revoked") + &invocation(2, 1, "dispatcher_admitted"),
        invocation(1, 1, "dispatcher_admitted") + &invocation(2, 1, "dispatcher_admitted"),
        invocation(1, 1, "receipt_returned") + &invocation(2, 2, "wire_reply_correlated"),
        invocation(1, 1, "invocation_drain"),
    ] {
        assert!(
            collector::pipes(&b""[..], bytes.as_bytes(), Duration::from_secs(1), || Ok(
                false
            ))
            .await
            .is_err()
        );
    }
}

/// Exercise actual binary preflight; stdout and absence of metadata cannot certify completion.
/// Kiểm tra preflight binary thật; stdout và metadata thiếu không thể chứng nhận completion.
#[tokio::test]
async fn native_n6_collector_workspace_cli() {
    let mut command = Command::new(env!("CARGO_BIN_EXE_forgerust"));
    command
        .args([
            "agent",
            "run",
            "--backend",
            "native-anthropic",
            "--prompt",
            "synthetic",
            "--timeout-secs",
            "1",
        ])
        .env_remove("ANTHROPIC_API_KEY")
        .env_remove("FORGERUST_NATIVE_CONFIG_FILE")
        .env_remove("FORGERUST_NATIVE_PROTOCOL")
        .env_remove("FORGERUST_NATIVE_ALLOWED_MODELS")
        .env_remove("FORGERUST_CLAUDE_BASE_URL")
        .env("FORGERUST_CLAUDE_MODEL", "claude-sonnet-4-5-20250929")
        .env("FORGERUST_NATIVE_OBSERVER", "1")
        .env("RUST_LOG", "off")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(Stdio::null())
        .kill_on_drop(true);
    let mut child = command.spawn().unwrap();
    let evidence = collector::child(&mut child, false, Duration::from_secs(10))
        .await
        .unwrap();
    assert!(!evidence.exit_success);
    assert!(!evidence.completed());
}

/// Test SIGINT delivery to an owned pending child using a synthetic emitter, not native runtime evidence.
/// Test gửi SIGINT tới child pending sở hữu dùng emitter tổng hợp, không phải evidence native runtime.
#[tokio::test]
async fn native_n6_collector_owned_sigint() {
    let script = r#"
import signal,sys
def stop(sig,frame):
    for seq,name in [(2,"cancel_signal"),(3,"session_closed"),(4,"pool_closed")]:
        print('native_observer {"sequence":%d,"event":"%s","tool":null,"ok":null}'%(seq,name),file=sys.stderr,flush=True)
    sys.exit(1)
signal.signal(signal.SIGINT,stop)
# Avoid reentrant stderr writes if SIGINT arrives while the readiness frame flushes.
# Tranh ghi stderr long nhau neu SIGINT den luc flush frame san sang.
signal.pthread_sigmask(signal.SIG_BLOCK,{signal.SIGINT})
print('native_observer {"sequence":1,"event":"text_delta","tool":null,"ok":null}',file=sys.stderr,flush=True)
signal.pthread_sigmask(signal.SIG_UNBLOCK,{signal.SIGINT})
signal.pause()
"#;
    let mut child = Command::new("python3")
        .args(["-c", script])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let evidence = collector::child(&mut child, true, Duration::from_secs(5))
        .await
        .unwrap();
    assert!(evidence.cancelled(), "{evidence:?}");
    assert!(!evidence.completed());
}

/// Drain stdout concurrently while metadata arrives, without retaining untrusted text.
/// Đọc stdout đồng thời khi metadata đến, không giữ text không tin cậy.
#[tokio::test]
async fn native_n6_collector_concurrent_pipes() {
    let (mut out, stdout) = tokio::io::duplex(32);
    let (mut err, stderr) = tokio::io::duplex(32);
    let producing = async {
        let output = async {
            out.write_all(&vec![b'x'; 32768]).await.unwrap();
            drop(out);
        };
        let events = async {
            for (i, name) in [
                "text_delta",
                "end_turn_validated",
                "session_closed",
                "pool_closed",
            ]
            .iter()
            .enumerate()
            {
                err.write_all(event(i + 1, name).as_bytes()).await.unwrap();
            }
            drop(err);
        };
        tokio::join!(output, events);
    };
    let (evidence, ()) = tokio::join!(
        collector::pipes(stdout, stderr, Duration::from_secs(3), || Ok(false)),
        producing
    );
    let mut evidence = evidence.unwrap();
    evidence.exit_success = true;
    assert_eq!(evidence.stdout_bytes, 32768);
    assert!(evidence.completed());
}
