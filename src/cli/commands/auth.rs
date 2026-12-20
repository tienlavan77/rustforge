//! Interactive HTTP login, private saved credentials and optional shell JWT exports.
//! Login HTTP tương tác, lưu credential riêng tư và xuất JWT tùy chọn cho shell.

use crate::{cli::command::AuthCommand, modules::files::service::FileService};
use crossterm::{
    event::{
        DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEventKind, KeyModifiers,
    },
    terminal::{disable_raw_mode, enable_raw_mode},
};
use std::io::{self, IsTerminal, Write};
use std::time::Duration;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Authenticate through HTTP; stdout contains exports only after complete validation.
/// Xác thực qua HTTP; stdout chỉ chứa export sau khi kiểm tra thành công đầy đủ.
pub async fn execute(command: AuthCommand) -> Result<()> {
    let AuthCommand::Login { username, .. } = command;
    let token = interactive_login(username).await?;
    let exports = shell_exports(&token)?;
    eprintln!("✓ Đăng nhập thành công. JWT sẵn sàng nạp qua eval vào terminal hiện tại.");
    io::stdout().write_all(exports.as_bytes())?;
    io::stdout().flush()?;
    Ok(())
}

/// Prompt for credentials and save the successful token privately without echoing it.
/// Hỏi credential và lưu token thành công riêng tư, không echo token.
pub(crate) async fn interactive_login(username: Option<String>) -> Result<String> {
    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return Err(
            "interactive terminal required; use eval \"$(forgerust auth login --shell bash)\""
                .into(),
        );
    }
    let base =
        std::env::var("FORGERUST_SERVER_URL").unwrap_or_else(|_| "http://127.0.0.1:3300".into());
    let endpoint = login_endpoint(&base)?;
    let username = match username {
        Some(value) => value,
        None => {
            eprint!("Username: ");
            io::stderr().flush()?;
            let mut value = String::new();
            if io::stdin().read_line(&mut value)? == 0 {
                return Err("login cancelled".into());
            }
            value.trim().to_owned()
        }
    };
    if username.trim().is_empty() {
        return Err("username must not be empty".into());
    }
    let password = masked_password()?;
    if password.is_empty() {
        return Err("password must not be empty".into());
    }
    let pair = login(endpoint.clone(), &username, &password).await?;
    let _lock = FileService::cli_auth_refresh_lock().await?;
    FileService::cli_auth_pair_save(
        endpoint.as_str(),
        &pair.access_token,
        pair.refresh_token.as_deref(),
    )?;
    Ok(pair.access_token)
}

/// Reuse a saved unexpired JWT; expiration is only a local hint, server authentication remains authoritative.
/// Dùng lại JWT lưu còn hạn; hạn dùng chỉ là gợi ý local, server vẫn xác thực chính thức.
pub(crate) async fn session_token() -> Result<String> {
    let fallback = std::env::var("FORGERUST_ADMIN_TOKEN").unwrap_or_default();
    match request_token(&fallback, false).await {
        Ok(token) => Ok(token),
        Err(AuthRefreshError::LoginRequired) => interactive_login(None).await,
        Err(AuthRefreshError::Unavailable) => {
            Err("Cannot refresh CLI login; check ForgeRust server connection".into())
        }
    }
}

/// Check expiry without treating unverified token claims as an authorization decision.
/// Kiểm tra hạn mà không dùng claim chưa xác minh để quyết định phân quyền.
fn token_unexpired(token: &str) -> bool {
    #[derive(serde::Deserialize)]
    struct Claims {
        exp: u64,
    }
    let mut validation = jsonwebtoken::Validation::default();
    validation.insecure_disable_signature_validation();
    validation.validate_aud = false;
    validation.leeway = 0;
    jsonwebtoken::decode::<Claims>(
        token,
        &jsonwebtoken::DecodingKey::from_secret(&[]),
        &validation,
    )
    .is_ok_and(|data| {
        data.claims.exp > (chrono::Utc::now().timestamp().max(0) as u64).saturating_add(30)
    })
}

