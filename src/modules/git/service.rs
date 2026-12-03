//! Safe project-root Git initialization through bounded subprocess calls.
//! Khởi tạo Git an toàn tại project root qua subprocess có giới hạn.

use std::{future::Future, path::PathBuf, pin::Pin, process::Stdio, time::Duration};

use tokio::{process::Command, time::timeout};
use url::Url;

use super::{
    error::GitError,
    model::{GitInstallOptions, GitInstallResult, ProjectGitIntegration},
};

/// Async persistence seam for verified Git metadata.
/// Boundary persistence bất đồng bộ cho metadata Git đã xác minh.
pub trait GitMetadataStore: Send + Sync {
    /// Persist metadata for one project without changing Git filesystem state.
    /// Lưu metadata cho một project mà không đổi trạng thái filesystem Git.
    fn upsert<'a>(
        &'a self,
        metadata: ProjectGitIntegration,
    ) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>>;
}

/// Derive a non-secret transport label from a validated remote URL.
/// Suy ra nhãn transport không bí mật từ remote URL đã kiểm tra.
pub fn transport_for_remote(remote: &str) -> Option<String> {
    if remote.starts_with("git@") {
        Some("ssh".into())
    } else if remote.starts_with("ssh://") {
        let parsed = Url::parse(remote).ok()?;
        (parsed.username() == "git" && parsed.password().is_none()).then(|| "ssh".into())
    } else if remote.starts_with("https://") {
        let parsed = Url::parse(remote).ok()?;
        (parsed.host_str().is_some() && parsed.username().is_empty() && parsed.password().is_none())
            .then(|| "https".into())
    } else {
        None
    }
}

/// Service that confines Git operations to one verified project root.
/// Service giới hạn mọi thao tác Git trong một project root đã xác minh.
#[derive(Debug, Clone)]
pub struct GitService {
    project_id: u64,
    root: PathBuf,
}

impl GitService {
    /// Create a Git service from a canonical project root.
    /// Tạo Git service từ project root canonical.
    pub fn new(project_id: u64, root: PathBuf) -> Result<Self, GitError> {
        if project_id == 0 || !root.is_absolute() {
            return Err(GitError::ProjectRoot(
                "project root must be canonical and absolute".into(),
            ));
        }
        Ok(Self { project_id, root })
    }

    /// Install project-local Git metadata without commit, push, or overwrite.
    /// Cài metadata Git trong project mà không commit, push hoặc ghi đè.
    pub async fn install(&self, options: &GitInstallOptions) -> Result<GitInstallResult, GitError> {
        self.install_files(options).await
    }

    /// Install Git files, verify them, then persist metadata through an injected store.
    /// Cài file Git, xác minh rồi lưu metadata qua store được inject.
    pub async fn install_with_store<S: GitMetadataStore>(
        &self,
        options: &GitInstallOptions,
        store: &S,
    ) -> Result<GitInstallResult, GitError> {
        let result = self.install_files(options).await?;
        if options.dry_run {
            return Ok(result);
        }
        let metadata = ProjectGitIntegration {
            project_id: self.project_id,
            remote_name: options.remote_name.clone(),
            repository_url: options.remote.clone(),
            transport: options.remote.as_deref().and_then(transport_for_remote),
            default_branch: options.branch.clone(),
            install_status: result.status.clone(),
            authentication_status: "not_checked".into(),
            identity_status: "not_checked".into(),
            github_account_id: None,
            github_username: None,
            github_email_verification_status: "not_checked".into(),
            last_verified_at: Some(chrono::Utc::now().naive_utc()),
        };
        store
            .upsert(metadata)
            .await
            .map_err(GitError::Persistence)?;
        Ok(result)
    }

    /// Execute only the filesystem Git workflow without metadata persistence.
    /// Chỉ thực thi workflow filesystem Git mà không persistence metadata.
    async fn install_files(
        &self,
        options: &GitInstallOptions,
    ) -> Result<GitInstallResult, GitError> {
        self.ensure_git_available().await?;
        self.validate_options(options)?;
        let git_path = self.root.join(".git");
        if tokio::fs::symlink_metadata(&git_path).await.is_ok() {
            let metadata = tokio::fs::symlink_metadata(&git_path).await?;
            if metadata.file_type().is_symlink() {
                return Err(GitError::GitMetadataSymlink);
            }
            if metadata.is_file() {
                return Err(GitError::WorktreePointer);
            }
            return self.inspect_existing(options).await;
        }
        if options.dry_run {
            return Ok(self.result("ready_to_initialize", false, options, false));
        }
        if !options.yes {
            return Err(GitError::ConfirmationRequired);
        }
        if let Some(branch) = options.branch.as_deref() {
            self.run_git(["init", "--quiet", "--initial-branch", branch])
                .await?;
        } else {
            self.run_git(["init", "--quiet"]).await?;
        }
        let top = self.run_git(["rev-parse", "--show-toplevel"]).await?;
        let canonical_top = std::fs::canonicalize(top.trim())?;
        if canonical_top != self.root {
            return Err(GitError::ProjectRoot(
                "Git top-level does not match project root".into(),
            ));
        }
        if let Some(remote) = options.remote.as_deref() {
            let args = ["remote", "add", options.remote_name.as_str(), remote];
            self.run_git(args).await.map_err(|error| match error {
                GitError::CommandFailed { .. } => GitError::RemoteExists,
                other => other,
            })?;
            let verified = self
                .run_git(["remote", "get-url", options.remote_name.as_str()])
                .await?;
            if verified.trim() != remote {
                return Err(GitError::CommandFailed {
                    operation: "remote verification".into(),
                    details: "configured remote did not match the requested URL".into(),
                });
            }
        }
        Ok(self.result("initialized", true, options, options.remote.is_some()))
    }

