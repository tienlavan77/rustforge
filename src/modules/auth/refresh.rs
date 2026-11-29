use rand::{RngCore, rngs::OsRng};
use sha2::{Digest, Sha256};

/// Sinh Refresh Token ngẫu nhiên với entropy 256-bit.
/// Generate a cryptographically secure Refresh Token with 256-bit entropy.
pub fn generate_refresh_token() -> String {
    let mut bytes = [0_u8; 32];
    let mut rng = OsRng;

    rng.fill_bytes(&mut bytes);

    encode_hex(&bytes)
}

/// Tạo SHA-256 hash của Refresh Token để lưu vào database.
/// Generate a SHA-256 hash of the Refresh Token for database storage.
pub fn hash_refresh_token(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());

    encode_hex(&digest)
}

/// Chuyển dữ liệu bytes thành chuỗi hexadecimal.
/// Convert bytes into a hexadecimal string.
fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";

    let mut result = String::with_capacity(bytes.len() * 2);

    for byte in bytes {
        result.push(HEX[(byte >> 4) as usize] as char);
        result.push(HEX[(byte & 0x0f) as usize] as char);
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kiểm tra Refresh Token có độ dài 64 ký tự hex.
    /// Verify that a Refresh Token contains 64 hexadecimal characters.
    #[test]
    fn test_generate_refresh_token_length() {
        let token = generate_refresh_token();

        assert_eq!(token.len(), 64);
        assert!(token.chars().all(|c| c.is_ascii_hexdigit()));
    }

    /// Kiểm tra Refresh Token được sinh ngẫu nhiên.
    /// Verify that generated Refresh Tokens are random.
    #[test]
    fn test_generate_refresh_token_randomness() {
        let token_a = generate_refresh_token();
        let token_b = generate_refresh_token();

        assert_ne!(token_a, token_b);
    }

    /// Kiểm tra SHA-256 hash có độ dài 64 ký tự hex.
    /// Verify that SHA-256 hash contains 64 hexadecimal characters.
    #[test]
    fn test_hash_refresh_token_length() {
        let token = generate_refresh_token();
        let hash = hash_refresh_token(&token);

        assert_eq!(hash.len(), 64);
        assert!(hash.chars().all(|c| c.is_ascii_hexdigit()));
    }

    /// Kiểm tra cùng một token luôn tạo ra cùng một hash.
    /// Verify that the same token always produces the same hash.
    #[test]
    fn test_hash_refresh_token_is_deterministic() {
        let token = "forgerust-test-refresh-token";

        let hash_a = hash_refresh_token(token);
        let hash_b = hash_refresh_token(token);

        assert_eq!(hash_a, hash_b);
    }

    /// Kiểm tra token khác nhau tạo ra hash khác nhau.
    /// Verify that different tokens produce different hashes.
    #[test]
    fn test_different_tokens_produce_different_hashes() {
        let hash_a = hash_refresh_token("refresh-token-a");
        let hash_b = hash_refresh_token("refresh-token-b");

        assert_ne!(hash_a, hash_b);
    }

    /// Kiểm tra hash không giống token gốc.
    /// Verify that the hash is different from the original token.
    #[test]
    fn test_hash_is_not_original_token() {
        let token = generate_refresh_token();
        let hash = hash_refresh_token(&token);

        assert_ne!(token, hash);
    }
}
