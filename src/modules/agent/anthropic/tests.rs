//! Offline socket, decoder and native MCP continuation acceptance; fake provider keys only.
//! Nghiệm thu socket, decoder và continuation MCP native offline; chỉ key provider giả.

mod n12;
mod n4;
mod n5;
pub(super) mod n6r4;
mod native;

use super::payload::MessageContent;
use super::*;
use crate::modules::agent::contract::{HostContext, NativeSession};
use futures_util::FutureExt;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::oneshot,
    time::timeout,
};

/// Produce an immutable host-bound request for read-only tools or text-only.
/// Tạo request host bất biến cho tool chỉ đọc hoặc text-only.
fn request(tools: bool) -> NativeRequest {
    let boundary = if tools {
        ToolBoundary::ForgeRust(
            HostContext::authorized(1, 10, true, &[ReadTool::FileRead]).unwrap(),
        )
    } else {
        ToolBoundary::DirectTextOnly
    };
    NativeSession::new(boundary, Limits::default())
        .unwrap()
        .begin_turn()
        .unwrap()
}
/// Supply a bounded fake prompt/catalog; never discover external tools.
/// Cấp prompt/catalog giả bounded; không discovery tool ngoài.
fn input(tools: bool) -> MessagesRequest {
    MessagesRequest::prompt(
        "public fixture",
        if tools {
            vec![(
                ReadTool::FileRead,
                json!({"type":"object","properties":{"path":{"type":"string"}}}),
            )]
        } else {
            vec![]
        },
    )
    .unwrap()
}
/// Build a test-only loopback client by replacing the URL after production policy validation.
/// Tạo client loopback chỉ test bằng thay URL sau kiểm tra policy production.
fn transport(address: std::net::SocketAddr) -> AnthropicTransport {
    let mut t = AnthropicTransport::new(
        None,
        Some("FAKE_KEY_SENTINEL"),
        "fixture-model",
        &["fixture-model"],
        128,
    )
    .unwrap();
    t.endpoint = reqwest::Url::parse(&format!("http://{address}/v1/messages")).unwrap();
    t
}
/// Frame protocol-consistent SSE JSON, with explicit LF or CRLF separators.
/// Đóng frame SSE JSON đúng protocol với separator LF hoặc CRLF rõ ràng.
fn frame(v: Value, crlf: bool) -> Vec<u8> {
    let sep = if crlf { "\r\n" } else { "\n" };
    format!(
        "event: {}{sep}data: {}{sep}{sep}",
        v["type"].as_str().unwrap(),
        v
    )
    .into_bytes()
}
/// Create a complete text message preserving Unicode data.
/// Tạo message text đầy đủ giữ dữ liệu Unicode.
fn text_frames() -> Vec<Value> {
    vec![
        json!({"type":"message_start","message":{"role":"assistant","content":[]}}),
        json!({"type":"ping"}),
        json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"hi 界😀"}}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"message_delta","delta":{"stop_reason":"end_turn"}}),
        json!({"type":"message_stop"}),
    ]
}
/// Feed bytes independently of TCP segmentation and collect only complete domain events.
/// Nạp byte độc lập segmentation TCP và chỉ lấy domain event hoàn chỉnh.
fn feed(d: &mut Decoder, data: &[u8]) -> Result<Vec<ProviderEvent>, NativeError> {
    let mut events = vec![];
    for b in data {
        if let Some(e) = d.byte(*b)? {
            events.push(e);
        }
    }
    Ok(events)
}
/// Read one bounded HTTP request including its full declared body.
/// Đọc một HTTP request bounded gồm đầy đủ body đã khai báo.
async fn capture(peer: &mut TcpStream) -> Vec<u8> {
    let mut bytes = vec![];
    while !bytes.ends_with(b"\r\n\r\n") {
        let mut b = [0];
        peer.read_exact(&mut b).await.unwrap();
        bytes.push(b[0]);
        assert!(bytes.len() < 16384);
    }
    let headers = String::from_utf8(bytes.clone()).unwrap();
    let size = headers
        .lines()
        .find_map(|s| {
            s.to_ascii_lowercase()
                .strip_prefix("content-length:")
                .map(|v| v.trim().parse::<usize>().unwrap())
        })
        .unwrap_or(0);
    assert!(size <= payload::MAX_REQUEST);
    let mut body = vec![0; size];
    peer.read_exact(&mut body).await.unwrap();
    bytes.extend(body);
    bytes
}
/// Bound every harness join so no test leaves a listener/task behind.
/// Bound mỗi join harness để test không bỏ lại listener/task.
async fn joined(task: tokio::task::JoinHandle<()>) {
    timeout(Duration::from_secs(3), task)
        .await
        .unwrap()
        .unwrap();
}

