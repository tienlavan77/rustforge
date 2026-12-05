//! Soft-archive retention policy and append-only evidence tests.
//! Kiểm thử policy soft-archive retention và bằng chứng append-only.

#[path = "support/mcp_http.rs"]
mod support;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use support::{Fixture, Http};
use uuid::Uuid;

/// Require explicit confirmation and preserve archived rows outside normal export.
/// Bắt xác nhận rõ ràng và giữ row archived ngoài export bình thường.
#[tokio::test]
async fn audit_archive_is_soft_and_admin_protected() {
    let mut fixture = Fixture::isolated().await;
    let admin = fixture.user(true).await;
    let regular = fixture.user(false).await;
    let token = fixture.token(admin, false);
    let regular_token = fixture.token(regular, false);
    fixture
        .state
        .mcp_http
        .initialize_persistent(&fixture.state.db)
        .await
        .unwrap();
    let http = Http::serve(fixture.state.clone()).await;
    let no_confirm = http
        .json(
            Method::POST,
            "/api/mcp/admin/v1/audit/archive?before=999999&confirm=false",
            Some(&token),
            Value::Null,
        )
        .await;
    assert_eq!(no_confirm.0, StatusCode::FORBIDDEN);
    let denied = http
        .json(
            Method::POST,
            "/api/mcp/admin/v1/audit/archive?before=999999&confirm=true",
            Some(&regular_token),
            Value::Null,
        )
        .await;
    assert_eq!(denied.0, StatusCode::FORBIDDEN);
    let mutation = http.json(Method::POST, "/api/mcp/admin/v1/tools", Some(&token), json!({"name":"skills_discover_preview","version":"1","expected_revision":1,"mutation_id":Uuid::new_v4(),"reason_code":"maintenance"})).await;
    assert_eq!(mutation.0, StatusCode::OK, "{mutation:?}");
    let recent = http
        .json(
            Method::POST,
            "/api/mcp/admin/v1/audit/archive?before=999999&confirm=true",
            Some(&token),
            Value::Null,
        )
        .await;
    assert_eq!(recent.1["archived"], 0);
    sqlx::query("UPDATE mcp_audit_events SET created_at=CURRENT_TIMESTAMP(6) - INTERVAL 31 DAY")
        .execute(&fixture.state.db)
        .await
        .unwrap();
    let archived = http
        .json(
            Method::POST,
            "/api/mcp/admin/v1/audit/archive?before=999999&confirm=true",
            Some(&token),
            Value::Null,
        )
        .await;
    assert_eq!(archived.0, StatusCode::OK);
    assert_eq!(archived.1["archived"], 1);
    assert_eq!(archived.1["deletion"], "not_performed");
    let export = http
        .json(
            Method::GET,
            "/api/mcp/admin/v1/audit/export",
            Some(&token),
            Value::Null,
        )
        .await;
    assert_eq!(export.1["items"], json!([]));
    let verified = http
        .json(
            Method::GET,
            "/api/mcp/admin/v1/audit/verify",
            Some(&token),
            Value::Null,
        )
        .await;
    assert_eq!(verified.1["events"], 1);
    fixture.cleanup().await;
}

/// Refuse retention changes when the audit chain is corrupt.
/// Từ chối thay đổi retention khi chuỗi audit bị hỏng.
#[tokio::test]
async fn audit_archive_fails_closed_on_tamper() {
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
    let mutation = http.json(Method::POST, "/api/mcp/admin/tools", Some(&token), json!({"name":"skills_discover_preview","version":"1","expected_revision":current,"mutation_id":Uuid::new_v4(),"reason_code":"maintenance"})).await;
    assert_eq!(mutation.0, StatusCode::OK);
    sqlx::query("UPDATE mcp_audit_events SET event_digest=REPEAT('0',64) WHERE event_id=(SELECT MAX(event_id) FROM (SELECT event_id FROM mcp_audit_events) AS latest)").execute(&fixture.state.db).await.unwrap();
    let response = http
        .json(
            Method::POST,
            "/api/mcp/admin/v1/audit/archive?before=999999&confirm=true",
            Some(&token),
            serde_json::Value::Null,
        )
        .await;
    assert_eq!(response.0, StatusCode::SERVICE_UNAVAILABLE);
    let ready = http.json(Method::GET, "/readyz", None, Value::Null).await;
    assert_eq!(ready.0, StatusCode::SERVICE_UNAVAILABLE);
    let error =
        forgerust::bootstrap::startup::run_server(fixture.settings.clone(), fixture.state.clone())
            .await
            .unwrap_err();
    assert_eq!(error.to_string(), "registry_unavailable");
    fixture.cleanup().await;
}
