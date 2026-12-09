//! Deny-by-default capability policy and project binding regression checks.
//! Kiểm tra capability policy mặc định deny và binding project.

#[path = "support/mcp_http.rs"]
mod support;

use serde_json::json;
use support::{Fixture, Http};

/// Reject unknown capabilities and body project overrides through the shared data plane.
/// Từ chối capability lạ và project override trong body qua data plane dùng chung.
#[tokio::test]
async fn policy_denies_unknown_capability_and_context_override() {
    let mut fixture = Fixture::new().await;
    let admin = fixture.user(true).await;
    let token = fixture.token(admin, false);
    let http = Http::serve(fixture.state.clone()).await;
    let id = http.open(&token, None).await;
    http.init(&token, &id).await;
    let unknown = http
        .tool(&token, &id, "unknown_capability", json!({}))
        .await;
    assert_eq!(unknown.1["error"]["message"], "tool_not_found");
    let override_result = http
        .tool(
            &token,
            &id,
            "skills_discover",
            json!({"query":"x","project_id":99}),
        )
        .await;
    assert_eq!(
        override_result.1["error"]["message"],
        "project_context_required"
    );
    let root = support::test_tmp_root("mcp-policy-context");
    let project = fixture.project(&root).await;
    let bound = http.open(&token, Some(project)).await;
    http.init(&token, &bound).await;
    let override_result = http
        .tool(
            &token,
            &bound,
            "skills_discover",
            json!({"query":"x","project_id":project+1}),
        )
        .await;
    assert_eq!(
        override_result.1["error"]["message"],
        "project_context_mismatch"
    );
    fixture.cleanup().await;
}
