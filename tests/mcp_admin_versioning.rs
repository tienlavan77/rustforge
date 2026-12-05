//! Admin v1 compatibility and unsupported-version runtime checks.
//! Kiểm tra runtime compatibility admin v1 và version không hỗ trợ.

#[path = "support/mcp_http.rs"]
mod support;

use axum::http::{Method, StatusCode};
use serde_json::Value;
use support::{Fixture, Http};

/// Preserve v1 list/audit/metrics/reconcile/backup response envelopes.
/// Giữ envelope response v1 cho list/audit/metrics/reconcile/backup.
#[tokio::test]
async fn admin_v1_routes_are_compatible_and_bounded() {
    let mut fixture = Fixture::isolated().await;
    let admin = fixture.user(true).await;
    let token = fixture.token(admin, false);
    fixture
        .state
        .mcp_http
        .initialize_persistent(&fixture.state.db)
        .await
        .unwrap();
    let http = Http::serve(fixture.state.clone()).await;
    for path in [
        "/api/mcp/admin/v1/tools",
        "/api/mcp/admin/v1/audit",
        "/api/mcp/admin/v1/metrics",
        "/api/mcp/admin/v1/reconcile",
        "/api/mcp/admin/v1/backup",
        "/api/mcp/admin/v1/audit/verify",
    ] {
        let response = http
            .json(Method::GET, path, Some(&token), Value::Null)
            .await;
        assert_eq!(response.0, StatusCode::OK, "{path}: {response:?}");
        assert!(!response.1.to_string().contains("Authorization"));
    }
    assert_eq!(
        http.json(
            Method::GET,
            "/api/mcp/admin/v2/tools",
            Some(&token),
            Value::Null
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    fixture.cleanup().await;
}
