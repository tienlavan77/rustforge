#[tokio::main]
async fn main() {
    if let Err(error) = forgerust::bootstrap::startup::run().await {
        eprintln!("ForgeRust Server failed: {error}");
        std::process::exit(1);
    }
}
