//! Persistent MCP admin lifecycle, optimistic revision and live projection tests.
//! Kiểm thử lifecycle admin MCP persistent, revision optimistic và projection live.

#[path = "support/mcp_http.rs"]
mod support;

use axum::http::{Method, StatusCode};
use serde_json::json;
use support::{Fixture, Http};
use uuid::Uuid;

/// Commit a lifecycle mutation with expected revision and reject a stale retry.
/// Commit mutation lifecycle với revision kỳ vọng và từ chối retry stale.
#[tokio::test]
async fn admin_mutation_is_persistent_and_revision_guarded() {
    let mut fixture = Fixture::isolated().await;
    fixture
        .state
        .mcp_http
        .initialize_persistent(&fixture.state.db)
        .await
        .unwrap();
    let admin = fixture.user(true).await;
    let token = fixture.token(admin, false);
    let http = Http::serve(fixture.state.clone()).await;
    let current = http
        .json(
            Method::GET,
            "/api/mcp/admin/tools",
            Some(&token),
            serde_json::Value::Null,
        )
        .await
        .1["revision"]
        .as_u64()
        .unwrap();
    let mutation_id = Uuid::new_v4().to_string();
    let body = json!({"name":"skills_discover_preview","version":"1","expected_revision":current,"mutation_id":mutation_id,"reason_code":"maintenance"});
    let response = http
        .json(Method::POST, "/api/mcp/admin/tools", Some(&token), body)
        .await;
    assert_eq!(response.0, StatusCode::OK, "{response:?}");
    assert_eq!(response.1["outcome"], "committed");
    assert!(response.1["receipt"]["revision"].as_u64().unwrap() >= 1);
    let stale = http.json(Method::POST, "/api/mcp/admin/tools/skills_discover/1/enable", Some(&token), json!({"expected_revision":current,"mutation_id":Uuid::new_v4().to_string(),"reason_code":"maintenance"})).await;
    assert_eq!(stale.0, StatusCode::CONFLICT);
    let audit = http
        .json(
            Method::GET,
            "/api/mcp/admin/audit?limit=10",
            Some(&token),
            serde_json::Value::Null,
        )
        .await;
    assert_eq!(audit.0, StatusCode::OK);
    assert!(
        audit
            .1
            .as_array()
            .unwrap()
            .iter()
            .any(|event| event["outcome"] == "committed")
    );
    fixture.cleanup().await;
}
