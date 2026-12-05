//! Wire tests for two-person approval, shared quotas, and the authenticated admin CLI.
//! Kiểm thử HTTP cho duyệt hai người, quota dùng chung và CLI admin có xác thực.

#[path = "support/mcp_http.rs"]
mod support;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use support::{DEADLINE, Fixture, Http, path, request};
use uuid::Uuid;

/// Require a second administrator, consume the exact approval, and notify after commit.
/// Bắt buộc Admin thứ hai, tiêu thụ phê duyệt đúng nội dung và báo sau commit.
#[tokio::test]
async fn protected_mutation_requires_distinct_approval() {
    let mut fixture = Fixture::isolated().await;
    let a = fixture.user(true).await;
    let b = fixture.user(true).await;
    let (a, b) = (fixture.token(a, false), fixture.token(b, false));
    fixture
        .state
        .mcp_http
        .initialize_persistent(&fixture.state.db)
        .await
        .unwrap();
    let http = Http::serve(fixture.state.clone()).await;
    let session = http.open(&a, None).await;
    let revision = http.init(&a, &session).await;
    let mut stream = http
        .send(request(
            Method::GET,
            &path(&session, "/events"),
            Some(&a),
            Value::Null,
        ))
        .await;
    let route = "/api/mcp/admin/tools/skills_discover/1/drain";
    let id = Uuid::new_v4();
    let body = json!({"expected_revision":revision,"mutation_id":id,"reason_code":"maintenance"});
    let ask = format!("{route}/approval/request");
    let grant = format!("{route}/approval/grant");
    assert_eq!(
        http.json(Method::POST, route, Some(&a), body.clone())
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        http.json(Method::POST, &ask, Some(&a), body.clone())
            .await
            .1["status"],
        "pending"
    );
    assert_eq!(
        http.json(Method::POST, &grant, Some(&a), body.clone())
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let mut changed = body.clone();
    changed["reason_code"] = json!("release");
    assert_eq!(
        http.json(Method::POST, &grant, Some(&b), changed).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        http.json(Method::POST, &grant, Some(&b), body.clone())
            .await
            .1["status"],
        "approved"
    );
    assert_eq!(
        http.json(Method::POST, route, Some(&b), body.clone())
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let done = http.json(Method::POST, route, Some(&a), body.clone()).await;
    assert_eq!(done.0, StatusCode::OK, "{done:?}");
    let event = tokio::time::timeout(DEADLINE, stream.event())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event["method"], "notifications/tools/list_changed");
    assert_eq!(
        http.rpc(&a, &session, "tools/list", json!({})).await.1["result"]["snapshot_revision"],
        revision
    );
    assert_eq!(http.init(&a, &session).await, revision + 1);
    assert_eq!(
        http.tool(&a, &session, "skills_discover", json!({"query":"test"}))
            .await
            .1["error"]["message"],
        "tool_draining"
    );
    assert_eq!(
        http.json(Method::POST, route, Some(&a), body).await.1["receipt"],
        done.1["receipt"]
    );
    let disable = "/api/mcp/admin/tools/skills_discover/1/disable";
    let expired_id = Uuid::new_v4();
    let expired = json!({"expected_revision":revision+1,"mutation_id":expired_id,"reason_code":"maintenance"});
    assert_eq!(
        http.json(
            Method::POST,
            &format!("{disable}/approval/request"),
            Some(&a),
            expired.clone()
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        http.json(
            Method::POST,
            &format!("{disable}/approval/grant"),
            Some(&b),
            expired.clone()
        )
        .await
        .0,
        StatusCode::OK
    );
    sqlx::query("UPDATE mcp_approval_requests SET expires_at=UTC_TIMESTAMP(6)-INTERVAL 1 SECOND WHERE mutation_id=?")
        .bind(expired_id.to_string()).execute(&fixture.state.db).await.unwrap();
    assert_eq!(
        http.json(Method::POST, disable, Some(&a), expired).await.1["error"],
        "approval_required"
    );
    drop(stream);
    drop(http);
    fixture.cleanup().await;
}

/// Verify CLI requests pass through HTTP authorization and quotas are shared across instances.
/// Kiểm tra CLI qua phân quyền HTTP và quota dùng chung giữa các instance.
#[tokio::test]
async fn cli_parity_and_shared_rate_budget() {
    let mut fixture = Fixture::isolated().await;
    let user = fixture.user(true).await;
    let token = fixture.token(user, false);
    fixture
        .state
        .mcp_http
        .initialize_persistent(&fixture.state.db)
        .await
        .unwrap();
    let http = Http::serve(fixture.state.clone()).await;
    let other = Http::serve(fixture.state.clone()).await;
    let cli = tokio::process::Command::new(env!("CARGO_BIN_EXE_forgerust"))
        .args([
            "mcp",
            "admin",
            "--address",
            &http.address.to_string(),
            "tools",
            "list",
            "--json",
        ])
        .env("FORGERUST_MCP_ADMIN_TOKEN", &token)
        .output()
        .await
        .unwrap();
    assert!(cli.status.success());
    let listed: Value = serde_json::from_slice(&cli.stdout).unwrap();
    let route = "/api/mcp/admin/tools";
    assert_eq!(
        listed,
        http.json(Method::GET, route, Some(&token), Value::Null)
            .await
            .1
    );
    let registered = http
        .json(
            Method::POST,
            route,
            Some(&token),
            json!({
                "name":"skills_discover_preview","version":"1","expected_revision":1,
                "mutation_id":Uuid::new_v4(),"reason_code":"release"
            }),
        )
        .await;
    assert_eq!(registered.0, StatusCode::OK);
    let publish_id = Uuid::new_v4().to_string();
    let cli = tokio::process::Command::new(env!("CARGO_BIN_EXE_forgerust"))
        .args([
            "mcp",
            "admin",
            "--address",
            &http.address.to_string(),
            "tools",
            "publish",
            "--name",
            "skills_discover_preview",
            "--version",
            "1",
            "--expected-revision",
            "2",
            "--mutation-id",
            &publish_id,
        ])
        .env("FORGERUST_MCP_ADMIN_TOKEN", &token)
        .output()
        .await
        .unwrap();
    assert!(cli.status.success());
    let cli: Value = serde_json::from_slice(&cli.stdout).unwrap();
    let retry = http
        .json(
            Method::POST,
            "/api/mcp/admin/tools/skills_discover_preview/1/publish",
            Some(&token),
            json!({
                "expected_revision":2,"mutation_id":publish_id,"reason_code":"maintenance"
            }),
        )
        .await;
    assert_eq!(retry.0, StatusCode::OK);
    assert_eq!(cli["receipt"], retry.1["receipt"]);
    let (status, metrics) = http
        .json(
            Method::GET,
            "/api/mcp/admin/metrics",
            Some(&token),
            Value::Null,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(metrics["mcp_registry_revision"], 3);
    assert!(!metrics.to_string().contains(&token));
    sqlx::query("UPDATE mcp_admin_rate_windows SET used=60,window_minute=CAST(FLOOR(UNIX_TIMESTAMP()/60) AS UNSIGNED) WHERE user_id=? AND scope='query'")
        .bind(user).execute(&fixture.state.db).await.unwrap();
    let response = other
        .send(request(Method::GET, route, Some(&token), Value::Null))
        .await;
    assert_eq!(response.response.headers()["retry-after"], "60");
    assert_eq!(response.json().await.0, StatusCode::TOO_MANY_REQUESTS);
    drop(other);
    drop(http);
    fixture.cleanup().await;
}
