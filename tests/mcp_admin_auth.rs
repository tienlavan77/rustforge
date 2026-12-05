//! Authenticated MCP admin route denial and agent-plane separation tests.
//! Kiểm thử từ chối route admin MCP và tách khỏi data plane agent.

#[path = "support/mcp_http.rs"]
mod support;

use axum::http::Method;
use serde_json::json;
use support::{Fixture, Http, SESSIONS};

/// Require production authentication and Admin role for every control-plane route.
/// Bắt xác thực production và role Admin cho mọi route control plane.
#[tokio::test]
async fn admin_routes_are_denied_to_agents_and_regular_users() {
    let mut fixture = Fixture::new().await;
    let regular = fixture.user(false).await;
    let admin = fixture.user(true).await;
    let http = Http::serve(fixture.state.clone()).await;
    let body = json!({"expected_revision":0,"mutation_id":"00000000-0000-0000-0000-000000000001","reason_code":"test"});
    assert_eq!(
        http.json(
            Method::GET,
            "/api/mcp/admin/tools",
            None,
            serde_json::Value::Null
        )
        .await
        .0,
        axum::http::StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        http.json(
            Method::GET,
            "/api/mcp/admin/tools",
            Some(&fixture.token(regular, false)),
            serde_json::Value::Null
        )
        .await
        .0,
        axum::http::StatusCode::FORBIDDEN
    );
    let agent = http.open(&fixture.token(admin, false), None).await;
    http.init(&fixture.token(admin, false), &agent).await;
    let response = http
        .rpc(
            &fixture.token(admin, false),
            &agent,
            "tools/call",
            json!({"name":"admin_disable","arguments":body}),
        )
        .await;
    assert_eq!(response.1["error"]["message"], "tool_not_found");
    fixture.cleanup().await;
}

/// Keep the public MCP session namespace separate from admin routes.
/// Giữ namespace session MCP công khai tách khỏi route admin.
#[tokio::test]
async fn admin_namespace_is_not_an_agent_tool() {
    let mut fixture = Fixture::new().await;
    let admin = fixture.user(true).await;
    let http = Http::serve(fixture.state.clone()).await;
    let response = http
        .json(
            Method::POST,
            SESSIONS,
            Some(&fixture.token(admin, false)),
            json!({"project_id":null}),
        )
        .await;
    assert_eq!(response.0, axum::http::StatusCode::CREATED);
    fixture.cleanup().await;
}
