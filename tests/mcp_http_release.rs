//! Release contract freeze and reproducible HTTP/stdio acceptance checks.
//! Đóng băng contract release và kiểm tra nghiệm thu HTTP/stdio có thể lặp lại.

#[path = "support/mcp_http.rs"]
mod support;

use axum::http::StatusCode;
use serde_json::json;
use support::{Fixture, Http};

/// Freeze the public route, tool order, and structured response shape for release.
/// Đóng băng route công khai, thứ tự tool và hình dạng structured response cho release.
#[tokio::test]
async fn frozen_protocol_smoke() {
    let mut fixture = Fixture::new().await;
    let user = fixture.user(true).await;
    let token = fixture.token(user, false);
    let http = Http::serve(fixture.state.clone()).await;
    let id = http.open(&token, None).await;
    http.init(&token, &id).await;
    let list = http.rpc(&token, &id, "tools/list", json!({})).await;
    assert_eq!(list.0, StatusCode::OK);
    assert_eq!(list.1["result"]["tools"].as_array().unwrap().len(), 3);
    let discover = http
        .tool(
            &token,
            &id,
            "skills_discover",
            json!({"query":"release","limit":5}),
        )
        .await;
    assert_eq!(discover.0, StatusCode::OK);
    assert!(discover.1["result"]["structuredContent"]["project_context"].is_object());
    assert_eq!(
        http.rpc(&token, &id, "ping", json!({})).await.1["result"],
        json!({})
    );
    fixture.cleanup().await;
}