/// Exercise actual HTTP headers/body, fragmented SSE and delta visibility before terminal bytes.
/// Kiểm tra HTTP headers/body thật, SSE phân mảnh và delta xuất hiện trước bytes terminal.
#[tokio::test]
async fn http_streaming_headers_and_host_correlation() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (seen_tx, seen_rx) = oneshot::channel();
    let (release_tx, release_rx) = oneshot::channel();
    let server = tokio::spawn(async move {
        let (mut peer, _) = listener.accept().await.unwrap();
        let bytes = capture(&mut peer).await;
        let split = bytes.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
        let headers = String::from_utf8(bytes[..split].to_vec())
            .unwrap()
            .to_lowercase();
        assert!(headers.starts_with("post /v1/messages http/1.1"));
        assert!(headers.contains("x-api-key: fake_key_sentinel"));
        assert!(headers.contains("anthropic-version: 2023-06-01"));
        assert!(headers.contains("content-type: application/json"));
        assert!(headers.contains("accept: text/event-stream"));
        assert_eq!(headers.matches("fake_key_sentinel").count(), 1);
        let body: Value = serde_json::from_slice(&bytes[split..]).unwrap();
        assert_eq!(body["model"], "fixture-model");
        assert_eq!(body["stream"], true);
        assert_eq!(body["max_tokens"], 128);
        assert_eq!(body["tools"], json!([]));
        assert!(!body.to_string().contains("FAKE_KEY_SENTINEL"));
        peer.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nConnection: close\r\n\r\n").await.unwrap();
        let frames = text_frames();
        for v in &frames[..4] {
            for b in frame(v.clone(), true) {
                peer.write_all(&[b]).await.unwrap();
            }
        }
        seen_tx.send(()).unwrap();
        release_rx.await.unwrap();
        for v in &frames[4..] {
            peer.write_all(&frame(v.clone(), false)).await.unwrap();
        }
    });
    let r = request(false);
    let mut t = transport(address);
    let mut stream = t
        .open(r.clone(), input(false), Cancellation::default())
        .await
        .unwrap();
    seen_rx.await.unwrap();
    let event = timeout(Duration::from_secs(2), stream.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(event.correlation, r.correlation);
    assert!(matches!(event.event,ProviderEvent::TextDelta(ref text) if text=="hi 界😀"));
    assert!(stream.projection().is_err());
    release_tx.send(()).unwrap();
    assert!(matches!(
        stream.next().await.unwrap().unwrap().event,
        ProviderEvent::Stop(StopReason::EndTurn)
    ));
    assert!(stream.next().await.unwrap().is_none());
    assert_eq!(stream.projection().unwrap().len(), 1);
    joined(server).await;
}

/// Cancel or time out blocked headers/body and observe peer EOF without sending more bytes.
/// Hủy hoặc timeout headers/body đang chờ và quan sát EOF peer không gửi thêm byte.
#[tokio::test]
async fn http_cancel_timeout_and_drop_release_socket() {
    for body in [false, true] {
        for mode in ["cancel", "timeout", "drop"] {
            if !body && mode == "drop" {
                continue;
            }
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let (ready_tx, ready_rx) = oneshot::channel();
            let server = tokio::spawn(async move {
                let (mut peer, _) = listener.accept().await.unwrap();
                capture(&mut peer).await;
                if body {
                    peer.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n").await.unwrap();
                }
                ready_tx.send(()).unwrap();
                let mut b = [0; 1];
                assert_eq!(
                    timeout(Duration::from_secs(2), peer.read(&mut b))
                        .await
                        .unwrap()
                        .unwrap(),
                    0
                );
            });
            let token = Cancellation::default();
            let signal = token.clone();
            let mut t = transport(address);
            if mode == "timeout" {
                t.timeouts = Timeouts {
                    headers: Duration::from_millis(100),
                    idle: Duration::from_millis(100),
                    total: Duration::from_millis(150),
                };
            }
            let op = tokio::spawn(async move {
                let opened = t.open(request(false), input(false), token).await;
                match opened {
                    Ok(mut stream) => {
                        if mode == "drop" {
                            drop(stream);
                            return None;
                        }
                        let result = stream.next().await;
                        assert!(stream.response.is_none());
                        assert!(stream.next().await.is_err());
                        Some(result.err().unwrap())
                    }
                    Err(e) => Some(e),
                }
            });
            ready_rx.await.unwrap();
            if mode == "cancel" {
                signal.cancel();
                signal.cancel();
            }
            let result = timeout(Duration::from_secs(2), op).await.unwrap().unwrap();
            if mode != "drop" {
                assert_eq!(
                    result,
                    Some(if mode == "cancel" {
                        NativeError::Cancelled
                    } else {
                        NativeError::Timeout
                    })
                );
            }
            joined(server).await;
        }
    }
}

