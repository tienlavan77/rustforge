//! HTTP draining behavior for new work and readiness reporting.
//! Kiểm tra HTTP drain đối với công việc mới và readiness.

#[path = "support/mcp_http.rs"]
mod support;

use axum::http::{Method, StatusCode};
use serde_json::json;
use support::{Fixture, Http, SESSIONS};

/// Reject new MCP sessions and report draining readiness after shutdown begins.
/// Từ chối session MCP mới và báo readiness draining sau khi shutdown bắt đầu.
#[tokio::test]
async fn http_graceful_shutdown_drains_new_work() {
    let mut fixture = Fixture::new().await;
    let user = fixture.user(false).await;
    let token = fixture.token(user, false);
    let http = Http::serve(fixture.state.clone()).await;
    fixture.state.mcp_http.begin_draining();
    let rejected = http
        .json(Method::POST, SESSIONS, Some(&token), json!({}))
        .await;
    assert_eq!(rejected.0, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(rejected.1["error"], "server_draining");
    let ready = http
        .json(Method::GET, "/readyz", None, serde_json::Value::Null)
        .await;
    assert_eq!(ready.0, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(ready.1["status"], "draining");
    fixture.cleanup().await;
}
