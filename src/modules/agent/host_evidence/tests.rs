//! Offline protocol and owned-child failure tests; synthetic frames are never acceptance evidence.
//! Test protocol và lỗi child sở hữu offline; frame tổng hợp không phải evidence nghiệm thu.

use super::*;
use serde_json::{Value, json};
use std::process::Stdio;
use tokio::{io::AsyncWriteExt, process::Command};

/// Pin correlation before constructing any synthetic frame.
/// Pin correlation trước khi dựng mọi frame tổng hợp.
fn scope(mode: Mode) -> Expected {
    Expected {
        run: Uuid::new_v4(),
        session: Uuid::new_v4(),
        mode,
    }
}

/// Construct strictly ordered protocol fixtures without source or database access.
/// Dựng fixture protocol đúng thứ tự không truy cập source hoặc database.
fn frames(expected: Expected) -> Vec<Value> {
    let names: &[&str] = match expected.mode {
        Mode::Preflight => &["bound", "prepared", "session_closed", "pool_closed", "done"],
        Mode::Read => &[
            "bound",
            "end_turn",
            "session_closed",
            "pool_closed",
            "read_pass",
            "done",
        ],
        Mode::CancelSse => &[
            "bound",
            "cancel_sse",
            "session_closed",
            "pool_closed",
            "cancel_confirmed",
            "done",
        ],
        Mode::CancelRpc => &[
            "bound",
            "cancel_rpc",
            "session_closed",
            "pool_closed",
            "cancel_confirmed",
            "done",
        ],
        Mode::Staged => &[
            "bound",
            "staged_readback",
            "entry_present",
            "end_turn",
            "session_closed",
            "pool_closed",
            "entry_absent",
            "done",
        ],
    };
    let mode = match expected.mode {
        Mode::Preflight => "preflight",
        Mode::Read => "read",
        Mode::Staged => "staged",
        Mode::CancelSse => "cancel_sse",
        Mode::CancelRpc => "cancel_rpc",
    };
    names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            json!({
                "version":1, "run":expected.run, "session":expected.session,
                "mode":mode, "sequence":i+1, "event":name,
            })
        })
        .collect()
}

/// Encode bounded synthetic JSON lines for the dedicated evidence channel.
/// Mã hóa JSON lines tổng hợp bounded cho kênh evidence riêng.
fn bytes(frames: &[Value]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for frame in frames {
        bytes.extend(serde_json::to_vec(frame).unwrap());
        bytes.push(b'\n');
    }
    bytes
}

/// Exercise exact sequences for all three modes without granting run authority.
/// Kiểm tra sequence chính xác cho cả ba mode không cấp quyền chạy.
#[tokio::test]
async fn native_n10_wire_modes() {
    for mode in [
        Mode::Preflight,
        Mode::Read,
        Mode::Staged,
        Mode::CancelSse,
        Mode::CancelRpc,
    ] {
        let expected = scope(mode);
        let payload = bytes(&frames(expected));
        let completion = validate_stream(
            &mut payload.as_slice(),
            expected,
            Instant::now() + Duration::from_secs(1),
        )
        .await
        .unwrap();
        assert_eq!(completion.mode, mode);
        assert_eq!(completion.frames, frames(expected).len());
    }
}

/// Reject version, correlation, unknown fields, forged scope and finite-vocabulary violations.
/// Chặn version, correlation, field lạ, scope giả và vi phạm từ vựng hữu hạn.
#[tokio::test]
async fn native_n10_wire_scope_schema() {
    let expected = scope(Mode::Preflight);
    for (field, value) in [
        ("version", json!(2)),
        ("version", json!("1")),
        ("run", json!(Uuid::new_v4())),
        ("session", json!(Uuid::new_v4())),
        ("mode", json!("read")),
        ("sequence", json!(0)),
        ("event", json!("read_pass")),
        ("actor", json!(1)),
        ("project", json!(1)),
        ("profile", json!("staged")),
        ("endpoint", json!("https://invalid.example/v1/messages")),
        ("contract", json!({})),
        ("diagnostic", json!("UNTRUSTED_SENTINEL")),
    ] {
        let mut rows = frames(expected);
        rows[0][field] = value;
        let payload = bytes(&rows);
        let error = validate_stream(
            &mut payload.as_slice(),
            expected,
            Instant::now() + Duration::from_secs(1),
        )
        .await
        .unwrap_err();
        assert_eq!(error.to_string(), "native_host_evidence_invalid");
    }
    let mut nil = expected;
    nil.run = Uuid::nil();
    assert!(
        validate_stream(&mut &b""[..], nil, Instant::now() + Duration::from_secs(1))
            .await
            .is_err()
    );
}

