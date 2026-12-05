//! Wire-level request bounds, session limits, cancellation and SSE backpressure tests.
//! Kiểm thử giới hạn request, phiên, hủy request và backpressure SSE qua HTTP thật.

#[path = "support/mcp_http.rs"]
mod support;

use std::{sync::Arc, time::Duration};

use axum::{
    body::Body,
    http::{Method, StatusCode},
};
use forgerust::modules::mcp::{http::HttpRegistryAction, registry::RegistryActor};
use serde_json::{Value, json};
use support::{DEADLINE, Fixture, Http, SESSIONS, path, request};
use tokio::task::JoinSet;

const DISCOVER: &str = "skills_discover";

/// Verify aggregate metadata, body length, and a stalled request return bounded errors.
/// Kiểm tra metadata tổng, kích thước body và request bị treo trả lỗi có giới hạn.
#[tokio::test]
async fn http_body_header_timeout_limits() {
    let mut fixture = Fixture::new().await;
    let user = fixture.user(false).await;
    let token = fixture.token(user, false);
    let mut state = fixture.state.clone();
    state.mcp_http = state
        .mcp_http
        .with_request_timeout(Duration::from_millis(400));
    let http = Http::serve(state).await;
    let mut header = request(Method::POST, SESSIONS, None, json!({}));
    header
        .headers_mut()
        .insert("x-large-one", "y".repeat(9000).parse().unwrap());
    header
        .headers_mut()
        .insert("x-large-two", "z".repeat(9000).parse().unwrap());
    let header_result = http.send(header).await.json().await;
    assert_eq!(header_result.0, StatusCode::REQUEST_HEADER_FIELDS_TOO_LARGE);
    assert_eq!(header_result.1["error"], "headers_too_large");
    let body = http
        .json(
            Method::POST,
            SESSIONS,
            Some(&token),
            json!({"overflow":"x".repeat(1024 * 1024)}),
        )
        .await;
    assert_eq!(body.0, StatusCode::PAYLOAD_TOO_LARGE);
    let mut stalled = request(Method::POST, SESSIONS, Some(&token), json!({}));
    *stalled.body_mut() = Body::from_stream(futures_util::stream::pending::<
        Result<axum::body::Bytes, std::io::Error>,
    >());
    let timeout_result = http.send(stalled).await.json().await;
    assert_eq!(timeout_result.0, StatusCode::GATEWAY_TIMEOUT);
    assert_eq!(timeout_result.1["error"], "request_timeout");
    let id = http.open(&token, None).await;
    http.init(&token, &id).await;
    fixture.cleanup().await;
}