/// Status errors are returned without reading huge bodies; redirect target never sees credentials.
/// Lỗi status trả về không đọc body lớn; đích redirect không thấy credential.
#[tokio::test]
async fn http_status_redirect_content_type_and_no_replay() {
    let target = TcpListener::bind("127.0.0.1:0").await.unwrap();
    for (status, kind, expected) in [
        (302, "text/event-stream", NativeError::Provider),
        (401, "application/json", NativeError::Credential),
        (500, "text/event-stream", NativeError::Provider),
        (200, "text/event-stream-evil", NativeError::Protocol),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let location = target.local_addr().unwrap();
        let (end_tx, end_rx) = oneshot::channel();
        let server = tokio::spawn(async move {
            let (mut peer, _) = listener.accept().await.unwrap();
            capture(&mut peer).await;
            peer.write_all(format!("HTTP/1.1 {status} Test\r\nContent-Type: {kind}\r\nLocation: http://{location}/v1/messages\r\nContent-Length: 999999999\r\nConnection: close\r\n\r\n").as_bytes()).await.unwrap();
            let mut b = [0; 1];
            assert_eq!(
                timeout(Duration::from_secs(2), peer.read(&mut b))
                    .await
                    .unwrap()
                    .unwrap(),
                0
            );
            end_rx.await.unwrap();
            assert!(listener.accept().now_or_never().is_none());
        });
        let mut t = transport(address);
        let result = t
            .open(request(false), input(false), Cancellation::default())
            .await;
        assert_eq!(result.unwrap_err(), expected);
        assert!(target.accept().now_or_never().is_none());
        end_tx.send(()).unwrap();
        joined(server).await;
    }
}

/// Refuse oversized requests and cancelled setup before a TCP connection is opened.
/// Từ chối request quá lớn và setup đã cancel trước khi mở kết nối TCP.
#[tokio::test]
async fn http_no_connection_on_validation_failure() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut t = transport(listener.local_addr().unwrap());
    let huge = MessagesRequest {
        messages: vec![MessageContent {
            role: "user",
            content: vec![ContentBlock::Text {
                text: "x".repeat(payload::MAX_REQUEST),
            }],
        }],
        definitions: vec![],
    };
    assert_eq!(
        t.open(request(false), huge, Cancellation::default())
            .await
            .unwrap_err(),
        NativeError::Limit
    );
    let token = Cancellation::default();
    token.cancel();
    assert_eq!(
        t.open(request(false), input(false), token)
            .await
            .unwrap_err(),
        NativeError::Cancelled
    );
    assert!(listener.accept().now_or_never().is_none());
}

