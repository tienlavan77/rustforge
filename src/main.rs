//! Starts the HTTP server or dispatches an explicit ForgeRust subprocess command.
//! Khởi động HTTP server hoặc chạy lệnh subprocess ForgeRust được chỉ định.

/// Dispatch explicit commands; only a bare server command enters HTTP startup directly.
/// Chạy lệnh tường minh; chỉ lệnh server không subcommand vào HTTP startup trực tiếp.
#[tokio::main]
async fn main() {
    use forgerust::cli::command::CliCommand;
    if let Some(command) = forgerust::cli::command::parse().command
        && !matches!(command, CliCommand::Server { command: None })
    {
        forgerust::cli::dispatcher::dispatch(command).await;
        return;
    }
    if let Err(error) = forgerust::bootstrap::startup::run().await {
        eprintln!("ForgeRust Server failed: {error}");
        std::process::exit(1);
    }
}
