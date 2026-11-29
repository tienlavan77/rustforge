use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString, rand_core::OsRng},
};

/// Hash mật khẩu bằng thuật toán Argon2id.
/// Hash a password using the Argon2id algorithm.
pub fn hash_password(password: &str) -> Result<String, String> {
    if password.is_empty() {
        return Err("Password cannot be empty".to_string());
    }

    // Tạo salt ngẫu nhiên bằng bộ sinh số an toàn của hệ điều hành.
    // Generate a random salt using the operating system's secure RNG.
    let salt = SaltString::generate(&mut OsRng);

    // Khởi tạo Argon2 với cấu hình mặc định của thư viện.
    // Initialize Argon2 using the library's default configuration.
    let argon2 = Argon2::default();

    // Hash mật khẩu và trả về chuỗi PHC chứa thuật toán, salt và hash.
    // Hash the password and return a PHC string containing algorithm, salt and hash.
    let password_hash = argon2
        .hash_password(password.as_bytes(), &salt)
        .map_err(|error| error.to_string())?;

    Ok(password_hash.to_string())
}

/// Xác minh mật khẩu với password hash đã lưu.
/// Verify a password against its stored password hash.
pub fn verify_password(password: &str, stored_hash: &str) -> Result<bool, String> {
    if password.is_empty() || stored_hash.is_empty() {
        return Ok(false);
    }

    // Phân tích chuỗi PHC đã lưu thành cấu trúc PasswordHash.
    // Parse the stored PHC string into a PasswordHash structure.
    let parsed_hash = PasswordHash::new(stored_hash).map_err(|error| error.to_string())?;

    // Xác minh mật khẩu bằng cấu hình thuật toán được lưu trong hash.
    // Verify the password using the algorithm configuration encoded in the hash.
    match Argon2::default().verify_password(password.as_bytes(), &parsed_hash) {
        Ok(()) => Ok(true),
        Err(argon2::password_hash::Error::Password) => Ok(false),
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::{hash_password, verify_password};

    /// Kiểm tra hash mật khẩu hợp lệ.
    /// Test hashing a valid password.
    #[test]
    fn hash_password_returns_valid_hash() {
        let password = "ForgeRust@2026";

        let result = hash_password(password);

        assert!(result.is_ok());

        let hash = result.unwrap();

        assert!(hash.starts_with("$argon2id$"));
    }

    /// Kiểm tra cùng mật khẩu tạo ra hai hash khác nhau.
    /// Test that hashing the same password produces different hashes.
    #[test]
    fn hash_password_generates_different_salts() {
        let password = "ForgeRust@2026";

        let first_hash = hash_password(password).unwrap();
        let second_hash = hash_password(password).unwrap();

        assert_ne!(first_hash, second_hash);
    }

    /// Kiểm tra xác minh mật khẩu chính xác.
    /// Test verifying the correct password.
    #[test]
    fn verify_password_returns_true_for_correct_password() {
        let password = "ForgeRust@2026";
        let hash = hash_password(password).unwrap();

        let result = verify_password(password, &hash);

        assert_eq!(result.unwrap(), true);
    }

    /// Kiểm tra xác minh mật khẩu không chính xác.
    /// Test verifying an incorrect password.
    #[test]
    fn verify_password_returns_false_for_incorrect_password() {
        let hash = hash_password("ForgeRust@2026").unwrap();

        let result = verify_password("WrongPassword@2026", &hash);

        assert_eq!(result.unwrap(), false);
    }

    /// Kiểm tra không cho phép hash mật khẩu rỗng.
    /// Test that empty passwords cannot be hashed.
    #[test]
    fn hash_password_rejects_empty_password() {
        let result = hash_password("");

        assert!(result.is_err());
    }

    /// Kiểm tra xử lý password hash không hợp lệ.
    /// Test handling an invalid password hash.
    #[test]
    fn verify_password_rejects_invalid_hash() {
        let result = verify_password("ForgeRust@2026", "this-is-not-a-valid-argon2-hash");

        assert!(result.is_err());
    }

    /// Kiểm tra mật khẩu rỗng khi xác minh.
    /// Test verifying an empty password.
    #[test]
    fn verify_password_rejects_empty_password() {
        let hash = hash_password("ForgeRust@2026").unwrap();

        let result = verify_password("", &hash);

        assert_eq!(result.unwrap(), false);
    }
}

/// Kiểm tra password hash thực tế trong database.
/// Verify a real password hash retrieved from the database.
pub fn verify_stored_password(password: &str, stored_hash: &str) -> Result<bool, String> {
    verify_password(password, stored_hash)
}
