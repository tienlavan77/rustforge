//! SSE disconnect, bounded lag and stream ownership hardening.
//! Hardening SSE khi disconnect, lag bounded và ownership stream.

#[path = "support/mcp_http.rs"]
mod support;

use axum::http::{Method, StatusCode};
use forgerust::modules::mcp::{http::HttpRegistryAction, registry::RegistryActor};
use serde_json::Value;
use support::{DEADLINE, Fixture, Http, path, request};

/// Ensure disconnect cleanup and bounded broadcast lag do not block another session.
/// Đảm bảo cleanup disconnect và broadcast lag không chặn session khác.
#[tokio::test]
async fn http_sse_disconnect_and_slow_consumer() {
    let mut fixture = Fixture::new().await;
    let user = fixture.user(true).await;
    let token = fixture.token(user, false);
    let http = Http::serve(fixture.state.clone()).await;
    let id = http.open(&token, None).await;
    http.init(&token, &id).await;
    let mut slow = http
        .send(request(
            Method::GET,
            &path(&id, "/events"),
            Some(&token),
            Value::Null,
        ))
        .await;
    drop(slow);
    for _ in 0..40 {
        fixture
            .state
            .mcp_http
            .mutate_registry(
                RegistryActor::Admin,
                HttpRegistryAction::BeginDrain,
                "skills_discover",
                "1",
            )
            .ok();
        fixture
            .state
            .mcp_http
            .mutate_registry(
                RegistryActor::Admin,
                HttpRegistryAction::Disable,
                "skills_discover",
                "1",
            )
            .ok();
        fixture
            .state
            .mcp_http
            .mutate_registry(
                RegistryActor::Admin,
                HttpRegistryAction::Enable,
                "skills_discover",
                "1",
            )
            .ok();
    }
    let second = http.open(&token, None).await;
    assert_eq!(http.init(&token, &second).await > 0, true);
    assert_eq!(
        http.json(Method::DELETE, &path(&id, ""), Some(&token), Value::Null)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        tokio::time::timeout(
            DEADLINE,
            http.json(
                Method::DELETE,
                &path(&second, ""),
                Some(&token),
                Value::Null
            )
        )
        .await
        .unwrap()
        .0,
        StatusCode::NO_CONTENT
    );
    fixture.cleanup().await;
}
