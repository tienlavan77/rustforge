//! HTTP CLI adapter for invoking a server-owned agent profile.
//! Adapter CLI HTTP để gọi profile agent thuộc server.

use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Invoke one profile through the Admin-authenticated server route.
/// Gọi một profile qua route server xác thực Admin.
pub async fn execute(
    profile_id: u64,
    project_id: u64,
    message: String,
    token_env: String,
) -> Result<()> {
    if message.trim().is_empty() {
        return Err("message must not be empty".into());
    }
    let token = std::env::var(&token_env)
        .map_err(|_| format!("missing Admin token environment variable: {token_env}"))?;
    if token.trim().is_empty() {
        return Err(format!("Admin token environment variable is empty: {token_env}").into());
    }
    let base = std::env::var("FORGERUST_SERVER_URL")
        .unwrap_or_else(|_| "http://127.0.0.1:3300".to_string())
        .trim_end_matches('/')
        .to_string();
    let response = reqwest::Client::new()
        .post(format!("{base}/api/admin/agents/{profile_id}/invoke"))
        .header(AUTHORIZATION, format!("Bearer {token}"))
        .header(CONTENT_TYPE, "application/json")
        .json(&serde_json::json!({ "project_id": project_id, "message": message }))
        .send()
        .await?;
    let status = response.status();
    let body = response.text().await?;
    if !status.is_success() {
        return Err(format!(
            "agent invoke failed (HTTP {status}): {}",
            redact_error(&body)
        )
        .into());
    }
    println!("{body}");
    Ok(())
}

/// Keep server error output bounded and avoid echoing authorization material.
/// Giới hạn lỗi server và không echo dữ liệu xác thực.
fn redact_error(body: &str) -> String {
    body.chars().take(2048).collect()
}
