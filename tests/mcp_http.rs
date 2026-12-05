//! Runtime smoke coverage for the MCP-adjacent health aliases.
//! Kiểm thử runtime cho các alias health đi kèm MCP.

#[path = "support/mcp_http.rs"]
mod support;

use axum::http::{Method, StatusCode};
use serde_json::Value;
use support::{Fixture, Http};

/// Verify public liveness and actual database readiness through the production router.
/// Kiểm tra liveness public và readiness database thật qua router production.
#[tokio::test]
async fn http_healthz_readyz() {
    let fixture = Fixture::new().await;
    let http = Http::serve(fixture.state.clone()).await;
    for (alias, canonical) in [
        ("/healthz", "/api/health/live"),
        ("/readyz", "/api/health/ready"),
    ] {
        let actual = http.json(Method::GET, alias, None, Value::Null).await;
        let expected = http.json(Method::GET, canonical, None, Value::Null).await;
        assert_eq!(actual.0, StatusCode::OK);
        assert!(actual.1.is_object());
        assert_eq!(actual, expected);
    }
    fixture.cleanup().await;
}
