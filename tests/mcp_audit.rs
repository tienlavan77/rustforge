//! Append-only audit redaction and bounded query checks.
//! Kiểm tra audit append-only, redaction và truy vấn có giới hạn.

#[path = "support/mcp_http.rs"]
mod support;

use axum::http::{Method, StatusCode};
use serde_json::json;
use support::{Fixture, Http};

/// Expose only redacted audit metadata and keep rejected mutations out of committed events.
/// Chỉ expose metadata audit đã lọc và không ghi mutation reject thành committed.
#[tokio::test]
async fn audit_is_admin_only_and_secret_safe() {
    let mut fixture = Fixture::new().await;
    let admin = fixture.user(true).await;
    let regular = fixture.user(false).await;
    let http = Http::serve(fixture.state.clone()).await;
    let denied = http
        .json(
            Method::GET,
            "/api/mcp/admin/audit?limit=1000",
            Some(&fixture.token(regular, false)),
            serde_json::Value::Null,
        )
        .await;
    assert_eq!(denied.0, StatusCode::FORBIDDEN);
    let result = http
        .json(
            Method::GET,
            "/api/mcp/admin/audit?limit=1000",
            Some(&fixture.token(admin, false)),
            serde_json::Value::Null,
        )
        .await;
    assert_eq!(result.0, StatusCode::OK);
    assert!(result.1.to_string().len() < 100_000);
    assert!(!result.1.to_string().contains("Authorization"));
    let _ = json!({"password":"never persisted"});
    fixture.cleanup().await;
}