/// Forget this server's persisted credential; the caller ends its in-memory session.
/// Quên credential lưu của server này; caller kết thúc phiên trong bộ nhớ.
pub(crate) fn logout() -> Result<()> {
    let base =
        std::env::var("FORGERUST_SERVER_URL").unwrap_or_else(|_| "http://127.0.0.1:3300".into());
    FileService::cli_auth_remove(login_endpoint(&base)?.as_str())?;
    Ok(())
}

/// Accept HTTPS or local HTTP only, without URL credentials or query parameters.
/// Chỉ chấp nhận HTTPS hoặc HTTP local, không credential URL hay query.
fn login_endpoint(base: &str) -> Result<reqwest::Url> {
    let mut url = reqwest::Url::parse(base).map_err(|_| "invalid FORGERUST_SERVER_URL")?;
    let local = matches!(
        url.host_str(),
        Some("localhost" | "127.0.0.1" | "[::1]" | "::1")
    );
    if !(url.scheme() == "https" || (url.scheme() == "http" && local))
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("server URL requires HTTPS (HTTP allowed only on loopback), without credentials/query/fragment".into());
    }
    url.set_path(&format!(
        "{}/api/auth/login",
        url.path().trim_end_matches('/')
    ));
    Ok(url)
}

/// Post credentials once with redirects disabled and a bounded response/deadline.
/// Gửi credential một lần, tắt redirect và giới hạn response/deadline.
async fn login(endpoint: reqwest::Url, username: &str, password: &str) -> Result<TokenPair> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(30))
        .build()?;
    let mut response = client
        .post(endpoint)
        .json(&serde_json::json!({"username": username, "password": password}))
        .send()
        .await
        .map_err(|_| "cannot connect to login endpoint or login timed out")?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("login rejected (HTTP {status}); environment unchanged").into());
    }
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "cannot read login response")?
    {
        if body.len().saturating_add(chunk.len()) > 65_536 {
            return Err("login response exceeds limit".into());
        }
        body.extend_from_slice(&chunk);
    }
    let value: serde_json::Value =
        serde_json::from_slice(&body).map_err(|_| "invalid login response")?;
    parse_pair(&value)
}

/// Token response retained privately; never format credentials in diagnostics.
/// Response token giữ riêng tư; không định dạng credential trong chẩn đoán.
struct TokenPair {
    access_token: String,
    refresh_token: Option<String>,
}

/// Validate login/refresh envelopes while accepting older access-only login responses.
/// Kiểm tra envelope login/refresh, hỗ trợ response login cũ chỉ có access.
fn parse_pair(value: &serde_json::Value) -> Result<TokenPair> {
    let data = value.get("data").unwrap_or(value);
    let access = data["access_token"]
        .as_str()
        .ok_or("Token response missing access_token")?;
    shell_exports(access)?;
    let refresh = data
        .get("refresh_token")
        .and_then(serde_json::Value::as_str);
    if refresh.is_some_and(|token| {
        token.is_empty() || token.len() > 8192 || !token.bytes().all(|b| b.is_ascii_graphic())
    }) {
        return Err("Invalid refresh token response".into());
    }
    Ok(TokenPair {
        access_token: access.into(),
        refresh_token: refresh.map(str::to_owned),
    })
}

/// Separate invalid sessions from temporary network/server failures without exposing secrets.
/// Tách phiên không hợp lệ khỏi lỗi mạng/server tạm thời, không lộ secret.
enum AuthRefreshError {
    LoginRequired,
    Unavailable,
}

