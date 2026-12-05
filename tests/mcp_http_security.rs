//! HTTP denial matrix and secret-safe error response checks.
//! Ma trận từ chối HTTP và kiểm tra response không lộ secret.

#[path = "support/mcp_http.rs"]
mod support;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use support::{Fixture, Http, SESSIONS};

/// Reject invalid credentials without reflecting tokens or sensitive claims.
/// Từ chối credential sai mà không phản chiếu token hoặc claim nhạy cảm.
#[tokio::test]
async fn http_auth_denial_matrix_and_secret_safety() {
    let mut fixture = Fixture::new().await;
    let user = fixture.user(false).await;
    let token = fixture.token(user, false);
    let http = Http::serve(fixture.state.clone()).await;
    for credential in ["Bearer malformed", "Basic secret-password"] {
        let (status, body) = http
            .json(Method::POST, SESSIONS, Some(credential), json!({}))
            .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert!(!body.to_string().contains("malformed"));
        assert!(!body.to_string().contains("secret-password"));
    }
    let malformed = http
        .json(
            Method::POST,
            SESSIONS,
            Some(&format!("Bearer {token}.tampered")),
            json!({}),
        )
        .await;
    assert_eq!(malformed.0, StatusCode::UNAUTHORIZED);
    assert_eq!(malformed.1, Value::Null);
    fixture.cleanup().await;
}