/// Reach the production session ceiling and verify close frees exactly one slot.
/// Chạm trần số phiên production và kiểm tra đóng phiên giải phóng đúng một chỗ.
#[tokio::test]
async fn http_session_capacity() {
    let mut fixture = Fixture::new().await;
    let user = fixture.user(false).await;
    let token = fixture.token(user, false);
    let http = Http::serve(fixture.state.clone()).await;
    let first = http.open(&token, None).await;
    for _ in 1..256 {
        http.open(&token, None).await;
    }
    let limit_result = http
        .json(Method::POST, SESSIONS, Some(&token), json!({}))
        .await;
    assert_eq!(limit_result.0, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(limit_result.1["error"], "session_limit");
    assert_eq!(
        http.json(Method::DELETE, &path(&first, ""), Some(&token), Value::Null)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    http.open(&token, None).await;
    fixture.cleanup().await;
}

/// Keep one real skill DB read blocked while testing the HTTP in-flight ceiling and close.
/// Giữ một truy vấn skill thật chờ để kiểm tra trần request đồng thời và đóng phiên.
#[tokio::test]
async fn http_in_flight_limit_and_close() {
    let mut fixture = Fixture::new().await;
    let user = fixture.user(false).await;
    let token = fixture.token(user, false);
    let http = Arc::new(Http::serve(fixture.state.clone()).await);
    let id = http.open(&token, None).await;
    http.init(&token, &id).await;
    let other = http.open(&token, None).await;
    http.init(&token, &other).await;

    let mut blocking = fixture.state.db.acquire().await.unwrap();
    sqlx::query("LOCK TABLES skills WRITE")
        .execute(&mut *blocking)
        .await
        .unwrap();
    let mut requests = JoinSet::new();
    for _ in 0..9 {
        let (http, token, id) = (Arc::clone(&http), token.clone(), id.clone());
        requests.spawn(async move {
            http.tool(
                &token,
                &id,
                DISCOVER,
                json!({"query":"http-limit-evidence"}),
            )
            .await
        });
    }
    let first = tokio::time::timeout(DEADLINE, requests.join_next()).await;
    if first.is_err() {
        sqlx::query("UNLOCK TABLES")
            .execute(&mut *blocking)
            .await
            .unwrap();
    }
    let busy = first.unwrap().unwrap().unwrap();
    assert_eq!(busy.0, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(busy.1["error"], "in_flight_limit");
    assert_eq!(
        http.rpc(&token, &other, "ping", json!({})).await.0,
        StatusCode::OK
    );
    let closed = http
        .json(Method::DELETE, &path(&id, ""), Some(&token), Value::Null)
        .await
        .0;
    sqlx::query("UNLOCK TABLES")
        .execute(&mut *blocking)
        .await
        .unwrap();
    drop(blocking);
    assert_eq!(closed, StatusCode::NO_CONTENT);
    while let Some(result) = requests.join_next().await {
        assert_eq!(result.unwrap().0, StatusCode::NOT_FOUND);
    }
    assert_eq!(
        http.rpc(&token, &id, "ping", json!({})).await.0,
        StatusCode::NOT_FOUND
    );
    fixture.cleanup().await;
}

/// Overflow the live SSE buffer without blocking mutation or a separate HTTP session.
/// Làm đầy hàng đợi SSE thật mà không chặn mutation hay một phiên HTTP khác.
#[tokio::test]
async fn http_queue_and_stream_limits() {
    let mut fixture = Fixture::new().await;
    let user = fixture.user(false).await;
    let token = fixture.token(user, false);
    let http = Http::serve(fixture.state.clone()).await;
    let id = http.open(&token, None).await;
    http.init(&token, &id).await;
    let events = path(&id, "/events");
    let mut stream = http
        .send(request(Method::GET, &events, Some(&token), Value::Null))
        .await;
    let stream_limit = http
        .json(Method::GET, &events, Some(&token), Value::Null)
        .await;
    assert_eq!(stream_limit.0, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(stream_limit.1["error"], "event_stream_limit");
    for _ in 0..40 {
        for action in [HttpRegistryAction::Disable, HttpRegistryAction::Enable] {
            fixture
                .state
                .mcp_http
                .mutate_registry(RegistryActor::Admin, action, DISCOVER, "1")
                .unwrap();
        }
    }
    let refresh = tokio::time::timeout(DEADLINE, stream.event())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(refresh["data"], "refresh_required");
    let other = http.open(&token, None).await;
    assert_eq!(http.init(&token, &other).await, 81);
    drop(stream);
    fixture.cleanup().await;
}

/// Expire an idle session, close its SSE body and reject its owner on reconnect.
/// Làm hết hạn phiên rảnh, kết thúc SSE và từ chối chủ phiên khi kết nối lại.
#[tokio::test]
async fn http_idle_session_expires() {
    let mut fixture = Fixture::new().await;
    let user = fixture.user(false).await;
    let token = fixture.token(user, false);
    let mut state = fixture.state.clone();
    state.mcp_http = state.mcp_http.with_session_idle(Duration::from_secs(1));
    let http = Http::serve(state).await;
    let id = http.open(&token, None).await;
    let events = path(&id, "/events");
    let mut stream = http
        .send(request(Method::GET, &events, Some(&token), Value::Null))
        .await;
    assert_eq!(stream.response.status(), StatusCode::OK);
    assert_eq!(
        tokio::time::timeout(DEADLINE, stream.event())
            .await
            .unwrap(),
        None
    );
    let expired = http
        .json(
            Method::GET,
            &format!("{events}?last_event_id=old"),
            Some(&token),
            Value::Null,
        )
        .await;
    assert_eq!(expired.0, StatusCode::NOT_FOUND);
    assert_eq!(expired.1["error"], "session_expired");
    fixture.cleanup().await;
}
