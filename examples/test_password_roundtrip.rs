use forgerust::shared::security::password::{hash_password, verify_password};

/// Kiểm tra hash và verify trong cùng một tiến trình.
/// Test hashing and verification in the same process.
fn main() {
    let password = r"ForgeRust$2026!";

    let hash = hash_password(password).expect("Password hashing failed");

    println!("Hash generated successfully.");

    match verify_password(password, &hash) {
        Ok(true) => println!("ROUNDTRIP_MATCH"),
        Ok(false) => println!("ROUNDTRIP_MISMATCH"),
        Err(error) => println!("VERIFY_ERROR: {error}"),
    }
}