/// Missing, duplicate, extra and reordered verdict/receipt/lifecycle frames always fail.
/// Frame verdict/receipt/lifecycle thiếu, trùng, dư hoặc sai thứ tự luôn thất bại.
#[tokio::test]
async fn native_n10_wire_cardinality() {
    for mode in [
        Mode::Preflight,
        Mode::Read,
        Mode::Staged,
        Mode::CancelSse,
        Mode::CancelRpc,
    ] {
        let expected = scope(mode);
        let original = frames(expected);
        for index in 0..original.len() {
            for duplicate in [false, true] {
                let mut rows = original.clone();
                if duplicate {
                    rows.insert(index, original[index].clone());
                } else {
                    rows.remove(index);
                }
                // Re-number so cardinality/order is checked independently of sequence.
                // Đánh lại số để kiểm tra cardinality/thứ tự độc lập với sequence.
                for (i, row) in rows.iter_mut().enumerate() {
                    row["sequence"] = json!(i + 1);
                }
                let payload = bytes(&rows);
                assert!(
                    validate_stream(
                        &mut payload.as_slice(),
                        expected,
                        Instant::now() + Duration::from_secs(1)
                    )
                    .await
                    .is_err()
                );
            }
        }
        let mut rows = original.clone();
        rows.swap(1, 2);
        let payload = bytes(&rows);
        assert!(
            validate_stream(
                &mut payload.as_slice(),
                expected,
                Instant::now() + Duration::from_secs(1)
            )
            .await
            .is_err()
        );
    }
}

/// EOF mid-frame, overflow, trailing data and an unclosed stream cannot certify completion.
/// EOF giữa frame, overflow, dữ liệu dư và stream không đóng không xác nhận completion.
#[tokio::test]
async fn native_n10_wire_bounds() {
    let expected = scope(Mode::Read);
    let good = bytes(&frames(expected));
    for payload in [
        Vec::new(),
        good[..good.len() - 1].to_vec(),
        vec![b'x'; FRAME_CAP + 1],
        [good.clone(), b"x".to_vec()].concat(),
        b"native_observer fake\n".to_vec(),
        vec![0xff, b'\n'],
    ] {
        assert!(
            validate_stream(
                &mut payload.as_slice(),
                expected,
                Instant::now() + Duration::from_secs(1)
            )
            .await
            .is_err()
        );
    }
    let (_writer, mut reader) = tokio::io::duplex(32);
    let error = validate_stream(
        &mut reader,
        expected,
        Instant::now() + Duration::from_millis(20),
    )
    .await
    .unwrap_err();
    assert_eq!(error.to_string(), "native_host_evidence_timeout");
}

/// Fragmented IPC must finish at EOF; a done frame without EOF remains unconfirmed.
/// IPC phân mảnh phải kết thúc ở EOF; frame done không có EOF vẫn chưa được xác nhận.
#[tokio::test]
async fn native_n10_wire_fragmented_eof() {
    let expected = scope(Mode::Preflight);
    let payload = bytes(&frames(expected));
    let (mut writer, mut reader) = tokio::io::duplex(31);
    let send = async {
        for chunk in payload.chunks(7) {
            writer.write_all(chunk).await.unwrap();
        }
        writer.shutdown().await.unwrap();
    };
    let read = validate_stream(
        &mut reader,
        expected,
        Instant::now() + Duration::from_secs(1),
    );
    let ((), result) = tokio::join!(send, read);
    assert!(result.is_ok());

    let (mut writer, mut reader) = tokio::io::duplex(2048);
    writer.write_all(&payload).await.unwrap();
    assert_eq!(
        validate_stream(
            &mut reader,
            expected,
            Instant::now() + Duration::from_millis(20)
        )
        .await
        .unwrap_err()
        .to_string(),
        "native_host_evidence_timeout"
    );
}

