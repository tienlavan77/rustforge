//! Fake Anthropic HTTP to real ForgeRust tool dispatch and ordered continuation.
//! HTTP Anthropic giả tới dispatch tool ForgeRust thật và continuation đúng thứ tự.

use super::*;
use crate::modules::agent::bridge::{NativeBridge, tests::Fixture};

/// Exercise the complete N3 single tool turn without an external provider or ACP adapter.
/// Kiểm tra toàn bộ một turn tool N3 không dùng provider ngoài hoặc adapter ACP.
#[tokio::test]
async fn native_http_mcp_continuation_preserves_provider_id() {
    let mut fixture = Fixture::new().await;
    let project = fixture.project(b"native production evidence\n").await;
    let (mut bridge, _) = NativeBridge::create(
        fixture.pool.clone(),
        fixture.actor,
        project,
        Duration::from_secs(30),
        false,
    )
    .await
    .unwrap();
    let request = bridge.begin_turn().unwrap();
    let input = bridge.prompt("read sample.md").unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        for round in 0..2 {
            let (mut peer, _) = listener.accept().await.unwrap();
            let bytes = capture(&mut peer).await;
            let split = bytes.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
            let body: Value = serde_json::from_slice(&bytes[split..]).unwrap();
            assert_eq!(body["tools"].as_array().unwrap().len(), 4);
            assert!(
                body["tools"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|v| v["name"] != "edit_commit")
            );
            let frames = if round == 0 {
                vec![
                    json!({"type":"message_start","message":{"role":"assistant","content":[]}}),
                    json!({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"provider-original-id","name":"file_read","input":{}}}),
                    json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"path\":\"sample.md\"}"}}),
                    json!({"type":"content_block_stop","index":0}),
                    json!({"type":"message_delta","delta":{"stop_reason":"tool_use"}}),
                    json!({"type":"message_stop"}),
                ]
            } else {
                assert_eq!(body["messages"][1]["role"], "assistant");
                assert_eq!(
                    body["messages"][1]["content"][0]["id"],
                    "provider-original-id"
                );
                let result = &body["messages"][2]["content"][0];
                assert_eq!(result["tool_use_id"], "provider-original-id");
                assert_eq!(result["is_error"], false);
                let tool: Value =
                    serde_json::from_str(result["content"].as_str().unwrap()).unwrap();
                assert_eq!(
                    tool["structuredContent"]["content"],
                    "native production evidence\n"
                );
                assert_eq!(tool["structuredContent"]["source"], "disk");
                text_frames()
            };
            peer.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
            )
            .await
            .unwrap();
            for value in frames {
                peer.write_all(&frame(value, false)).await.unwrap();
            }
        }
    });
    let mut provider = transport(address);
    let mut stream = provider
        .open(request.clone(), input.clone(), Cancellation::default())
        .await
        .unwrap();
    while let Some(envelope) = stream.next().await.unwrap() {
        bridge.receive(envelope).unwrap();
    }
    let projection = stream.projection().unwrap().to_vec();
    let results = bridge
        .dispatch(
            &Cancellation::default(),
            tokio::time::Instant::now() + Duration::from_secs(10),
        )
        .await
        .unwrap();
    let results = results
        .into_iter()
        .map(|result| result.into_block(&request).unwrap())
        .collect();
    let next_input = input.continuation(&projection, results).unwrap();
    let next = bridge.continue_turn().unwrap();
    let mut stream = provider
        .open(next, next_input, Cancellation::default())
        .await
        .unwrap();
    while let Some(envelope) = stream.next().await.unwrap() {
        bridge.receive(envelope).unwrap();
    }
    joined(server).await;
    bridge.close().await.unwrap();
    fixture.cleanup().await;
}

/// Staged schema count does not weaken the content-block and commit boundaries.
/// Số schema staged không làm yếu giới hạn content-block và boundary commit.
#[test]
fn native_staged_catalog_payload_is_bounded() {
    let tools = [
        "file_read",
        "code_read",
        "code_search",
        "code_grep",
        "edit_begin",
        "edit_status",
        "edit_diff",
        "edit_file",
        "write_file",
        "delete_file",
        "apply_patch",
    ]
    .map(|name| ReadTool::from_name(name).unwrap());
    let boundary = ToolBoundary::ForgeRust(HostContext::authorized(1, 10, true, &tools).unwrap());
    let definitions = tools
        .into_iter()
        .map(|tool| (tool, json!({"type":"object"})))
        .collect();
    let input = MessagesRequest::prompt("host request", definitions).unwrap();
    let encoded = input.encode("fixture", 128, &boundary).unwrap();
    let value: Value = serde_json::from_slice(&encoded).unwrap();
    assert_eq!(value["tools"].as_array().unwrap().len(), 11);
    assert!(
        !value["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["name"] == "edit_commit")
    );
    assert!(
        input
            .encode("fixture", 128, &ToolBoundary::DirectTextOnly)
            .is_err()
    );
}
