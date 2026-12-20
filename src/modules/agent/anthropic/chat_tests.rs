//! Offline production text-transport verification against a loopback Messages server.
//! Kiểm chứng transport text production offline với server Messages loopback.

use super::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Assert exact history, credential and tools-free payload while rejecting tool responses.
/// Kiểm tra history, credential và payload không tool, từ chối response tool.
#[tokio::test]
async fn text_chat_messages_contract() {
    for tool_reply in [false, true] {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let (header_end, length) = loop {
                let mut bytes = [0; 4096];
                let n = socket.read(&mut bytes).await.unwrap();
                assert!(n > 0);
                request.extend_from_slice(&bytes[..n]);
                if let Some(pos) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&request[..pos]).to_lowercase();
                    assert!(headers.starts_with("post /v1/messages "));
                    assert!(headers.contains("x-api-key: synthetic-key"));
                    assert!(headers.contains("anthropic-version: 2023-06-01"));
                    assert!(!headers.contains("authorization:"));
                    let length: usize = headers
                        .lines()
                        .find_map(|line| {
                            line.strip_prefix("content-length: ")
                                .map(|s| s.parse().unwrap())
                        })
                        .unwrap();
                    break (pos + 4, length);
                }
            };
            while request.len() < header_end + length {
                let mut bytes = [0; 4096];
                let n = socket.read(&mut bytes).await.unwrap();
                assert!(n > 0);
                request.extend_from_slice(&bytes[..n]);
            }
            let value: serde_json::Value =
                serde_json::from_slice(&request[header_end..header_end + length]).unwrap();
            assert_eq!(value["stream"], false);
            assert_eq!(value["model"], "fixture-model");
            assert_eq!(value["messages"].as_array().unwrap().len(), 3);
            assert_eq!(value["messages"][1]["content"], "previous reply");
            assert!(value.get("tools").is_none());
            assert!(value.get("tool_choice").is_none());
            assert!(value.get("project_id").is_none());
            let content = if tool_reply {
                serde_json::json!([{"type":"tool_use","id":"x","name":"file_read","input":{}}])
            } else {
                serde_json::json!([{"type":"text","text":"hello "},{"type":"text","text":"again"}])
            };
            let body = serde_json::json!({"type":"message","role":"assistant","content":content,"stop_reason":"end_turn"}).to_string();
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            socket.write_all(response.as_bytes()).await.unwrap();
        });
        let transport = AnthropicTransport::host_endpoint(
            "https://fixture.invalid/v1/messages",
            Some("synthetic-key"),
            "fixture-model",
            &["fixture-model"],
            4096,
        )
        .unwrap()
        .test_endpoint(address);
        let messages = [
            ("user", "first"),
            ("assistant", "previous reply"),
            ("user", "second"),
        ]
        .into_iter()
        .map(
            |(role, content)| crate::modules::agent_profiles::chat::ChatMessage {
                role: role.into(),
                content: content.into(),
            },
        )
        .collect::<Vec<_>>();
        let result = tokio::time::timeout(Duration::from_secs(5), transport.chat_text(&messages))
            .await
            .unwrap();
        if tool_reply {
            assert!(result.is_err());
        } else {
            assert_eq!(result.unwrap(), "hello again");
        }
        server.await.unwrap();
    }
}