/// Duplicate JSON keys and non-Absent observation outcomes cannot become a successful receipt.
/// Key JSON trùng và outcome observation khác Absent không trở thành receipt thành công.
#[tokio::test]
async fn native_n10_wire_receipt_failure() {
    let expected = scope(Mode::Staged);
    for name in [
        "still_present",
        "session_gone",
        "permission_denied",
        "storage_error",
    ] {
        let mut rows = frames(expected);
        rows[6]["event"] = json!(name);
        let payload = bytes(&rows);
        assert!(
            validate_stream(
                &mut payload.as_slice(),
                expected,
                Instant::now() + Duration::from_secs(1)
            )
            .await
            .is_err()
        );
    }
    let rows = frames(expected);
    let mut line = serde_json::to_string(&rows[0]).unwrap();
    line.insert_str(1, "\"version\":1,");
    line.push('\n');
    let payload = [line.into_bytes(), bytes(&rows[1..])].concat();
    assert!(
        validate_stream(
            &mut payload.as_slice(),
            expected,
            Instant::now() + Duration::from_secs(1)
        )
        .await
        .is_err()
    );
}

/// Spawn a test-owned shell with bounded inherited output; never accept a caller PID.
/// Spawn shell thuộc test với output kế thừa bounded; không nhận PID caller.
fn child(script: &str) -> Child {
    Command::new("/bin/sh")
        .args(["-c", script])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .unwrap()
}

/// Model-like stdout/stderr frames cannot substitute for missing private-channel evidence.
/// Frame giống output model ở stdout/stderr không thay evidence kênh riêng bị thiếu.
#[tokio::test]
async fn native_n10_wire_stdout_is_not_evidence() {
    let expected = scope(Mode::Read);
    let mut command = Command::new("/bin/sh");
    let payload = String::from_utf8(bytes(&frames(expected))).unwrap();
    let process = command
        .args([
            "-c",
            "printf '%s' \"$SYNTHETIC\"; printf '%s' \"$SYNTHETIC\" >&2",
        ])
        .env("SYNTHETIC", payload)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    assert!(
        collect_owned_child(process, &b""[..], expected, Duration::from_secs(1))
            .await
            .is_err()
    );
}

/// A separate local IPC stream can validate framing while output is discarded and child reaped.
/// Stream IPC local riêng kiểm tra framing trong khi output bị bỏ và child được reap.
#[cfg(unix)]
#[tokio::test]
async fn native_n10_wire_dedicated_channel() {
    let expected = scope(Mode::Preflight);
    let (mut writer, reader) = tokio::net::UnixStream::pair().unwrap();
    let payload = bytes(&frames(expected));
    let send = async {
        writer.write_all(&payload).await.unwrap();
        writer.shutdown().await.unwrap();
    };
    let collect = collect_owned_child(
        child("printf ignored; printf ignored >&2"),
        reader,
        expected,
        Duration::from_secs(1),
    );
    let ((), result) = tokio::join!(send, collect);
    assert_eq!(result.unwrap().mode, Mode::Preflight);
}

/// Timeout and output overflow terminate/reap only the child owned by this collector.
/// Timeout và overflow output kết thúc/reap riêng child do collector sở hữu.
#[cfg(unix)]
#[tokio::test]
async fn native_n10_wire_child_cleanup() {
    let expected = scope(Mode::Preflight);
    let good = bytes(&frames(expected));
    for script in ["exec sleep 30", "exec yes UNTRUSTED_OUTPUT"] {
        let process = child(script);
        let pid = process.id().unwrap();
        let result = collect_owned_child(
            process,
            good.as_slice(),
            expected,
            Duration::from_millis(50),
        )
        .await;
        assert!(result.is_err());
        // SAFETY: waitpid observes only our known child, already reaped by the collector.
        // AN TOÀN: waitpid chỉ quan sát child đã biết của test, đã được collector reap.
        let observed = unsafe { libc::waitpid(pid as i32, std::ptr::null_mut(), libc::WNOHANG) };
        assert_eq!(observed, -1);
        assert_eq!(
            io::Error::last_os_error().raw_os_error(),
            Some(libc::ECHILD)
        );
    }
    assert!(
        collect_owned_child(
            child("exit 1"),
            good.as_slice(),
            expected,
            Duration::from_secs(1)
        )
        .await
        .is_err()
    );
}
