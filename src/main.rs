//! Starts the HTTP server or dispatches an explicit ForgeRust subprocess command.
//! Khởi động HTTP server hoặc chạy lệnh subprocess ForgeRust được chỉ định.

/// Dispatch worker subprocess arguments before entering normal HTTP server startup.
/// Xử lý tham số worker trước khi khởi động HTTP server như bình thường.
#[tokio::main]
async fn main() {
    use forgerust::cli::command::CliCommand;
    if let Some(command) = forgerust::cli::command::parse().command
        && !matches!(command, CliCommand::Server)
    {
        forgerust::cli::dispatcher::dispatch(command).await;
        return;
    }
    if let Err(error) = forgerust::bootstrap::startup::run().await {
        eprintln!("ForgeRust Server failed: {error}");
        std::process::exit(1);
    }
}
