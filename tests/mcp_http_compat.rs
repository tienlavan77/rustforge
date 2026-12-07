//! Protocol-level Streamable HTTP compatibility smoke for MCP clients.
//! Smoke tương thích Streamable HTTP theo giao thức cho MCP client.

#[path = "support/mcp_http.rs"]
mod support;

use axum::http::StatusCode;
use serde_json::json;
use support::{Fixture, Http};

/// Verify HTTP exposes only the supported skill tools; code search remains stdio/project scoped.
/// Kiểm tra HTTP chỉ expose skill tools; code search vẫn giới hạn stdio/project.
#[tokio::test]
async fn protocol_method_parity_with_stdio() {
    let mut fixture = Fixture::new().await;
    let user = fixture.user(true).await;
    let token = fixture.token(user, false);
    let http = Http::serve(fixture.state.clone()).await;
    let id = http.open(&token, None).await;
    let revision = http.init(&token, &id).await;
    assert!(revision >= 1);
    assert_eq!(
        http.rpc(&token, &id, "initialized", json!({})).await.0,
        StatusCode::OK
    );
    assert_eq!(
        http.rpc(&token, &id, "ping", json!({})).await.1["result"],
        json!({})
    );
    let list = http.rpc(&token, &id, "tools/list", json!({})).await.1;
    let names: Vec<_> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["skills_discover", "skills_load", "skills_discover_and_load"]
    );
    assert!(!names.contains(&"code_search"));
    let discover = http
        .tool(
            &token,
            &id,
            "skills_discover",
            json!({"query":"rust","limit":5}),
        )
        .await;
    assert_eq!(discover.0, StatusCode::OK);
    let load = http.tool(&token, &id, "skills_load", json!({"skill_id":1,"scope":"global","expected_checksum":"0".repeat(64),"expected_revision":null,"include_references":false,"reference_limit":0})).await;
    assert!(load.1.get("error").is_some());
    assert_eq!(
        http.rpc(&token, &id, "unknown/method", json!({})).await.1["error"]["message"],
        "method_not_found"
    );
    assert_eq!(
        http.json(
            axum::http::Method::DELETE,
            &support::path(&id, ""),
            Some(&token),
            serde_json::Value::Null
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    fixture.cleanup().await;
}
