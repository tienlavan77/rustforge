use clap::CommandFactory;
use forgerust::cli::command;
use forgerust::cli::dispatcher;

#[tokio::main]
async fn main() {
    let cli = command::parse();

    match cli.command {
        Some(command) => {
            dispatcher::dispatch(command).await;
        }
        None => {
            let mut cmd = command::Cli::command();
            cmd.print_help().expect("Failed to print help");
            println!();
        }
    }
}
