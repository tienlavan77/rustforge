//! Production JWT, database role, and HTTP session ownership acceptance.
//! Nghiệm thu JWT production, role database và quyền sở hữu phiên HTTP.

#[path = "support/mcp_http.rs"]
mod support;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use support::{Fixture, Http, SESSIONS, path};
use uuid::Uuid;

/// Verify rejected credentials, rechecked roles and ownership on every session operation.
/// Kiểm tra credential bị từ chối, role được kiểm tra lại và chủ phiên trên mọi thao tác.
#[tokio::test]
async fn http_auth_boundary() {
    let mut fixture = Fixture::new().await;
    let owner = fixture.user(true).await;
    let outsider = fixture.user(true).await;
    let non_admin = fixture.user(false).await;
    let token = fixture.token(owner, false);
    let expired = fixture.token(owner, true);
    let other = fixture.token(outsider, false);
    let regular = fixture.token(non_admin, false);
    let root = std::env::temp_dir().join(format!("mcp-auth-{}", Uuid::new_v4()));
    let project = fixture.project(&root).await;
    let http = Http::serve(fixture.state.clone()).await;
    for credential in [None, Some("malformed-credential"), Some(expired.as_str())] {
        let (status, response) = http
            .json(Method::POST, SESSIONS, credential, json!({}))
            .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(response, Value::Null);
    }
    let denied = http
        .json(
            Method::POST,
            SESSIONS,
            Some(&regular),
            json!({"project_id":project}),
        )
        .await;
    assert_eq!(denied.0, StatusCode::FORBIDDEN);
    assert_eq!(denied.1["error"], "project_forbidden");
    let global = http.open(&regular, None).await;
    http.init(&regular, &global).await;
    let id = http.open(&token, Some(project)).await;
    http.init(&token, &id).await;
    for (method, suffix, body) in [
        (Method::POST, "/messages", support::rpc("ping", json!({}))),
        (Method::GET, "/events", Value::Null),
        (Method::DELETE, "", Value::Null),
    ] {
        let (status, response) = http
            .json(method, &path(&id, suffix), Some(&other), body)
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(response["error"], "session_forbidden");
    }
    assert_eq!(
        http.rpc(&token, &id, "ping", json!({})).await.1["result"],
        json!({})
    );
    sqlx::query("DELETE FROM user_roles WHERE user_id=?")
        .bind(owner)
        .execute(&fixture.state.db)
        .await
        .unwrap();
    let denied = http.rpc(&token, &id, "ping", json!({})).await;
    assert_eq!(denied.0, StatusCode::FORBIDDEN);
    assert_eq!(denied.1["error"], "project_forbidden");
    fixture
        .state
        .files
        .remove_project_root(project)
        .await
        .unwrap();
    fixture.cleanup().await;
}
