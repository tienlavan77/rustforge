//! Offline contract tests for profile routing and OpenAI Responses chat.
//! Test contract offline cho routing profile và chat OpenAI Responses.

use super::*;
use axum::{
    Router,
    body::Body,
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::post,
};
use chrono::Utc;
use std::sync::{Arc, Mutex};

/// Construct a synthetic persisted profile without touching any database.
/// Tạo profile tổng hợp đã lưu giả lập, không truy cập database.
fn profile(endpoint: &str) -> AgentProfileRecord {
    let now = Utc::now().naive_utc();
    AgentProfileRecord {
        id: 1,
        name: "OpenAI coder".into(),
        enabled: true,
        provider: "openai".into(),
        gateway: endpoint.into(),
        model: "fixture-model".into(),
        effort: Some("high".into()),
        secret_ref: "synthetic-key".into(),
        version: 1,
        created_at: now,
        updated_at: now,
    }
}

/// Construct a synthetic Anthropic profile for loopback Messages transport tests.
/// Tạo profile Anthropic tổng hợp cho kiểm thử transport Messages loopback.
fn anthropic_profile(endpoint: &str) -> AgentProfileRecord {
    let mut value = profile(endpoint);
    value.provider = "anthropic".into();
    value.gateway = format!("{endpoint}/v1/messages");
    value
}

/// Verify endpoint-selected protocols independently from provider/model display names.
/// Kiểm tra giao thức chọn theo endpoint độc lập tên hiển thị provider/model.
#[test]
fn chat_profile_protocol_selection() {
    let mut snapshot = profile("https://gateway.invalid");
    assert!(matches!(
        ChatTransport::from_profile(&snapshot),
        Ok(ChatTransport::OpenAi(_))
    ));
    snapshot.gateway = "https://gateway.invalid/v1/messages".into();
    snapshot.provider = "anthropic".into();
    assert!(matches!(
        ChatTransport::from_profile(&snapshot),
        Ok(ChatTransport::Anthropic(_))
    ));
    snapshot.provider = "openai".into();
    for endpoint in [
        "http://gateway.invalid/v1/responses",
        "https://user:password@gateway.invalid/v1/responses",
        "https://gateway.invalid/v1/responses?key=secret",
        "https://gateway.invalid/v1/responses#fragment",
        "https://gateway.invalid/v1/chat/completions",
    ] {
        snapshot.gateway = endpoint.into();
        assert!(
            ChatTransport::from_profile(&snapshot).is_err(),
            "{endpoint}"
        );
    }
    snapshot.gateway = "https://gateway.invalid/v1/responses".into();
    snapshot.effort = Some("max".into());
    assert!(ChatTransport::from_profile(&snapshot).is_err());
    snapshot.effort = None;
    snapshot.secret_ref = "bad\nkey".into();
    assert!(ChatTransport::from_profile(&snapshot).is_err());
}

/// Verify ordered text/refusal extraction and reject failed, partial or malformed output.
/// Kiểm tra trích text/refusal đúng thứ tự và từ chối output lỗi, thiếu hoặc sai định dạng.
#[test]
fn chat_responses_output_contract() {
    let good = json!({"object":"response","status":"completed","error":null,"output":[
        {"type":"reasoning","summary":[]},
        {"type":"message","role":"assistant","content":[
            {"type":"output_text","text":"hello "},{"type":"output_text","text":"again"}
        ]}
    ]});
    assert_eq!(response_text(&good).unwrap(), "hello again");
    let refusal = json!({"object":"response","status":"completed","output":[
        {"type":"message","role":"assistant","content":[{"type":"refusal","refusal":"Cannot comply."}]}
    ]});
    assert_eq!(response_text(&refusal).unwrap(), "Cannot comply.");
    for bad in [
        json!({"output_text":"SDK shortcut only"}),
        json!({"object":"response","status":"completed","output":[]}),
        json!({"object":"response","status":"completed","error":{"message":"secret"},"output":[]}),
        json!({"object":"response","status":"completed","output":[
            {"type":"message","role":"assistant","content":[{"type":"output_text","text":42}]}
        ]}),
    ] {
        assert!(response_text(&bad).is_err());
    }
    for status in ["incomplete", "failed", "in_progress", "cancelled"] {
        let mut bad = good.clone();
        bad["status"] = json!(status);
        assert!(response_text(&bad).is_err());
    }
}

