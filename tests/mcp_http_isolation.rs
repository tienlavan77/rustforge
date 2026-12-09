//! HTTP project A/B/global skill discovery and verified source loading.
//! Tìm skill qua HTTP theo project A/B/global và tải source có kiểm chứng.

#[path = "support/mcp_http.rs"]
mod support;

use std::path::PathBuf;

use axum::http::StatusCode;
use forgerust::modules::{
    mcp::{http::HttpRegistryAction, registry::RegistryActor},
    skills::{
        ingest::{SkillIngestRequest, SkillIngestSource, ingest},
        model::{SkillMetadata, SkillScope},
    },
};
use serde_json::{Value, json};
use support::{Fixture, Http};
use uuid::Uuid;

const LOCATOR: &str = "demo/SKILL.md";
const ISOLATED_GLOBAL: &str = "FORGERUST_HTTP_TEST_ISOLATED_GLOBAL";

/// Store catalog evidence through the same ingestion path used by folder scans.
/// Lưu bằng chứng catalog theo cùng luồng ingest của folder scan.
async fn catalog(fixture: &Fixture, scope: SkillScope, slug: String, content: &str) -> u64 {
    let precedence = if scope == SkillScope::Global {
        "global"
    } else {
        "project"
    };
    ingest(
        &fixture.state.db,
        SkillIngestRequest {
            scope,
            source: SkillIngestSource::Folder,
            metadata: SkillMetadata {
                slug: slug.clone(),
                name: slug,
                description: "MCP HTTP acceptance".into(),
                version: "1".into(),
                languages: vec!["rust".into()],
                tasks: vec![],
                triggers: vec![],
                priority: 1,
                precedence: precedence.into(),
                source_path: LOCATOR.into(),
            },
            content: content.into(),
            references: vec![],
        },
    )
    .await
    .unwrap()
    .skill_id
}

/// Copy only the discovery evidence accepted by the shared load tool.
/// Chỉ chép bằng chứng tìm kiếm mà tool load dùng chung chấp nhận.
fn load_args(hit: &Value) -> Value {
    json!({"skill_id":hit["skill_id"],"scope":hit["scope"],"expected_checksum":hit["content_checksum"],
        "expected_revision":hit["source_revision"],"include_references":false,"reference_limit":0})
}

/// Locate an expected catalog hit in a scoped HTTP response.
/// Tìm kết quả catalog mong đợi trong response HTTP có scope.
fn hit(response: &Value, skill: u64) -> &Value {
    response["result"]["structuredContent"]["results"]
        .as_array()
        .unwrap()
        .iter()
        .find(|hit| hit["skill_id"] == skill)
        .unwrap()
}

