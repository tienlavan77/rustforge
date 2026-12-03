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
    /// Inspect user SSH configuration without reading private keys or mutating host files.
    /// Kiểm tra cấu hình SSH user mà không đọc private key hoặc sửa file host.
    pub async fn inspect_user_ssh(&self) -> Result<String, GitError> {
        let home = std::env::var_os("HOME")
            .ok_or_else(|| GitError::ProjectRoot("HOME is not set".into()))?;
        let ssh_dir = PathBuf::from(home).join(".ssh");
        let config = ssh_dir.join("config");
        if !config.exists() {
            return Err(GitError::CommandFailed {
                operation: "SSH config inspection".into(),
                details: "~/.ssh/config was not found".into(),
            });
        }
        let content = tokio::fs::read_to_string(&config).await?;
        let alias = ssh_alias_for_host(&content, "github.com");
        if alias.is_none() {
            return Err(GitError::CommandFailed {
                operation: "SSH config inspection".into(),
                details: "Host github.com was not configured".into(),
            });
        }
        let known_hosts = ssh_dir.join("known_hosts");
        if !known_hosts.exists() {
            return Err(GitError::CommandFailed {
                operation: "SSH config inspection".into(),
                details: "~/.ssh/known_hosts was not found".into(),
            });
        }
        self.configure_user_ssh().await?;
        Ok(format!(
            "SSH alias {} resolved from {}",
            alias.unwrap(),
            config.display()
        ))
    }

    /// Configure this repository to use the user's read-only SSH config file.
    /// Cấu hình repository dùng file SSH config read-only của user.
    pub async fn configure_user_ssh(&self) -> Result<(), GitError> {
        let home = std::env::var_os("HOME")
            .ok_or_else(|| GitError::ProjectRoot("HOME is not set".into()))?;
        let config = PathBuf::from(home).join(".ssh/config");
        if !config.is_file() {
            return Err(GitError::CommandFailed {
                operation: "SSH config".into(),
                details: "~/.ssh/config was not found".into(),
            });
        }
        let command = format!("ssh -F {}", config.display());
        self.run_git(["config", "core.sshCommand", command.as_str()])
            .await?;
        let content = tokio::fs::read_to_string(&config).await?;
        let alias =
            ssh_alias_for_host(&content, "github.com").ok_or_else(|| GitError::CommandFailed {
                operation: "SSH config".into(),
                details: "no alias maps to github.com".into(),
            })?;
        let instead_of = "git@github.com:";
        let replacement = format!("git@{alias}:");
        let key = format!("url.{replacement}.insteadOf");
        self.run_git(["config", key.as_str(), instead_of]).await?;
        Ok(())
    }
    /// Return the verified project root for safe user-facing progress output.
    /// Trả project root đã xác minh cho progress output an toàn.
    pub fn root_for_display(&self) -> &str {
        self.root.to_str().unwrap_or("<invalid-root>")
    }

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
        self.install_with_store_progress(options, store, |_| {})
            .await
    }

    /// Install Git metadata while reporting each workflow stage to the caller.
    /// Cài metadata Git và báo từng giai đoạn workflow cho caller.
    pub async fn install_with_store_progress<S, P>(
        &self,
        options: &GitInstallOptions,
        store: &S,
        progress: P,
    ) -> Result<GitInstallResult, GitError>
    where
        S: GitMetadataStore,
        P: Fn(&str) + Sync,
    {
        let result = self.install_files_progress(options, &progress).await?;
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
        progress("✓ Persisted verified Git metadata");
        Ok(result)
    }

    /// Execute only the filesystem Git workflow without metadata persistence.
    /// Chỉ thực thi workflow filesystem Git mà không persistence metadata.
    async fn install_files(
        &self,
        options: &GitInstallOptions,
    ) -> Result<GitInstallResult, GitError> {
        self.install_files_progress(options, &|_| {}).await
    }

    /// Execute the Git filesystem workflow and emit bounded progress messages.
    /// Thực thi workflow filesystem Git và phát message tiến trình bounded.
    async fn install_files_progress<P: Fn(&str) + Sync>(
        &self,
        options: &GitInstallOptions,
        progress: &P,
    ) -> Result<GitInstallResult, GitError> {
        self.ensure_git_available().await?;
        progress("✓ Git executable available");
        self.validate_options(options)?;
        progress("✓ Git options validated");
        let git_path = self.root.join(".git");
        if tokio::fs::symlink_metadata(&git_path).await.is_ok() {
            let metadata = tokio::fs::symlink_metadata(&git_path).await?;
            if metadata.file_type().is_symlink() {
                return Err(GitError::GitMetadataSymlink);
            }
            if metadata.is_file() {
                return Err(GitError::WorktreePointer);
            }
            progress("✓ Existing .git metadata found");
            return self.inspect_existing_progress(options, progress).await;
        }
        if options.dry_run {
            progress("✓ Dry-run complete; no Git or database mutation performed");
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
        progress("✓ Git metadata initialized");
        let top = self.run_git(["rev-parse", "--show-toplevel"]).await?;
        let canonical_top = std::fs::canonicalize(top.trim())?;
        if canonical_top != self.root {
            return Err(GitError::ProjectRoot(
                "Git top-level does not match project root".into(),
            ));
        }
        progress("✓ Canonical Git root verified");
        if let Some(remote) = options.remote.as_deref() {
            if transport_for_remote(remote).as_deref() == Some("ssh") {
                self.configure_user_ssh().await?;
            }
            let args = ["remote", "add", options.remote_name.as_str(), remote];
            self.run_git(args).await.map_err(|error| match error {
                GitError::CommandFailed { .. } => GitError::RemoteExists,
                other => other,
            })?;
            progress("✓ Requested remote added");
            let verified = self
                .run_git(["remote", "get-url", options.remote_name.as_str()])
                .await?;
            if verified.trim() != remote {
                return Err(GitError::CommandFailed {
                    operation: "remote verification".into(),
                    details: "configured remote did not match the requested URL".into(),
                });
            }
            progress("✓ Configured remote verified");
        }
        Ok(self.result("initialized", true, options, options.remote.is_some()))
    }

    /// Verify an existing repository while reporting root and remote checks.
    /// Xác minh repository hiện có và báo kiểm tra root/remote.
    async fn inspect_existing_progress<P: Fn(&str) + Sync>(
        &self,
        options: &GitInstallOptions,
        progress: &P,
    ) -> Result<GitInstallResult, GitError> {
        let top = self.run_git(["rev-parse", "--show-toplevel"]).await?;
        if std::fs::canonicalize(top.trim())? != self.root {
            return Err(GitError::ProjectRoot(
                "existing Git top-level does not match project root".into(),
            ));
        }
        progress("✓ Existing repository root verified");
        let existing_remote = self
            .run_git(["remote", "get-url", options.remote_name.as_str()])
            .await;
        if options.remote.is_some() && existing_remote.is_ok() {
            return Err(GitError::RemoteExists);
        }
        if let Some(remote) = options.remote.as_deref() {
            if transport_for_remote(remote).as_deref() == Some("ssh") {
                self.configure_user_ssh().await?;
            }
            self.run_git(["remote", "add", options.remote_name.as_str(), remote])
                .await?;
            progress("✓ Requested remote added");
            let verified = self
                .run_git(["remote", "get-url", options.remote_name.as_str()])
                .await?;
            if verified.trim() != remote {
                return Err(GitError::CommandFailed {
                    operation: "remote verification".into(),
                    details: "configured remote did not match the requested URL".into(),
                });
            }
            progress("✓ Configured remote verified");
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

/// Resolve an SSH alias whose HostName matches a concrete host.
/// Tìm SSH alias có HostName khớp host cụ thể.
fn ssh_alias_for_host(config: &str, hostname: &str) -> Option<String> {
    let mut aliases = Vec::new();
    for line in config.lines().map(str::trim) {
        let mut parts = line.split_whitespace();
        let Some(keyword) = parts.next() else {
            continue;
        };
        match keyword.to_ascii_lowercase().as_str() {
            "host" => {
                aliases = parts
                    .filter(|part| !part.contains('*') && !part.contains('?'))
                    .map(str::to_string)
                    .collect()
            }
            "hostname"
                if parts
                    .next()
                    .is_some_and(|value| value.eq_ignore_ascii_case(hostname)) =>
            {
                return aliases.first().cloned();
            }
            _ => {}
        }
    }
    None
}
