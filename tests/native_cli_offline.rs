//! Dedicated CLI test executable compiled with cfg(test); never an installable production backend.
//! Executable test CLI riêng compile cfg(test); không là backend production để cài đặt.

include!("../src/lib.rs");

/// Run the exact parser/native handler with a private loopback factory in this test artifact only.
/// Chạy parser/handler native chính xác với factory loopback private chỉ trong artifact test này.
#[tokio::main]
async fn main() {
    modules::agent::anthropic::offline_cli_fixture().await;
}
