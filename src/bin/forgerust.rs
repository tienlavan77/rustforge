//! Dispatch explicit CLI commands or open an authenticated interactive terminal.
//! Chạy command CLI tường minh hoặc mở terminal tương tác đã đăng nhập.

use forgerust::cli::{command, dispatcher};

/// Open the terminal session when invoked without a subcommand.
/// Mở phiên terminal khi gọi không có subcommand.
#[tokio::main]
async fn main() {
    match command::parse().command {
        Some(command) => dispatcher::dispatch(command).await,
        None => {
            if let Err(error) =
                forgerust::cli::commands::chat_session::execute(None, None, None).await
            {
                eprintln!("Terminal session failed: {error}");
                std::process::exit(1);
            }
        }
    }
}
