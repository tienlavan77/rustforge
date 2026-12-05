//! End-to-end trusted registry mutations and notification delivery over HTTP SSE.
//! Nghiệm thu mutation registry tin cậy và chuyển thông báo qua HTTP SSE.

#[path = "support/mcp_http.rs"]
mod support;

use std::time::Duration;

use axum::http::{Method, StatusCode};
use forgerust::modules::mcp::{
    http::{HttpMcpState, HttpRegistryAction},
    registry::RegistryActor,
};
use serde_json::{Value, json};
use support::{DEADLINE, Fixture, Http, path, request};

/// Read one SSE frame after a real operator mutation and preserve per-registry visibility.
/// Đọc SSE sau mutation operator thật và giữ visibility riêng theo registry.
#[tokio::test]
async fn http_live_registry_mutation_to_sse_and_session_isolation() {
    let mut fixture = Fixture::new().await;
    let owner = fixture.user(true).await;
    let second = fixture.user(true).await;
    let token = fixture.token(owner, false);
    let token_b = fixture.token(second, false);
    let live = fixture.state.mcp_http.clone();
    let http = Http::serve(fixture.state.clone()).await;
    let mut other_state = fixture.state.clone();
    other_state.mcp_http = HttpMcpState::default();
    let other = Http::serve(other_state).await;
    let a = http.open(&token, None).await;
    let not_initialized = http.open(&token_b, None).await;
    let b = other.open(&token_b, None).await;
    http.init(&token, &a).await;
    other.init(&token_b, &b).await;
    let mut stream_a = http
        .send(request(
            Method::GET,
            &path(&a, "/events"),
            Some(&token),
            Value::Null,
        ))
        .await;
    let mut pending = http
        .send(request(
            Method::GET,
            &path(&not_initialized, "/events"),
            Some(&token_b),
            Value::Null,
        ))
        .await;
    let mut stream_b = other
        .send(request(
            Method::GET,
            &path(&b, "/events"),
            Some(&token_b),
            Value::Null,
        ))
        .await;
    assert_eq!(
        stream_a.response.headers()["content-type"],
        "text/event-stream"
    );
    assert_eq!(pending.response.status(), StatusCode::OK);
    assert_eq!(stream_b.response.status(), StatusCode::OK);
    assert!(
        live.mutate_registry(
            RegistryActor::Agent,
            HttpRegistryAction::Disable,
            "skills_discover",
            "1"
        )
        .is_err()
    );
    assert!(
        tokio::time::timeout(Duration::from_millis(60), stream_a.event())
            .await
            .is_err()
    );

    assert!(
        live.mutate_registry(
            RegistryActor::Admin,
            HttpRegistryAction::BeginDrain,
            "skills_discover",
            "1"
        )
        .unwrap()
        .list_changed
    );
    let notification = tokio::time::timeout(DEADLINE, stream_a.event())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        notification,
        json!({"jsonrpc":"2.0","method":"notifications/tools/list_changed"})
    );
    assert!(
        !live
            .mutate_registry(
                RegistryActor::Admin,
                HttpRegistryAction::Disable,
                "skills_discover",
                "1"
            )
            .unwrap()
            .list_changed
    );
    for stream in [&mut stream_a, &mut pending, &mut stream_b] {
        assert!(
            tokio::time::timeout(Duration::from_millis(60), stream.event())
                .await
                .is_err()
        );
    }
    assert_eq!(
        http.json(Method::DELETE, &path(&a, ""), Some(&token), Value::Null)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        tokio::time::timeout(DEADLINE, stream_a.event())
            .await
            .unwrap(),
        None
    );
    drop(pending);
    drop(stream_b);
    fixture.cleanup().await;
}