/// Exercise real HTTP serialization, auth, full history, bounds and redacted failure handling.
/// Kiểm tra HTTP thật cho serialize, auth, lịch sử đầy đủ, giới hạn và xử lý lỗi đã lọc.
#[tokio::test]
async fn chat_openai_http_contract() {
    for (status, response_body, expected) in [
        (StatusCode::OK, json!({"object":"response","status":"completed","output":[
            {"type":"message","role":"assistant","content":[{"type":"output_text","text":"hello again"}]}
        ]}).to_string(), Some("hello again")),
        (StatusCode::UNAUTHORIZED, "secret upstream error".into(), None),
        (StatusCode::TOO_MANY_REQUESTS, "quota".into(), None),
        (StatusCode::BAD_GATEWAY, "gateway failed".into(), None),
        (StatusCode::TEMPORARY_REDIRECT, "redirect".into(), None),
        (StatusCode::OK, "not json".into(), None),
        (StatusCode::OK, "x".repeat(1_048_577), None),
    ] {
        let captured = Arc::new(Mutex::new(None));
        let sink = captured.clone();
        let app = Router::new().route("/v1/responses", post(
            move |headers: HeaderMap, axum::Json(body): axum::Json<Value>| {
                let sink = sink.clone();
                let response_body = response_body.clone();
                async move {
                    *sink.lock().unwrap() = Some((headers, body));
                    Response::builder().status(status)
                        .header("content-type", "application/json")
                        .header("location", "http://127.0.0.1:1/should-not-follow")
                        .body(Body::from(response_body)).unwrap()
                }
            }
        ));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let mut transport = ChatTransport::from_profile(&profile("https://gateway.invalid/v1/responses")).unwrap();
        let ChatTransport::OpenAi(openai) = &mut transport else { panic!("wrong protocol") };
        // Loopback override exists only inside this private test module.
        // Override loopback chỉ tồn tại trong module test private này.
        openai.endpoint = Url::parse(&format!("http://{address}/v1/responses")).unwrap();
        let history = [("user","first"),("assistant","previous reply"),("user","second")]
            .into_iter().map(|(role, content)| ChatMessage {role:role.into(),content:content.into()})
            .collect::<Vec<_>>();
        let result = tokio::time::timeout(std::time::Duration::from_secs(5), transport.send(&history)).await.unwrap();
        if let Some(expected) = expected {
            assert_eq!(result.unwrap(), expected);
        } else {
            assert!(matches!(result, Err(AppError::BadGateway)));
        }
        let (headers, body) = captured.lock().unwrap().take().unwrap();
        assert_eq!(headers["authorization"], "Bearer synthetic-key");
        assert!(!headers.contains_key("x-api-key"));
        assert!(!headers.contains_key("anthropic-version"));
        assert_eq!(body["model"], "fixture-model");
        assert_eq!(body["input"], serde_json::to_value(&history).unwrap());
        assert_eq!(body["reasoning"]["effort"], "high");
        assert_eq!(body["stream"], false);
        assert_eq!(body["store"], false);
        assert_eq!(body["max_output_tokens"], 4096);
        for field in ["messages", "tools", "tool_choice", "project_id", "output_config"] {
            assert!(body.get(field).is_none(), "{field}");
        }
        server.abort();
        let _ = server.await;
    }
}

/// Extract exact OpenAI Responses usage through the production round transport.
/// Trích đúng usage OpenAI Responses qua transport round production.
#[tokio::test]
async fn observed_round_extracts_openai_usage() {
    let app = Router::new().route(
        "/v1/responses",
        post(|| async {
            axum::Json(json!({
                "object": "response",
                "status": "completed",
                "id": "resp_fixture",
                "usage": {
                    "input_tokens": 41,
                    "output_tokens": 9,
                    "input_tokens_details": {"cached_tokens": 17}
                },
                "output": []
            }))
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let transport = ChatTransport::from_profile(&profile("https://gateway.invalid/v1/responses"))
        .unwrap()
        .test_endpoint(address);
    let (_, usage) = transport
        .observed_round(&json!([]), &json!([]), 4)
        .await
        .unwrap();
    assert_eq!(usage.input_tokens, Some(41));
    assert_eq!(usage.output_tokens, Some(9));
    assert_eq!(usage.cache_read_tokens, Some(17));
    assert_eq!(usage.cache_write_tokens, None);
    assert_eq!(usage.rounds, 1);
    assert_eq!(usage.round_usage[0].round, 4);
    server.abort();
    let _ = server.await;
}

/// Extract Anthropic's separate cache read/write counters through Messages transport.
/// Trích các bộ đếm cache read/write tách riêng của Anthropic qua transport Messages.
#[tokio::test]
async fn observed_round_extracts_anthropic_usage() {
    let app = Router::new().route(
        "/v1/messages",
        post(|| async {
            axum::Json(json!({
                "id": "msg_fixture",
                "type": "message",
                "role": "assistant",
                "content": [{"type": "text", "text": "ok"}],
                "stop_reason": "end_turn",
                "usage": {
                    "input_tokens": 13,
                    "output_tokens": 5,
                    "cache_read_input_tokens": 29,
                    "cache_creation_input_tokens": 7
                }
            }))
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let transport = ChatTransport::from_profile(&anthropic_profile("https://gateway.invalid"))
        .unwrap()
        .test_endpoint(address);
    let (_, usage) = transport
        .observed_round(&json!([]), &json!([]), 2)
        .await
        .unwrap();
    assert_eq!(usage.input_tokens, Some(49));
    assert_eq!(usage.output_tokens, Some(5));
    assert_eq!(usage.cache_read_tokens, Some(29));
    assert_eq!(usage.cache_write_tokens, Some(7));
    assert_eq!(usage.rounds, 1);
    assert_eq!(usage.round_usage[0].round, 2);
    server.abort();
    let _ = server.await;
}
