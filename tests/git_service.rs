//! Integration checks for safe project-local Git initialization.
//! Kiểm thử tích hợp cho khởi tạo Git an toàn trong project.

use std::{fs, path::PathBuf};

use forgerust::modules::git::{error::GitError, model::GitInstallOptions, service::GitService};
use uuid::Uuid;

/// Create a disposable canonical project root for Git service tests.
/// Tạo project root canonical tạm thời cho test Git service.
fn test_root() -> PathBuf {
    let root = std::env::temp_dir().join(format!("forgerust-git-{}", Uuid::new_v4().simple()));
    fs::create_dir_all(&root).unwrap();
    fs::canonicalize(root).unwrap()
}

/// Remove a disposable Git project root after a test.
/// Xóa project root Git tạm thời sau test.
fn cleanup(root: &PathBuf) {
    let _ = fs::remove_dir_all(root);
}

/// Verify dry-run and confirmation prevent filesystem mutation.
/// Kiểm tra dry-run và thiếu confirmation không mutate filesystem.
#[tokio::test]
async fn git_install_requires_confirmation_and_supports_dry_run() {
    let root = test_root();
    let service = GitService::new(1, root.clone()).unwrap();
    let options = GitInstallOptions {
        remote: None,
        remote_name: "origin".into(),
        branch: None,
        dry_run: true,
        yes: false,
    };
    let result = service.install(&options).await.unwrap();
    assert_eq!(result.status, "ready_to_initialize");
    assert!(!result.mutated);
    assert!(!root.join(".git").exists());
    let mutating = GitInstallOptions {
        dry_run: false,
        ..options
    };
    assert!(matches!(
        service.install(&mutating).await,
        Err(GitError::ConfirmationRequired)
    ));
    cleanup(&root);
}

/// Verify real Git initialization is idempotent and remains project-local.
/// Kiểm tra git init thật idempotent và chỉ nằm trong project.
#[tokio::test]
async fn git_install_initializes_and_repeats_safely() {
    let root = test_root();
    let service = GitService::new(2, root.clone()).unwrap();
    let options = GitInstallOptions {
        remote: None,
        remote_name: "origin".into(),
        branch: Some("main".into()),
        dry_run: false,
        yes: true,
    };
    let first = service.install(&options).await.unwrap();
    assert_eq!(first.status, "initialized");
    assert!(first.mutated);
    assert!(root.join(".git").is_dir());
    let second = service.install(&options).await.unwrap();
    assert_eq!(second.status, "already_initialized");
    assert!(!second.mutated);
    cleanup(&root);
}

/// Verify credential-bearing and unsupported remote URLs are rejected before init.
/// Kiểm tra remote có credential hoặc scheme không hỗ trợ bị từ chối trước init.
#[tokio::test]
async fn git_install_rejects_unsafe_remote() {
    let root = test_root();
    let service = GitService::new(3, root.clone()).unwrap();
    let options = GitInstallOptions {
        remote: Some("https://user:secret@example.com/repo.git".into()),
        remote_name: "origin".into(),
        branch: None,
        dry_run: false,
        yes: true,
    };
    assert!(matches!(
        service.install(&options).await,
        Err(GitError::InvalidRemoteUrl)
    ));
    assert!(!root.join(".git").exists());
    cleanup(&root);
}

/// Verify worktree pointers and existing remote conflicts are never overwritten.
/// Kiểm tra worktree pointer và remote conflict không bao giờ bị ghi đè.
#[tokio::test]
async fn git_install_rejects_worktree_pointer_and_remote_conflict() {
    let root = test_root();
    fs::write(root.join(".git"), "gitdir: /outside/worktree").unwrap();
    let service = GitService::new(4, root.clone()).unwrap();
    let options = GitInstallOptions {
        remote: None,
        remote_name: "origin".into(),
        branch: None,
        dry_run: false,
        yes: true,
    };
    assert!(matches!(
        service.install(&options).await,
        Err(GitError::WorktreePointer)
    ));
    cleanup(&root);

    let root = test_root();
    let service = GitService::new(5, root.clone()).unwrap();
    let initial = GitInstallOptions {
        remote: Some("https://github.com/example/old.git".into()),
        remote_name: "origin".into(),
        branch: None,
        dry_run: false,
        yes: true,
    };
    service.install(&initial).await.unwrap();
    let replacement = GitInstallOptions {
        remote: Some("https://github.com/example/new.git".into()),
        ..initial
    };
    assert!(matches!(
        service.install(&replacement).await,
        Err(GitError::RemoteExists)
    ));
    cleanup(&root);
}
