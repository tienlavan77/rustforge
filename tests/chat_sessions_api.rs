//! Real JWT/Admin/session API isolation against a disposable migrated schema.
//! Kiểm tra API session/JWT/Admin thật trên schema migrate disposable.

#[path = "support/mcp_http.rs"]
mod support;

use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use tower::ServiceExt;

/// Verify lifecycle API, owner/project isolation, DTO bounds and no-content state changes.
/// Kiểm tra API lifecycle, cô lập owner/project, giới hạn DTO và đổi trạng thái không body.
#[tokio::test]
#[ignore = "requires local disposable MariaDB CREATE DATABASE"]
async fn chat_sessions_authenticated_lifecycle() {
    let mut fixture = support::Fixture::isolated().await;
    let actor = fixture.user(true).await;
    let other = fixture.user(true).await;
    let normal = fixture.user(false).await;
    let root = support::test_tmp_root("chat-api");
    let project = fixture.project(&root).await;
    sqlx::query("UPDATE projects SET is_active=1, status='running' WHERE id=?")
        .bind(project)
        .execute(&fixture.state.db)
        .await
        .unwrap();
    let profile = fixture
        .state
        .agent_profiles
        .create(&forgerust::modules::agent_profiles::CreateAgentProfile {
            name: "chat fixture".into(),
            provider: "openai".into(),
            gateway: "https://fixture.invalid".into(),
            model: "fixture".into(),
            secret_ref: "synthetic-key".into(),
            effort: None,
            enabled: Some(true),
        })
        .await
        .unwrap();
    let app = forgerust::server::router::create_router(fixture.state.clone());
    let token = fixture.token(actor, false);
    let response = call(
        &app,
        None,
        "GET",
        &format!("/api/admin/chat/sessions?project_id={project}"),
        None,
    )
    .await;
    assert_eq!(response.0, StatusCode::UNAUTHORIZED);
    let response = call(
        &app,
        Some(&fixture.token(normal, false)),
        "GET",
        &format!("/api/admin/chat/sessions?project_id={project}"),
        None,
    )
    .await;
    assert_eq!(response.0, StatusCode::FORBIDDEN);
    let response = call(
        &app,
        Some(&token),
        "POST",
        "/api/admin/chat/sessions",
        Some(json!({"project_id":project,"profile_id":profile.id,"owner_user_id":other})),
    )
    .await;
    assert_eq!(response.0, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, created) = call(
        &app,
        Some(&token),
        "POST",
        "/api/admin/chat/sessions",
        Some(json!({"project_id":project,"profile_id":profile.id,"title":"fixture"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let id = created["id"].as_str().unwrap();
    assert_eq!(id.len(), 12);
    let path = format!("/api/admin/chat/sessions/{id}?project_id={project}");
    sqlx::query("UPDATE projects SET is_active=0, status='stopped' WHERE id=?")
        .bind(project)
        .execute(&fixture.state.db)
        .await
        .unwrap();
    assert_eq!(
        call(
            &app,
            Some(&token),
            "POST",
            &format!("/api/admin/chat/sessions/{id}/messages?project_id={project}"),
            Some(json!({"content":"inactive", "request_id":"abcdefabcdef"}))
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    sqlx::query("UPDATE projects SET is_active=1, status='running' WHERE id=?")
        .bind(project)
        .execute(&fixture.state.db)
        .await
        .unwrap();
    assert_eq!(
        call(&app, Some(&token), "GET", &path, None).await.1["turns"],
        json!([])
    );
    assert_eq!(
        call(&app, Some(&fixture.token(other, false)), "GET", &path, None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            &app,
            Some(&token),
            "GET",
            &format!("/api/admin/chat/sessions/{id}?project_id={}", project + 1),
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    for action in ["close", "close", "reopen", "reopen"] {
        assert_eq!(
            call(
                &app,
                Some(&token),
                "POST",
                &format!("/api/admin/chat/sessions/{id}/{action}?project_id={project}"),
                None
            )
            .await
            .0,
            StatusCode::NO_CONTENT
        );
    }
    assert_eq!(
        call(
            &app,
            Some(&token),
            "POST",
            &format!("/api/admin/chat/sessions/{id}/messages?project_id={project}"),
            Some(json!({"content":" ", "request_id":"0123456789ab"}))
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        call(
            &app,
            Some(&token),
            "POST",
            &format!("/api/admin/chat/sessions/{id}/messages?project_id={project}"),
            Some(json!({"content":"x", "request_id":"../bad"}))
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    let (_, list) = call(
        &app,
        Some(&token),
        "GET",
        &format!("/api/admin/chat/sessions?project_id={project}"),
        None,
    )
    .await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    // Reject deletion across owner/project boundaries before touching the transcript.
    // Từ chối xóa khác owner/project trước khi chạm transcript.
    assert_eq!(
        call(
            &app,
            Some(&fixture.token(other, false)),
            "DELETE",
            &path,
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            &app,
            Some(&token),
            "DELETE",
            &format!("/api/admin/chat/sessions/{id}?project_id={}", project + 1),
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(&app, Some(&token), "GET", &path, None).await.0,
        StatusCode::OK
    );
    assert_eq!(
        call(&app, Some(&token), "DELETE", &path, None).await.0,
        StatusCode::NO_CONTENT
    );
    assert!(matches!(
        fixture
            .state
            .files
            .read_file(project, created["message_file"].as_str().unwrap())
            .await,
        Err(forgerust::modules::files::error::FileServiceError::FileNotFound)
    ));
    assert_eq!(
        call(&app, Some(&token), "GET", &path, None).await.0,
        StatusCode::NOT_FOUND
    );
    fixture
        .state
        .files
        .remove_project_root(project)
        .await
        .unwrap();
    fixture.cleanup().await;
}

/// Reject a chat turn when the persisted agent profile version changed after session binding.
/// Từ chối lượt chat khi version profile đã đổi sau lúc bind session.
#[tokio::test]
#[ignore = "requires local disposable MariaDB CREATE DATABASE"]
async fn profile_version_change_is_rejected_before_provider() {
    let mut fixture = support::Fixture::isolated().await;
    let actor = fixture.user(true).await;
    let root = support::test_tmp_root("chat-profile-version");
    let project = fixture.project(&root).await;
    sqlx::query("UPDATE projects SET is_active=1, status='running' WHERE id=?")
        .bind(project)
        .execute(&fixture.state.db)
        .await
        .unwrap();
    let profile = fixture
        .state
        .agent_profiles
        .create(&forgerust::modules::agent_profiles::CreateAgentProfile {
            name: "profile version fixture".into(),
            provider: "openai".into(),
            gateway: "https://fixture.invalid".into(),
            model: "fixture".into(),
            secret_ref: "synthetic-key".into(),
            effort: None,
            enabled: Some(true),
        })
        .await
        .unwrap();
    let app = forgerust::server::router::create_router(fixture.state.clone());
    let token = fixture.token(actor, false);
    let (_, created) = call(
        &app,
        Some(&token),
        "POST",
        "/api/admin/chat/sessions",
        Some(json!({"project_id":project,"profile_id":profile.id})),
    )
    .await;
    let id = created["id"].as_str().unwrap();
    sqlx::query("UPDATE agents SET version=version+1 WHERE id=?")
        .bind(profile.id)
        .execute(&fixture.state.db)
        .await
        .unwrap();
    let (status, _) = call(
        &app,
        Some(&token),
        "POST",
        &format!("/api/admin/chat/sessions/{id}/messages?project_id={project}"),
        Some(json!({"content":"should be rejected","request_id":"abcdefabcdef"})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    fixture.cleanup().await;
}

/// Send an actual router request through JWT middleware and decode only public JSON.
/// Gửi request router thật qua middleware JWT và decode JSON public.
async fn call(
    app: &axum::Router,
    token: Option<&str>,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method).uri(path);
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let body = body
        .map(|v| {
            request = std::mem::replace(&mut request, Request::builder())
                .header("content-type", "application/json");
            v.to_string()
        })
        .unwrap_or_default();
    let response = app
        .clone()
        .oneshot(request.body(Body::from(body)).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}