/// Production endpoints/models/secrets fail closed and all payload diagnostics are redacted.
/// Endpoint/model/secret production fail closed và mọi diagnostic payload được che.
#[test]
fn production_policy_and_redaction() {
    for url in [
        "http://api.anthropic.com/v1/messages",
        "https://evil.test/v1/messages",
        "https://api.anthropic.com:443/v1/messages",
        "https://api.anthropic.com:8443/v1/messages",
        "https://u:p@api.anthropic.com/v1/messages",
        "https://api.anthropic.com/v1/messages?x=1",
        "https://api.anthropic.com/v1/messages#x",
        "https://api.anthropic.com/v1/other",
    ] {
        assert!(matches!(
            AnthropicTransport::new(Some(url), Some("fake"), "m", &["m"], 1),
            Err(NativeError::Config)
        ));
    }
    assert!(matches!(
        AnthropicTransport::new(None, None, "m", &["m"], 1),
        Err(NativeError::Credential)
    ));
    assert!(matches!(
        AnthropicTransport::new(None, Some("x\n"), "m", &["m"], 1),
        Err(NativeError::Credential)
    ));
    assert!(matches!(
        AnthropicTransport::new(None, Some("fake"), "m", &[], 1),
        Err(NativeError::Config)
    ));
    let t = AnthropicTransport::new(None, Some("KEY_SENTINEL"), "m", &["m"], 1).unwrap();
    let payload = MessagesRequest::prompt("PROMPT_SENTINEL", vec![]).unwrap();
    let blocks = ContentBlock::Text {
        text: "BODY_SENTINEL".into(),
    };
    let debug = format!("{t:?} {payload:?} {blocks:?} {}", NativeError::Provider);
    for secret in [
        "KEY_SENTINEL",
        "PROMPT_SENTINEL",
        "BODY_SENTINEL",
        "api.anthropic.com",
    ] {
        assert!(!debug.contains(secret));
    }
}

/// Check every UTF-8/JSON chunk split and both separator forms; ping/unknown events are metadata.
/// Kiểm tra mọi điểm chia UTF-8/JSON và hai separator; ping/event lạ là metadata.
#[test]
fn decoder_all_byte_splits_and_multiline() {
    for crlf in [false, true] {
        let mut wire = vec![];
        for v in text_frames() {
            wire.extend(frame(v, crlf));
        }
        for split in 0..=wire.len() {
            let mut d = Decoder::new(&request(false).boundary);
            let mut events = feed(&mut d, &wire[..split]).unwrap();
            events.extend(feed(&mut d, &wire[split..]).unwrap());
            assert_eq!(events.len(), 2);
            assert!(d.done);
        }
    }
    let mut d = Decoder::new(&request(false).boundary);
    let frames=b":comment\r\n\r\nevent: ping\r\ndata: {\"type\":\r\ndata: \"ping\"}\r\n\r\nevent: unknown\ndata: {\"type\":\"unknown\"}\n\n";
    assert!(feed(&mut d, frames).unwrap().is_empty());
}

/// Assemble complete tool JSON at block_stop and preserve ordered continuation/provider IDs.
/// Ghép JSON tool hoàn chỉnh tại block_stop và giữ thứ tự continuation/ID provider.
#[test]
fn decoder_tool_continuation_and_guards() {
    let r = request(true);
    let mut d = Decoder::new(&r.boundary);
    feed(&mut d, &frame(text_frames()[0].clone(), false)).unwrap();
    let start = json!({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"provider-1","name":"file_read","input":{}}});
    feed(&mut d, &frame(start, false)).unwrap();
    for part in ["{\"pa", "th\":\"a.rs\"}"] {
        assert!(feed(&mut d,&frame(json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":part}}),false)).unwrap().is_empty());
    }
    let calls = feed(
        &mut d,
        &frame(json!({"type":"content_block_stop","index":0}), false),
    )
    .unwrap();
    assert!(
        matches!(&calls[0],ProviderEvent::ToolCall{provider_id,..} if provider_id=="provider-1")
    );
    assert!(
        feed(
            &mut d,
            &frame(
                json!({"type":"message_delta","delta":{"stop_reason":"tool_use"}}),
                false
            )
        )
        .unwrap()
        .is_empty()
    );
    feed(&mut d, &frame(json!({"type":"message_stop"}), false)).unwrap();
    let continuation = input(true)
        .continuation(
            d.projection().unwrap(),
            vec![ContentBlock::ToolResult {
                tool_use_id: "provider-1".into(),
                content: "result".into(),
                is_error: true,
            }],
        )
        .unwrap();
    let body: Value =
        serde_json::from_slice(&continuation.encode("m", 1, &r.boundary).unwrap()).unwrap();
    assert_eq!(body["messages"][1]["role"], "assistant");
    assert_eq!(body["messages"][1]["content"][0]["id"], "provider-1");
    assert_eq!(
        body["messages"][2]["content"][0]["tool_use_id"],
        "provider-1"
    );
    assert_eq!(body["messages"][2]["content"][0]["is_error"], true);
    assert!(
        input(true)
            .continuation(
                d.projection().unwrap(),
                vec![ContentBlock::ToolResult {
                    tool_use_id: "wrong".into(),
                    content: "result".into(),
                    is_error: false
                }]
            )
            .is_err()
    );
}
