//! Persistent MCP restart/reconciliation checks over the real database state.
//! Kiểm tra restart/reconciliation MCP persistent trên database thật.

#[path = "support/mcp_http.rs"]
mod support;

use axum::http::{Method, StatusCode};
use serde_json::json;
use support::{Fixture, Http};
use uuid::Uuid;

/// Rebuild a fresh application state from the same durable registry and preserve revision.
/// Dựng AppState mới từ registry bền vững và giữ nguyên revision.
#[tokio::test]
async fn restart_reconciles_persistent_registry() {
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
    let response = http.json(Method::POST, "/api/mcp/admin/tools", Some(&token), json!({"name":"skills_discover_preview","version":"1","expected_revision":current,"mutation_id":Uuid::new_v4().to_string(),"reason_code":"maintenance"})).await;
    assert_eq!(response.0, StatusCode::OK);
    let mut revision = response.1["receipt"]["revision"].as_u64().unwrap();
    for step in ["publish", "enable"] {
        let response = http.json(Method::POST, &format!("/api/mcp/admin/tools/skills_discover_preview/1/{step}"), Some(&token),
            json!({"expected_revision":revision,"mutation_id":Uuid::new_v4(),"reason_code":"release"})).await;
        assert_eq!(response.0, StatusCode::OK, "{response:?}");
        revision += 1;
        assert_eq!(response.1["receipt"]["revision"], revision);
    }
    drop(http);
    let fresh = forgerust::app_state::AppState::new(
        fixture.state.db.clone(),
        fixture.settings.auth.clone(),
    );
    fresh
        .mcp_http
        .initialize_persistent(&fresh.db)
        .await
        .unwrap();
    let restarted = Http::serve(fresh).await;
    assert_eq!(
        restarted
            .json(Method::GET, "/readyz", None, serde_json::Value::Null)
            .await
            .0,
        StatusCode::OK
    );
    let tools = restarted
        .json(
            Method::GET,
            "/api/mcp/admin/tools",
            Some(&token),
            serde_json::Value::Null,
        )
        .await;
    assert_eq!(tools.1["revision"], revision);
    assert!(
        tools.1["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["name"] == "skills_discover_preview" && tool["status"] == "enabled")
    );
    let session = restarted.open(&token, None).await;
    assert_eq!(restarted.init(&token, &session).await, revision);
    let listed = restarted
        .rpc(&token, &session, "tools/list", json!({}))
        .await;
    assert!(
        listed.1["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["name"] == "skills_discover_preview")
    );
    sqlx::query("UPDATE mcp_tools SET handler='unknown' WHERE name='skills_discover_preview'")
        .execute(&fixture.state.db)
        .await
        .unwrap();
    assert_eq!(
        restarted
            .json(Method::GET, "/readyz", None, serde_json::Value::Null)
            .await
            .0,
        StatusCode::SERVICE_UNAVAILABLE
    );
    drop(restarted);
    fixture.cleanup().await;
}
