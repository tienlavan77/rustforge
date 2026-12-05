//! Database restore, projection recovery, and rollback compatibility smoke tests.
//! Kiểm thử restore database, phục hồi projection và tương thích rollback.

#[path = "support/mcp_http.rs"]
mod support;

use axum::http::{Method, StatusCode};
use serde_json::json;
use support::{Fixture, Http};
use uuid::Uuid;

/// Restore a full logical dump into a second schema and rebuild HTTP application state.
/// Khôi phục bản dump logic đầy đủ sang schema thứ hai và dựng lại application state HTTP.
#[tokio::test]
async fn database_restore_reconciles_registry_and_audit() {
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
    assert_eq!(
        http.json(
            Method::GET,
            "/api/mcp/admin/audit/verify",
            Some(&token),
            serde_json::Value::Null
        )
        .await
        .0,
        StatusCode::OK
    );
    let (restored_db, restored_schema) = fixture.restore_dump().await;
    forgerust::infrastructure::database::migration::verify_migrations(&restored_db)
        .await
        .unwrap();
    let restored =
        forgerust::app_state::AppState::new(restored_db.clone(), fixture.settings.auth.clone());
    restored
        .mcp_http
        .initialize_persistent(&restored.db)
        .await
        .unwrap();
    let restored_http = Http::serve(restored.clone()).await;
    assert_eq!(
        restored_http
            .json(Method::GET, "/readyz", None, serde_json::Value::Null)
            .await
            .0,
        StatusCode::OK
    );
    let tools = restored_http
        .json(
            Method::GET,
            "/api/mcp/admin/tools",
            Some(&token),
            serde_json::Value::Null,
        )
        .await;
    assert_eq!(tools.0, StatusCode::OK);
    assert!(
        tools.1["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["name"] == "skills_discover_preview")
    );
    assert_eq!(
        restored_http
            .json(
                Method::GET,
                "/api/mcp/admin/audit/verify",
                Some(&token),
                serde_json::Value::Null
            )
            .await
            .0,
        StatusCode::OK
    );
    fixture.drop_restore(restored_db, &restored_schema).await;
    drop(restored_http);
    drop(http);
    fixture.cleanup().await;
}

/// Refuse a future schema at the same startup boundary used by the server binary.
/// Từ chối schema tương lai tại đúng cổng khởi động của chương trình server.
#[tokio::test]
async fn rollback_compatibility_fails_closed_on_incompatible_schema() {
    let fixture = Fixture::isolated().await;
    fixture
        .state
        .mcp_http
        .initialize_persistent(&fixture.state.db)
        .await
        .unwrap();
    sqlx::query("INSERT INTO _sqlx_migrations(version,description,checksum,installed_on,success,execution_time) VALUES (99999999999999,'future incompatible schema',X'00',CURRENT_TIMESTAMP(6),1,0)").execute(&fixture.state.db).await.unwrap();
    let error = tokio::time::timeout(
        support::DEADLINE,
        forgerust::bootstrap::startup::run_server(fixture.settings.clone(), fixture.state.clone()),
    )
    .await
    .expect("incompatible schema must not start serving")
    .unwrap_err();
    assert_eq!(error.to_string(), "schema_incompatible");
    fixture.cleanup().await;
}
