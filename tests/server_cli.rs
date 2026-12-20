//! Offline lifecycle fixture for the CLI log viewer across detached server restarts.
//! Fixture lifecycle offline kiểm tra trình xem log CLI qua restart server nền.

/// Keep the original log viewer alive across restart, rotation and a viewer Ctrl+C.
/// Giữ trình xem log gốc qua restart, xoay file và Ctrl+C chỉ dừng trình xem.
#[test]
#[cfg(unix)]
fn server_logs_survive_restart() {
    let output = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/support/server_logs_cli.py"
        ))
        .arg(env!("CARGO_BIN_EXE_forgerust"))
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .output()
        .expect("run isolated server lifecycle fixture");
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
