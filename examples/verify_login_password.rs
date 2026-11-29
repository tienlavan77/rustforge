use forgerust::shared::security::password::verify_password;
use sqlx::mysql::MySqlPoolOptions;

/// Kiểm tra password của user từ MariaDB.
/// Verify a user's password against the hash stored in MariaDB.
#[tokio::main]
async fn main() {
    // Đọc DATABASE_URL từ môi trường.
    // Read DATABASE_URL from environment.
    let database_url = std::env::var("DATABASE_URL").expect("DATABASE_URL is required");

    // Nhận username từ command line.
    // Read username from command line.
    let username = std::env::args()
        .nth(1)
        .expect("Usage: cargo run --example verify_login_password -- <username>");

    // Nhập password ẩn, không hiển thị trên terminal.
    // Read password without echoing it to the terminal.
    let password = rpassword::prompt_password("Password: ").expect("Failed to read password");

    // Kết nối MariaDB.
    // Connect to MariaDB.
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&database_url)
        .await
        .expect("Database connection failed");

    // Lấy password hash theo username.
    // Retrieve the stored password hash by username.
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE username = ?")
        .bind(&username)
        .fetch_one(&pool)
        .await
        .expect("User not found");

    // Xác minh password với Argon2id.
    // Verify password using Argon2id.
    match verify_password(&password, &hash) {
        Ok(true) => println!("PASSWORD_MATCH"),
        Ok(false) => println!("PASSWORD_MISMATCH"),
        Err(error) => {
            eprintln!("HASH_VERIFICATION_ERROR: {error}");
        }
    }

    // Đóng kết nối database.
    // Close the database connection.
    pool.close().await;
}
