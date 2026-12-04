//! Source boundary tests for global and project skill locators.
//! Kiểm thử boundary source cho locator skill global và project.

use forgerust::modules::skills::source_loader::{configured_global_root, load_global};
use std::{fs, path::PathBuf};

/// Reject traversal and absolute paths before any source read.
/// Từ chối traversal và path absolute trước khi đọc source.
#[tokio::test]
async fn global_source_rejects_unsafe_paths() {
    let root = std::env::temp_dir();
    assert!(load_global(&root, "../outside/SKILL.md").await.is_err());
    assert!(load_global(&root, "/outside/SKILL.md").await.is_err());
}

/// Return an explicit unavailable state when no global root is configured.
/// Trả trạng thái unavailable rõ ràng khi chưa cấu hình global root.
#[test]
fn global_root_requires_configuration() {
    if std::env::var("FORGERUST_GLOBAL_SKILLS_ROOT").is_err() {
        assert!(configured_global_root().is_err());
    }
}

/// Read a real global SKILL.md from the production environment configuration path.
/// Đọc SKILL.md global thật qua path cấu hình production.
#[tokio::test]
async fn configured_global_root_loads_real_skill_file() {
    let root = std::env::temp_dir().join(format!(
        "forgerust-global-{}",
        uuid::Uuid::new_v4().simple()
    ));
    fs::create_dir_all(root.join("demo")).unwrap();
    fs::write(root.join("demo/SKILL.md"), b"global skill").unwrap();
    let previous = std::env::var_os("FORGERUST_GLOBAL_SKILLS_ROOT");
    unsafe {
        std::env::set_var("FORGERUST_GLOBAL_SKILLS_ROOT", &root);
    }
    let configured = configured_global_root().unwrap();
    let bytes = load_global(&configured, "demo/SKILL.md").await.unwrap();
    assert_eq!(bytes, b"global skill");
    unsafe {
        match previous {
            Some(value) => std::env::set_var("FORGERUST_GLOBAL_SKILLS_ROOT", value),
            None => std::env::remove_var("FORGERUST_GLOBAL_SKILLS_ROOT"),
        }
    }
    fs::remove_dir_all(PathBuf::from(root)).unwrap();
}

/// Reject a symlinked global skill file that escapes the configured root.
/// Từ chối file skill global symlink thoát khỏi root cấu hình.
#[cfg(unix)]
#[tokio::test]
async fn global_source_rejects_symlink_escape() {
    use std::os::unix::fs::symlink;
    let root = std::env::temp_dir().join(format!(
        "forgerust-global-link-{}",
        uuid::Uuid::new_v4().simple()
    ));
    fs::create_dir_all(root.join("demo")).unwrap();
    let outside = root
        .parent()
        .unwrap()
        .join(format!("outside-{}.md", uuid::Uuid::new_v4().simple()));
    fs::write(&outside, b"outside").unwrap();
    symlink(&outside, root.join("demo/SKILL.md")).unwrap();
    assert!(load_global(&root, "demo/SKILL.md").await.is_err());
    let _ = fs::remove_file(outside);
    let _ = fs::remove_dir_all(root);
}