/// Verify project isolation, ingested snapshots and stale evidence rejection over TCP.
/// Kiểm tra cách ly project, snapshot đã ingest và từ chối bằng chứng stale qua TCP.
#[tokio::test]
async fn http_project_a_b_global_scope() {
    // Change the global loader configuration only in a dedicated test process.
    let Some(global_root) = std::env::var_os(ISOLATED_GLOBAL) else {
        let global = support::test_tmp_root("mcp-http-global");
        let status = tokio::process::Command::new(std::env::current_exe().unwrap())
            .args(["http_project_a_b_global_scope", "--exact", "--nocapture"])
            .env(ISOLATED_GLOBAL, &global)
            .env("FORGERUST_GLOBAL_SKILLS_ROOT", &global)
            .kill_on_drop(true)
            .status()
            .await
            .unwrap();
        assert!(status.success());
        return;
    };
    let global_root = PathBuf::from(global_root);
    let mut fixture = Fixture::new().await;
    let owner = fixture.user(true).await;
    let token = fixture.token(owner, false);
    let a = fixture.project(&global_root.with_extension("a")).await;
    let b = fixture.project(&global_root.with_extension("b")).await;
    let global_source_fixture = fixture.project(&global_root).await;
    let key = Uuid::new_v4().simple().to_string();
    for (id, content) in [
        (a, "project A live"),
        (b, "project B live"),
        (global_source_fixture, "global live"),
    ] {
        fixture
            .state
            .files
            .write_file(id, LOCATOR, content.as_bytes(), None)
            .await
            .unwrap();
    }
    let pa = catalog(
        &fixture,
        SkillScope::Project(a),
        format!("a-{key}"),
        "project A live",
    )
    .await;
    let pb = catalog(
        &fixture,
        SkillScope::Project(b),
        format!("b-{key}"),
        "project B live",
    )
    .await;
    let global = catalog(
        &fixture,
        SkillScope::Global,
        format!("g-{key}"),
        "global live",
    )
    .await;
    let http = Http::serve(fixture.state.clone()).await;
    let sa = http.open(&token, Some(a)).await;
    let sb = http.open(&token, Some(b)).await;
    let sg = http.open(&token, None).await;
    for id in [&sa, &sb, &sg] {
        http.init(&token, id).await;
    }

    let search = json!({"query":key});
    let ((status_a, found_a), (status_b, found_b), (status_g, found_g)) = tokio::join!(
        http.tool(&token, &sa, "skills_discover", search.clone()),
        http.tool(&token, &sb, "skills_discover", search.clone()),
        http.tool(&token, &sg, "skills_discover", search.clone())
    );
    for (status, response, project, ids) in [
        (status_a, &found_a, Some(a), vec![pa, global]),
        (status_b, &found_b, Some(b), vec![pb, global]),
        (status_g, &found_g, None, vec![global]),
    ] {
        assert_eq!(status, StatusCode::OK);
        let result = &response["result"]["structuredContent"];
        assert_eq!(result["project_context"]["project_id"], json!(project));
        let hits = result["results"].as_array().unwrap();
        assert_eq!(hits.len(), ids.len());
        assert!(
            hits.iter()
                .all(|hit| ids.iter().any(|id| hit["skill_id"] == *id))
        );
    }
    let args_a = load_args(hit(&found_a, pa));
    let args_b = load_args(hit(&found_b, pb));
    let args_global = load_args(hit(&found_g, global));
    for (id, args, content) in [
        (&sa, args_a.clone(), "project A live"),
        (&sb, args_b.clone(), "project B live"),
        (&sa, args_global.clone(), "global live"),
        (&sg, args_global.clone(), "global live"),
    ] {
        let response = http.tool(&token, id, "skills_load", args).await.1;
        assert_eq!(
            response["result"]["structuredContent"]["content"], content,
            "{response}"
        );
    }
    let cross = http.tool(&token, &sa, "skills_load", args_b).await.1;
    assert_eq!(
        cross["error"]["message"],
        "selected_skill_not_in_result_set"
    );

    for (key, value, expected) in [
        ("scope", json!("global"), "skill_scope_mismatch"),
        ("project_id", json!(b), "project_context_mismatch"),
        (
            "expected_checksum",
            json!("0".repeat(64)),
            "skill_checksum_mismatch",
        ),
        (
            "expected_revision",
            json!("old-revision"),
            "skill_revision_mismatch",
        ),
        ("path", json!("/private/SKILL.md"), "invalid_request"),
        ("path", json!("../private/SKILL.md"), "invalid_request"),
    ] {
        let mut args = args_a.clone();
        args[key] = value;
        let result = http.tool(&token, &sa, "skills_load", args).await.1;
        assert_eq!(result["error"]["message"], expected);
    }
    fixture
        .state
        .mcp_http
        .mutate_registry(
            RegistryActor::Admin,
            HttpRegistryAction::Disable,
            "skills_discover_and_load",
            "1",
        )
        .unwrap();
    assert_eq!(
        http.tool(&token, &sa, "skills_load", args_a.clone())
            .await
            .0,
        StatusCode::CONFLICT
    );
    http.init(&token, &sa).await;
    let refreshed = http
        .tool(&token, &sa, "skills_load", args_a.clone())
        .await
        .1;
    assert_eq!(refreshed["result"]["structuredContent"]["project_id"], a);
    assert_eq!(
        refreshed["result"]["structuredContent"]["content"],
        "project A live"
    );

    let edited = fixture
        .state
        .files
        .write_file(
            a,
            LOCATOR,
            b"changed source",
            Some(&format!(
                "sha256:{}",
                args_a["expected_checksum"].as_str().unwrap()
            )),
        )
        .await
        .unwrap();
    let changed = http
        .tool(&token, &sa, "skills_load", args_a.clone())
        .await
        .1;
    assert_eq!(
        changed["result"]["structuredContent"]["content"],
        "project A live"
    );
    catalog(
        &fixture,
        SkillScope::Project(a),
        format!("a-{key}"),
        "changed source",
    )
    .await;
    let stale = http
        .tool(&token, &sa, "skills_load", args_a.clone())
        .await
        .1;
    assert_eq!(stale["error"]["message"], "skill_checksum_mismatch");
    let found = http.tool(&token, &sa, "skills_discover", search).await.1;
    let current = load_args(hit(&found, pa));
    fixture
        .state
        .files
        .delete_file(a, LOCATOR, &edited.checksum)
        .await
        .unwrap();
    let snapshot = http.tool(&token, &sa, "skills_load", current).await.1;
    assert_eq!(
        snapshot["result"]["structuredContent"]["content"],
        "changed source"
    );
    sqlx::query("DELETE FROM skills WHERE project_id IS NULL AND id=?")
        .bind(global)
        .execute(&fixture.state.db)
        .await
        .unwrap();
    for id in [a, b, global_source_fixture] {
        fixture.state.files.remove_project_root(id).await.unwrap();
    }
    fixture.cleanup().await;
}
