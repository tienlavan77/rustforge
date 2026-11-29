use forgerust::shared::security::password::hash_password;
use rpassword::prompt_password;

fn main() {
    // Nhập mật khẩu không hiển thị trên terminal.
    let password = prompt_password("Enter new password: ").expect("Cannot read password");

    // Xác nhận mật khẩu.
    let confirmation = prompt_password("Confirm password: ").expect("Cannot read confirmation");

    if password != confirmation {
        eprintln!("Password confirmation does not match");
        std::process::exit(1);
    }

    // Tạo Argon2id hash.
    let hash = hash_password(&password).expect("Password hashing failed");

    println!("Password hash:\n{hash}");
}
