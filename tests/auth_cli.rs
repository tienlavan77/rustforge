//! Offline PTY integration for masked CLI login and calling-shell JWT exports.
//! Integration PTY offline cho login CLI che password và export JWT vào shell gọi.

/// Exercise success, failure, redirect and cancellation using a synthetic loopback server.
/// Kiểm tra thành công, lỗi, redirect và hủy với server loopback tổng hợp.
#[test]
#[cfg(unix)]
fn auth_login_pty() {
    let output = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/support/auth_login_pty.py"
        ))
        .arg(env!("CARGO_BIN_EXE_forgerust"))
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .output()
        .expect("run Python PTY fixture");
    assert!(
        output.status.success(),
        "PTY login fixture failed: {} {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Refresh expired tokens across fresh/concurrent CLI processes using only loopback fixtures.
/// Refresh token hết hạn qua process CLI mới/đồng thời, chỉ dùng fixture loopback.
#[test]
#[cfg(unix)]
fn auth_refresh_cli() {
    let output = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/support/auth_refresh_cli.py"
        ))
        .arg(env!("CARGO_BIN_EXE_forgerust"))
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .output()
        .expect("run refresh CLI fixture");
    assert!(
        output.status.success(),
        "refresh fixture failed: {} {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