    /// Verify an existing repository and preserve its remote configuration.
    /// Xác minh repository đã có và giữ nguyên cấu hình remote.
    async fn inspect_existing(
        &self,
        options: &GitInstallOptions,
    ) -> Result<GitInstallResult, GitError> {
        let top = self.run_git(["rev-parse", "--show-toplevel"]).await?;
        if std::fs::canonicalize(top.trim())? != self.root {
            return Err(GitError::ProjectRoot(
                "existing Git top-level does not match project root".into(),
            ));
        }
        let existing_remote = self
            .run_git(["remote", "get-url", options.remote_name.as_str()])
            .await;
        if options.remote.is_some() && existing_remote.is_ok() {
            return Err(GitError::RemoteExists);
        }
        if let Some(remote) = options.remote.as_deref() {
            self.run_git(["remote", "add", options.remote_name.as_str(), remote])
                .await?;
            let verified = self
                .run_git(["remote", "get-url", options.remote_name.as_str()])
                .await?;
            if verified.trim() != remote {
                return Err(GitError::CommandFailed {
                    operation: "remote verification".into(),
                    details: "configured remote did not match the requested URL".into(),
                });
            }
        }
        Ok(self.result(
            "already_initialized",
            options.remote.is_some(),
            options,
            options.remote.is_some() || existing_remote.is_ok(),
        ))
    }

    /// Validate remote and branch input before filesystem mutation.
    /// Kiểm tra remote và branch trước khi mutate filesystem.
    fn validate_options(&self, options: &GitInstallOptions) -> Result<(), GitError> {
        if options.remote_name.is_empty()
            || options.remote_name.len() > 64
            || options
                .remote_name
                .contains(|c: char| c.is_whitespace() || c == '/')
        {
            return Err(GitError::InvalidRemoteName);
        }
        if let Some(remote) = options.remote.as_deref() {
            let parsed = Url::parse(remote).ok();
            let valid_https = parsed.as_ref().is_some_and(|url| {
                url.scheme() == "https"
                    && url.host_str().is_some()
                    && url.username().is_empty()
                    && url.password().is_none()
            });
            let valid_ssh = remote.starts_with("git@")
                || parsed.as_ref().is_some_and(|url| {
                    url.scheme() == "ssh" && url.username() == "git" && url.password().is_none()
                });
            if !valid_https && !valid_ssh {
                return Err(GitError::InvalidRemoteUrl);
            }
        }
        if options.branch.as_deref().is_some_and(|branch| {
            branch.is_empty() || branch.len() > 255 || branch.chars().any(|c| c.is_whitespace())
        }) {
            return Err(GitError::CommandFailed {
                operation: "branch validation".into(),
                details: "invalid branch name".into(),
            });
        }
        Ok(())
    }

    /// Verify that the Git executable is available without mutating the project.
    /// Kiểm tra executable Git tồn tại mà không mutate project.
    async fn ensure_git_available(&self) -> Result<(), GitError> {
        self.run_git(["--version"])
            .await
            .map(|_| ())
            .map_err(|_| GitError::GitUnavailable)
    }

    /// Run a bounded Git subprocess in the verified project root.
    /// Chạy subprocess Git bounded trong project root đã xác minh.
    async fn run_git<const N: usize>(&self, args: [&str; N]) -> Result<String, GitError> {
        let child = Command::new("git")
            .current_dir(&self.root)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|_| GitError::GitUnavailable)?;
        let output = timeout(Duration::from_secs(10), child.wait_with_output())
            .await
            .map_err(|_| GitError::CommandTimedOut {
                operation: "command".into(),
            })??;
        if !output.status.success() {
            return Err(GitError::CommandFailed {
                operation: "command".into(),
                details: String::from_utf8_lossy(&output.stderr)
                    .chars()
                    .take(512)
                    .collect(),
            });
        }
        Ok(String::from_utf8_lossy(&output.stdout)
            .chars()
            .take(512)
            .collect())
    }

    /// Build redacted installation evidence for the CLI.
    /// Tạo evidence cài đặt đã loại thông tin nhạy cảm cho CLI.
    fn result(
        &self,
        status: &str,
        mutated: bool,
        options: &GitInstallOptions,
        remote_configured: bool,
    ) -> GitInstallResult {
        GitInstallResult {
            project_id: self.project_id,
            root: self.root.display().to_string(),
            status: status.into(),
            git_dir: ".git".into(),
            remote_configured,
            remote_name: options.remote.as_ref().map(|_| options.remote_name.clone()),
            branch: options.branch.clone(),
            mutated,
        }
    }
}