/// Reuse or rotate saved tokens under a cross-process lock; never refresh concurrently.
/// Dùng lại hoặc rotate token đã lưu dưới khóa xuyên process; không refresh đồng thời.
async fn request_token(
    fallback: &str,
    force: bool,
) -> std::result::Result<String, AuthRefreshError> {
    let base =
        std::env::var("FORGERUST_SERVER_URL").unwrap_or_else(|_| "http://127.0.0.1:3300".into());
    let endpoint = login_endpoint(&base).map_err(|_| AuthRefreshError::Unavailable)?;
    let _lock = FileService::cli_auth_refresh_lock()
        .await
        .map_err(|_| AuthRefreshError::Unavailable)?;
    let saved = FileService::cli_auth_pair_load(endpoint.as_str())
        .map_err(|_| AuthRefreshError::Unavailable)?;
    let Some(entry) = saved else {
        return if !fallback.is_empty() && !force {
            Ok(fallback.into())
        } else {
            Err(AuthRefreshError::LoginRequired)
        };
    };
    if token_unexpired(&entry.token) && (!force || entry.token != fallback) {
        return Ok(entry.token);
    }
    let Some(refresh) = entry.refresh_token else {
        return Err(AuthRefreshError::LoginRequired);
    };
    let mut refresh_url = endpoint.clone();
    refresh_url.set_path(&format!(
        "{}/refresh",
        endpoint.path().trim_end_matches("/login")
    ));
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|_| AuthRefreshError::Unavailable)?;
    let mut response = client
        .post(refresh_url)
        .json(&serde_json::json!({"refresh_token":refresh}))
        .send()
        .await
        .map_err(|_| AuthRefreshError::Unavailable)?;
    if response.status().as_u16() == 401 || response.status().as_u16() == 403 {
        return Err(AuthRefreshError::LoginRequired);
    }
    if !response.status().is_success() {
        return Err(AuthRefreshError::Unavailable);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| AuthRefreshError::Unavailable)?
    {
        if bytes.len() + chunk.len() > 65536 {
            return Err(AuthRefreshError::Unavailable);
        }
        bytes.extend_from_slice(&chunk);
    }
    let value = serde_json::from_slice(&bytes).map_err(|_| AuthRefreshError::Unavailable)?;
    let pair = parse_pair(&value).map_err(|_| AuthRefreshError::Unavailable)?;
    let rotated = pair
        .refresh_token
        .as_deref()
        .ok_or(AuthRefreshError::Unavailable)?;
    FileService::cli_auth_pair_save(endpoint.as_str(), &pair.access_token, Some(rotated))
        .map_err(|_| AuthRefreshError::Unavailable)?;
    Ok(pair.access_token)
}

/// Authenticate an API request proactively and retry exactly once only after an HTTP 401.
/// Xác thực request API chủ động, chỉ thử lại đúng một lần sau HTTP 401.
pub(crate) async fn authorized_send(
    builder: reqwest::RequestBuilder,
    fallback: &str,
) -> Result<reqwest::Response> {
    let retry = builder.try_clone();
    let base =
        std::env::var("FORGERUST_SERVER_URL").unwrap_or_else(|_| "http://127.0.0.1:3300".into());
    let endpoint = login_endpoint(&base)?;
    let target = builder
        .try_clone()
        .ok_or("Cannot clone authenticated request")?
        .build()?;
    if target.url().origin() != endpoint.origin() {
        return Err("Refusing to send CLI credentials to another server".into());
    }
    let token = request_token(fallback, false)
        .await
        .map_err(|error| match error {
            AuthRefreshError::LoginRequired => "Login expired; sign in again",
            AuthRefreshError::Unavailable => {
                "Cannot refresh CLI login; check ForgeRust server connection"
            }
        })?;
    let response = builder.bearer_auth(&token).send().await?;
    if response.status() != reqwest::StatusCode::UNAUTHORIZED {
        return Ok(response);
    }
    let Some(retry) = retry else {
        return Ok(response);
    };
    let refreshed = request_token(&token, true)
        .await
        .map_err(|_| "Cannot renew CLI login; sign in again or check server connection")?;
    Ok(retry.bearer_auth(refreshed).send().await?)
}

/// Restrict token syntax before emitting fixed shell assignments, preventing shell injection.
/// Giới hạn cú pháp token trước khi xuất assignment cố định, ngăn shell injection.
fn shell_exports(token: &str) -> Result<String> {
    if token.len() > 16_384
        || token.split('.').count() != 3
        || token.split('.').any(str::is_empty)
        || !token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err("login response contains an invalid JWT".into());
    }
    Ok(format!(
        "export FORGERUST_ADMIN_TOKEN='{token}'\nexport FORGERUST_NATIVE_OPERATOR_TOKEN='{token}'\n"
    ))
}

