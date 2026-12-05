//! Versioned admin audit export and backup metadata boundary tests.
//! Kiểm thử boundary export audit versioned và metadata backup admin.

#[path = "support/mcp_http.rs"]
mod support;

use axum::http::{Method, StatusCode};
use serde_json::Value;
use support::{Fixture, Http};

/// Enforce v1 compatibility, bounded redacted export, and metadata-only backup.
/// Bắt compatibility v1, export đã lọc có giới hạn và backup chỉ metadata.
#[tokio::test]
async fn admin_v1_export_and_backup_are_bounded() {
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
    let tools = http
        .json(
            Method::GET,
            "/api/mcp/admin/v1/tools",
            Some(&token),
            Value::Null,
        )
        .await;
    assert_eq!(tools.0, StatusCode::OK);
    let export = http
        .json(
            Method::GET,
            "/api/mcp/admin/audit/export?limit=1000",
            Some(&token),
            Value::Null,
        )
        .await;
    assert_eq!(export.0, StatusCode::OK);
    assert_eq!(export.1["format"], "mcp-audit-v1");
    assert_eq!(export.1["redacted"], true);
    assert!(export.1["items"].as_array().unwrap().len() <= 100);
    let backup = http
        .json(
            Method::GET,
            "/api/mcp/admin/backup",
            Some(&token),
            Value::Null,
        )
        .await;
    assert_eq!(backup.0, StatusCode::OK, "{backup:?}");
    assert!(backup.1["revision"].is_number());
    assert_eq!(backup.1["scope"], "metadata_only");
    assert_eq!(backup.1["physical_backup_owner"], "database_operator");
    assert!(!backup.1.to_string().contains("content"));
    let unsupported = http
        .json(
            Method::GET,
            "/api/mcp/admin/v2/tools",
            Some(&token),
            Value::Null,
        )
        .await;
    assert_eq!(unsupported.0, StatusCode::NOT_FOUND);
    fixture.cleanup().await;
}
