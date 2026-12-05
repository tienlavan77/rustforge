//! Concurrent HTTP mutation receipts and rollback evidence on isolated MariaDB.
//! Biên nhận HTTP đồng thời và bằng chứng rollback trên MariaDB cô lập.

#[path = "support/mcp_http.rs"]
mod support;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use support::{Fixture, Http};
use uuid::Uuid;

/// Race duplicate requests and a different mutation, then verify exact durable receipts.
/// Chạy song song request trùng và mutation khác, rồi kiểm tra biên nhận bền vững.
#[tokio::test]
async fn mutation_retry_is_idempotent() {
    let mut fixture = Fixture::isolated().await;
    fixture
        .state
        .mcp_http
        .initialize_persistent(&fixture.state.db)
        .await
        .unwrap();
    let admin = fixture.user(true).await;
    let other = fixture.user(true).await;
    let token = fixture.token(admin, false);
    let other_token = fixture.token(other, false);
    let http = Http::serve(fixture.state.clone()).await;
    let route = "/api/mcp/admin/tools";
    let mutation = Uuid::new_v4().to_string();
    let body = json!({"name":"skills_discover_preview","version":"1","expected_revision":1,"mutation_id":mutation,"reason_code":"maintenance"});
    let barrier = tokio::sync::Barrier::new(3);
    let run = |body: Value| async {
        barrier.wait().await;
        http.json(Method::POST, route, Some(&token), body).await
    };
    let distinct = async {
        barrier.wait().await;
        let mut request = body.clone();
        request["mutation_id"] = json!(Uuid::new_v4());
        http.json(Method::POST, route, Some(&other_token), request)
            .await
    };
    let (a, b, c) = tokio::join!(run(body.clone()), run(body.clone()), distinct);
    if c.0 == StatusCode::OK {
        for res in [&a, &b] {
            assert_eq!(res.0, StatusCode::CONFLICT);
            assert_eq!(res.1["error"], "registry_revision_conflict");
        }
    } else {
        assert_eq!(c.0, StatusCode::CONFLICT);
        assert_eq!(c.1["error"], "registry_revision_conflict");
        assert_eq!(a.0, StatusCode::OK);
        assert_eq!(b.0, StatusCode::OK);
        assert_eq!(a.1["receipt"], b.1["receipt"]);
    }
    let (winner_token, receipt) = if c.0 == StatusCode::OK {
        (&other_token, &c.1["receipt"])
    } else {
        (&token, &a.1["receipt"])
    };
    assert_eq!(receipt["revision"], 2);
    let mut retry = body;
    retry["mutation_id"] = receipt["mutation_id"].clone();
    let repeated = http
        .json(Method::POST, route, Some(winner_token), retry.clone())
        .await;
    assert_eq!(repeated.0, StatusCode::OK);
    assert_eq!(&repeated.1["receipt"], receipt);
    retry["reason_code"] = json!("release");
    let changed = http
        .json(Method::POST, route, Some(winner_token), retry)
        .await;
    assert_eq!(changed.0, StatusCode::CONFLICT);
    assert_eq!(changed.1["error"], "mutation_id_conflict");
    let audit = http
        .json(
            Method::GET,
            "/api/mcp/admin/audit",
            Some(&token),
            Value::Null,
        )
        .await;
    assert_eq!(audit.0, StatusCode::OK);
    assert_eq!(
        audit
            .1
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row["outcome"] == "committed")
            .count(),
        1
    );
    assert_eq!(
        http.json(Method::GET, route, Some(&token), Value::Null)
            .await
            .1["revision"],
        2
    );
    // Reject persistence of success evidence and verify the corresponding manifest update rolls back.
    sqlx::query("CREATE TRIGGER fixture_audit_failure BEFORE INSERT ON mcp_audit_events FOR EACH ROW SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT='fixture audit failure'")
        .execute(&fixture.state.db).await.unwrap();
    let publish = "/api/mcp/admin/tools/skills_discover_preview/1/publish";
    let next = json!({"expected_revision":2,"mutation_id":Uuid::new_v4(),"reason_code":"release"});
    assert_eq!(
        http.json(Method::POST, publish, Some(&token), next.clone())
            .await
            .0,
        StatusCode::SERVICE_UNAVAILABLE
    );
    let after = http
        .json(Method::GET, route, Some(&token), Value::Null)
        .await;
    assert_eq!(after.1["revision"], 2);
    assert!(
        after.1["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["name"] == "skills_discover_preview" && tool["status"] == "draft")
    );
    sqlx::query("DROP TRIGGER fixture_audit_failure")
        .execute(&fixture.state.db)
        .await
        .unwrap();
    assert_eq!(
        http.json(Method::POST, publish, Some(&token), next).await.1["receipt"]["revision"],
        3
    );
    drop(http);
    fixture.cleanup().await;
}
