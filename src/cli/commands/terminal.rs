//! Authenticated text chat with profile-backed HTTP requests and memory-only history.
//! Chat văn bản xác thực qua profile HTTP và lịch sử chỉ trong bộ nhớ.

use crate::modules::agent_profiles::chat::{ChatMessage, ChatRequest, ChatResponse};
use std::io::{self, BufRead, Write};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Authenticate once, select a profile and keep JWT/history only until the session closes.
/// Login một lần, chọn profile và chỉ giữ JWT/lịch sử đến khi đóng phiên.
pub async fn execute() -> Result<()> {
    println!("ForgeRust — đăng nhập để mở phiên chat.");
    let session_token = super::auth::session_token().await?;
    println!("✓ Đăng nhập thành công. Token được giữ trong phiên.");
    let base =
        std::env::var("FORGERUST_SERVER_URL").unwrap_or_else(|_| "http://127.0.0.1:3300".into());
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    writeln!(output, "Gõ ::quit để thoát. Chat chỉ văn bản, không tools.")?;
    let profile = loop {
        let Some(line) = prompt_line(&mut input, &mut output, "Agent profile ID> ")? else {
            return Ok(());
        };
        match line.trim().parse::<u64>() {
            Ok(id) if id > 0 => break id,
            _ => writeln!(output, "Nhập profile ID là số dương.")?,
        }
    };
    let url = format!(
        "{}/api/admin/agents/{profile}/chat",
        base.trim_end_matches('/')
    );
    let mut history: Vec<ChatMessage> = Vec::new();
    loop {
        let Some(message) = prompt_line(&mut input, &mut output, "Bạn> ")? else {
            return Ok(());
        };
        if message.trim().is_empty() {
            continue;
        }
        let mut candidate = history.clone();
        candidate.push(ChatMessage {
            role: "user".into(),
            content: message,
        });
        let request = ChatRequest {
            messages: candidate,
        };
        if request.validate().is_err() {
            writeln!(
                output,
                "Lịch sử quá lớn. Thoát và mở phiên mới để tiếp tục."
            )?;
            continue;
        }
        writeln!(output, "Đang chờ agent… (Ctrl+C để hủy lượt)")?;
        output.flush()?;
        let result = tokio::select! {
            result = chat_request(&client, &url, &session_token, &request) => result,
            _ = tokio::signal::ctrl_c() => {
                writeln!(output, "Đã dừng chờ lượt này.")?;
                continue;
            }
        };
        match result {
            Ok(reply) => {
                // Commit history only after a successful complete reply.
                // Chỉ ghi lịch sử sau response hoàn chỉnh thành công.
                history = request.messages;
                writeln!(output, "Agent> {}", reply.message)?;
                history.push(ChatMessage {
                    role: "assistant".into(),
                    content: reply.message,
                });
            }
            Err(error) => writeln!(output, "Chat failed: {error}")?,
        }
    }
}

/// Read one prompt line; EOF or ::quit closes without issuing another request.
/// Đọc một dòng prompt; EOF hoặc ::quit đóng phiên không gửi request tiếp.
fn prompt_line(
    input: &mut impl BufRead,
    output: &mut impl Write,
    prompt: &str,
) -> Result<Option<String>> {
    write!(output, "{prompt}")?;
    output.flush()?;
    let mut line = String::new();
    if input.read_line(&mut line)? == 0 || line.trim() == "::quit" {
        writeln!(output, "Đã thoát phiên.")?;
        return Ok(None);
    }
    Ok(Some(line.trim_end_matches(['\r', '\n']).to_owned()))
}

/// Await text chat without a client timeout or retries; never print upstream bodies on error.
/// Chờ chat không timeout client hoặc retry; không in body upstream khi lỗi.
async fn chat_request(
    client: &reqwest::Client,
    url: &str,
    token: &str,
    request: &ChatRequest,
) -> Result<ChatResponse> {
    let mut response = super::auth::authorized_send(client.post(url).json(request), token).await?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("HTTP {status} (401: đăng nhập lại; 404: kiểm tra profile ID)").into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if bytes.len().saturating_add(chunk.len()) > 1_048_576 {
            return Err("chat response exceeds limit".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    let reply: ChatResponse =
        serde_json::from_slice(&bytes).map_err(|_| "invalid chat response")?;
    if reply.message.trim().is_empty() {
        return Err("empty chat response".into());
    }
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Consume text as data and close on quit without reading following lines.
    /// Nhận text như dữ liệu và đóng khi quit, không đọc dòng sau.
    #[test]
    fn terminal_quit_and_input() {
        let mut input = io::Cursor::new("xin chào\n::quit\nignored\n".as_bytes());
        let mut output = Vec::new();
        assert_eq!(
            prompt_line(&mut input, &mut output, "Bạn> ").unwrap(),
            Some("xin chào".into())
        );
        assert!(
            prompt_line(&mut input, &mut output, "Bạn> ")
                .unwrap()
                .is_none()
        );
        assert!(!String::from_utf8(output).unwrap().contains("ignored"));
    }

    /// Close on EOF rather than spinning or issuing requests.
    /// Đóng khi EOF, không lặp vô hạn hoặc gửi request.
    #[test]
    fn terminal_eof() {
        assert!(
            prompt_line(&mut io::Cursor::new(b""), &mut Vec::new(), "Bạn> ")
                .unwrap()
                .is_none()
        );
    }
}
