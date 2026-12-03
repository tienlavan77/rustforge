//! Fault-injection acceptance for Git filesystem/database divergence.
//! Kiểm thử fault-injection cho divergence filesystem/database Git.

use std::{future::Future, path::PathBuf, pin::Pin};

use forgerust::modules::git::{
    error::GitError,
    model::{GitInstallOptions, ProjectGitIntegration},
    service::{GitMetadataStore, GitService},
};
use uuid::Uuid;

/// Deterministic metadata store that fails without touching the database.
/// Metadata store deterministic trả lỗi mà không chạm database.
struct FailingStore {
    project_id: u64,
}

impl GitMetadataStore for FailingStore {
    /// Inject a bounded persistence failure for the expected project.
    /// Inject lỗi persistence bounded cho project được kiểm tra.
    fn upsert<'a>(
        &'a self,
        metadata: ProjectGitIntegration,
    ) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>> {
        Box::pin(async move {
            assert_eq!(metadata.project_id, self.project_id);
            Err("metadata_persistence injected failure".into())
        })
    }
}

/// Verify Git succeeds on disk but injected metadata failure is reported safely.
/// Kiểm tra Git thành công trên disk nhưng lỗi metadata được báo an toàn.
#[tokio::test]
async fn git_install_reports_database_divergence_without_rollback() {
    let root =
        std::env::temp_dir().join(format!("forgerust-git-fault-{}", Uuid::new_v4().simple()));
    tokio::fs::create_dir_all(&root).await.unwrap();
    let root = std::fs::canonicalize(root).unwrap();
    let project_id = 77;
    let service = GitService::new(project_id, root.clone()).unwrap();
    let store = FailingStore { project_id };
    let options = GitInstallOptions {
        remote: None,
        remote_name: "origin".into(),
        branch: None,
        dry_run: false,
        yes: true,
    };
    let error = service
        .install_with_store(&options, &store)
        .await
        .unwrap_err();
    match error {
        GitError::Persistence(message) => {
            assert!(message.contains("metadata_persistence"));
            assert!(!message.contains("token"));
            assert!(!message.contains("password"));
        }
        other => panic!("unexpected error: {other}"),
    }
    assert!(root.join(".git").is_dir());
    let output = tokio::process::Command::new("git")
        .current_dir(&root)
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .await
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        std::fs::canonicalize(String::from_utf8_lossy(&output.stdout).trim()).unwrap(),
        root
    );
    tokio::fs::remove_dir_all(PathBuf::from(root))
        .await
        .unwrap();
}