/// Restore terminal state on every error and explicit cancellation path.
/// Khôi phục trạng thái terminal trên mọi nhánh lỗi và hủy tường minh.
struct TerminalGuard;
impl Drop for TerminalGuard {
    /// Disable paste mode and restore cooked input before returning control to the shell.
    /// Tắt paste mode và khôi phục input thường trước khi trả quyền cho shell.
    fn drop(&mut self) {
        let _ = crossterm::execute!(io::stderr(), DisableBracketedPaste);
        let _ = disable_raw_mode();
    }
}

/// Read password keystrokes or pasted text as stars, including backspace and Ctrl-C.
/// Đọc password gõ hoặc dán dưới dạng sao, hỗ trợ backspace và Ctrl-C.
fn masked_password() -> Result<String> {
    enable_raw_mode()?;
    let _guard = TerminalGuard;
    crossterm::execute!(io::stderr(), EnableBracketedPaste)?;
    eprint!("Password: ");
    io::stderr().flush()?;
    let mut secret = String::new();
    loop {
        match crossterm::event::read()? {
            Event::Key(key) if key.kind != KeyEventKind::Release => match key.code {
                KeyCode::Char('c' | 'd') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    eprint!("\r\n");
                    return Err("login cancelled".into());
                }
                KeyCode::Esc => {
                    eprint!("\r\n");
                    return Err("login cancelled".into());
                }
                KeyCode::Enter => {
                    eprint!("\r\n");
                    return Ok(secret);
                }
                KeyCode::Backspace => {
                    if secret.pop().is_some() {
                        eprint!("\u{8} \u{8}");
                    }
                }
                KeyCode::Char(ch)
                    if !ch.is_control()
                        && !key
                            .modifiers
                            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    secret.push(ch);
                    eprint!("*");
                }
                _ => {}
            },
            Event::Paste(value) => {
                for ch in value.chars().filter(|ch| !ch.is_control()) {
                    secret.push(ch);
                    eprint!("*");
                }
            }
            _ => {}
        }
        io::stderr().flush()?;
        if secret.len() > 4096 {
            return Err("password exceeds input limit".into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    /// Require explicit shell mode and reject unimplemented shells.
    /// Yêu cầu shell mode tường minh và từ chối shell chưa hỗ trợ.
    #[test]
    fn auth_login_cli_contract() {
        use crate::cli::command::Cli;
        assert!(Cli::try_parse_from(["forgerust", "auth", "login", "--shell", "bash"]).is_ok());
        assert!(Cli::try_parse_from(["forgerust", "auth", "login"]).is_err());
        assert!(Cli::try_parse_from(["forgerust", "auth", "login", "--shell", "fish"]).is_err());
    }

    /// Reject shell metacharacters, blank segments and oversized tokens before any export.
    /// Từ chối ký tự shell, segment rỗng và token quá lớn trước mọi export.
    #[test]
    fn jwt_exports_are_shell_safe() {
        let valid = shell_exports("header.payload.signature").unwrap();
        assert_eq!(valid.lines().count(), 2);
        for bad in [
            "",
            "a..c",
            "a.b",
            "a.b.c.d",
            "a.b.$(id)",
            "a.b.c'\nwhoami",
            "a.b.c\n",
        ] {
            assert!(shell_exports(bad).is_err());
        }
        assert!(shell_exports(&"a".repeat(16_385)).is_err());
    }

    /// Prevent credential transport to plaintext remote hosts or embedded URL credentials.
    /// Ngăn gửi credential tới remote HTTP hoặc URL có credential nhúng.
    #[test]
    fn login_url_contract() {
        for base in [
            "http://127.0.0.1:3300",
            "http://localhost:3300/",
            "http://[::1]:3300",
            "https://forge.example",
        ] {
            assert!(
                login_endpoint(base)
                    .unwrap()
                    .path()
                    .ends_with("/api/auth/login")
            );
        }
        for base in [
            "http://remote.example",
            "https://user:pass@forge.example",
            "https://forge.example?key=x",
            "https://forge.example#x",
        ] {
            assert!(login_endpoint(base).is_err());
        }
    }
}
