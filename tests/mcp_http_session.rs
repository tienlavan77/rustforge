//! HTTP session lifecycle, stale snapshots, refresh and reconnect acceptance.
//! Nghiệm thu vòng đời phiên HTTP, snapshot stale, refresh và kết nối lại.

#[path = "support/mcp_http.rs"]
mod support;

use std::time::Duration;

use axum::http::{Method, StatusCode};
use forgerust::modules::mcp::{http::HttpRegistryAction, registry::RegistryActor};
use serde_json::{Value, json};
use support::{DEADLINE, Fixture, Http, path, request};
use uuid::Uuid;

/// Preserve the old HTTP list until explicit refresh, then expose real lifecycle status.
/// Giữ danh sách HTTP cũ đến khi refresh rõ ràng rồi trả trạng thái vòng đời thật.
#[tokio::test]
async fn http_snapshot_stale_refresh() {
    let mut fixture = Fixture::new().await;
    let user = fixture.user(true).await;
    let token = fixture.token(user, false);
    let root = std::env::temp_dir().join(format!("mcp-snapshot-{}", Uuid::new_v4()));
    let project = fixture.project(&root).await;
    let http = Http::serve(fixture.state.clone()).await;
    let id = http.open(&token, Some(project)).await;
    let revision = http.init(&token, &id).await;
    let (_, before) = http.rpc(&token, &id, "tools/list", json!({})).await;
    assert_eq!(before["result"]["snapshot_revision"], revision);
    assert_eq!(before["result"]["tools"].as_array().unwrap().len(), 3);
    let mut stream = http
        .send(request(
            Method::GET,
            &path(&id, "/events"),
            Some(&token),
            Value::Null,
        ))
        .await;
    let registry = &fixture.state.mcp_http;
    let change = registry
        .mutate_registry(
            RegistryActor::Admin,
            HttpRegistryAction::BeginDrain,
            "skills_discover",
            "1",
        )
        .unwrap();
    assert_eq!(change.new_revision, revision + 1);
    assert_eq!(
        tokio::time::timeout(DEADLINE, stream.event())
            .await
            .unwrap()
            .unwrap()["method"],
        "notifications/tools/list_changed"
    );
    assert_eq!(
        http.rpc(&token, &id, "tools/list", json!({})).await.1,
        before
    );
    let stale = http
        .tool(&token, &id, "skills_discover", json!({"query":"forge"}))
        .await;
    assert_eq!(stale.0, StatusCode::CONFLICT);
    assert_eq!(stale.1["error"]["message"], "tool_snapshot_stale");
    assert_eq!(http.init(&token, &id).await, change.new_revision);
    let (_, updated) = http.rpc(&token, &id, "tools/list", json!({})).await;
    let tools = updated["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 2);
    assert!(tools.iter().all(|tool| tool["name"] != "skills_discover"));
    assert_eq!(
        http.tool(&token, &id, "skills_discover", json!({"query":"forge"}))
            .await
            .1["error"]["message"],
        "tool_draining"
    );
    let change = registry
        .mutate_registry(
            RegistryActor::Admin,
            HttpRegistryAction::Disable,
            "skills_discover",
            "1",
        )
        .unwrap();
    assert_eq!(http.init(&token, &id).await, change.new_revision);
    assert_eq!(
        http.tool(&token, &id, "skills_discover", json!({"query":"forge"}))
            .await
            .1["error"]["message"],
        "tool_disabled"
    );
    assert_eq!(
        http.tool(
            &token,
            &id,
            "skills_discover_and_load",
            json!({"query":"forge","project_id":project + 1})
        )
        .await
        .1["error"]["message"],
        "project_context_mismatch"
    );
    fixture
        .state
        .files
        .remove_project_root(project)
        .await
        .unwrap();
    fixture.cleanup().await;
}

/// Reconnect an owned SSE stream without replay and reject another owner.
/// Kết nối lại SSE của chủ phiên không replay và từ chối chủ khác.
#[tokio::test]
async fn http_no_replay_refresh_required() {
    let mut fixture = Fixture::new().await;
    let owner = fixture.user(false).await;
    let outsider = fixture.user(false).await;
    let token = fixture.token(owner, false);
    let other = fixture.token(outsider, false);
    let http = Http::serve(fixture.state.clone()).await;
    let id = http.open(&token, None).await;
    let original = http.init(&token, &id).await;
    let event_path = path(&id, "/events");
    let mut first = http
        .send(request(Method::GET, &event_path, Some(&token), Value::Null))
        .await;
    fixture
        .state
        .mcp_http
        .mutate_registry(
            RegistryActor::Admin,
            HttpRegistryAction::Disable,
            "skills_discover",
            "1",
        )
        .unwrap();
    assert!(
        tokio::time::timeout(DEADLINE, first.event())
            .await
            .unwrap()
            .is_some()
    );
    drop(first);
    fixture
        .state
        .mcp_http
        .mutate_registry(
            RegistryActor::Admin,
            HttpRegistryAction::Enable,
            "skills_discover",
            "1",
        )
        .unwrap();
    let mut reconnected = tokio::time::timeout(DEADLINE, async {
        loop {
            let mut req = request(Method::GET, &event_path, Some(&token), Value::Null);
            req.headers_mut()
                .insert("Last-Event-ID", "previous".parse().unwrap());
            let stream = http.send(req).await;
            if stream.response.status() == StatusCode::OK {
                break stream;
            }
            assert_eq!(stream.response.status(), StatusCode::TOO_MANY_REQUESTS);
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let refresh = tokio::time::timeout(DEADLINE, reconnected.event())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        refresh,
        json!({"jsonrpc":"2.0","method":"notifications/tools/list_changed","data":"refresh_required"})
    );
    assert!(
        tokio::time::timeout(Duration::from_millis(75), reconnected.event())
            .await
            .is_err()
    );
    assert_eq!(http.init(&token, &id).await, original + 2);
    let query_reconnect = format!("{event_path}?last_event_id=previous");
    assert_eq!(
        http.json(Method::GET, &query_reconnect, Some(&other), Value::Null)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        http.json(Method::DELETE, &path(&id, ""), Some(&token), Value::Null)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        tokio::time::timeout(DEADLINE, reconnected.event())
            .await
            .unwrap(),
        None
    );
    let closed = http
        .json(Method::GET, &query_reconnect, Some(&token), Value::Null)
        .await;
    assert_eq!(closed.0, StatusCode::NOT_FOUND);
    assert_eq!(closed.1["error"], "session_not_found");
    fixture.cleanup().await;
}
