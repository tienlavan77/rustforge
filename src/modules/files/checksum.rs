//! SHA-256 checksum helpers for optimistic file concurrency control.
//! Các helper checksum SHA-256 cho cơ chế kiểm soát đồng thời file.

use sha2::{Digest, Sha256};

/// Calculate a stable SHA-256 checksum string for file content.
/// Tính chuỗi checksum SHA-256 ổn định cho nội dung file.
pub fn calculate(content: &[u8]) -> String {
    let digest = Sha256::digest(content);
    format!("sha256:{digest:x}")
}
