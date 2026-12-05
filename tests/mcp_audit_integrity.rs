//! Audit-chain tamper detection and read-only verification over MariaDB.
//! Kiểm tra phát hiện sửa audit và verify chỉ đọc trên MariaDB.

#[path = "support/mcp_http.rs"]
mod support;

use axum::http::{Method, StatusCode};
use serde_json::Value;
use support::{Fixture, Http};

/// Detect a changed audit outcome through the production verification endpoint.
/// Phát hiện outcome audit bị sửa qua endpoint verify production.
#[tokio::test]
async fn audit_integrity_detects_tamper() {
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
    let current = http
        .json(
            Method::GET,
            "/api/mcp/admin/tools",
            Some(&token),
            Value::Null,
        )
        .await
        .1["revision"]
        .as_u64()
        .unwrap();
    let seed = http.json(Method::POST, "/api/mcp/admin/tools", Some(&token), serde_json::json!({"name":"skills_discover_preview","version":"1","expected_revision":current,"mutation_id":uuid::Uuid::new_v4(),"reason_code":"maintenance"})).await;
    assert_eq!(seed.0, StatusCode::OK, "{seed:?}");
    let verified = http
        .json(
            Method::GET,
            "/api/mcp/admin/audit/verify",
            Some(&token),
            Value::Null,
        )
        .await;
    assert_eq!(verified.0, StatusCode::OK);
    sqlx::query("UPDATE mcp_audit_events SET outcome='tampered' LIMIT 1")
        .execute(&fixture.state.db)
        .await
        .unwrap();
    let corrupted = http
        .json(
            Method::GET,
            "/api/mcp/admin/audit/verify",
            Some(&token),
            Value::Null,
        )
        .await;
    assert_eq!(corrupted.0, StatusCode::SERVICE_UNAVAILABLE);
    fixture.cleanup().await;
}
