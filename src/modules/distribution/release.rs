//! Maintainer release command delegates builds and publishing to GitHub Actions.
//! Lệnh release maintainer giao build và publish cho GitHub Actions.
use super::{REPOSITORY, Result};
use crate::modules::files::service::FileService;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    process::Command,
};

/// Limit automatic commits to source/distribution paths, excluding credentials and runtime data.
/// Giới hạn auto commit ở source/distribution, loại credential và dữ liệu runtime.
fn source_path(path: &str) -> bool {
    let allowed = [
        "src/",
        "tests/",
        "migrations/",
        "docs/",
        "scripts/",
        "installer/",
        ".github/",
        ".agents/",
    ];
    let root = [
        "Cargo.toml",
        "Cargo.lock",
        "build.rs",
        "README.md",
        ".gitignore",
        "rustfmt.toml",
        "LICENSE",
        "LICENSE.md",
    ];
    (root.contains(&path) || allowed.iter().any(|prefix| path.starts_with(prefix)))
        && !path.split('/').any(|part| {
            part == "target"
                || part == "__pycache__"
                || part.starts_with(".env") && part != ".env.example"
        })
        && !path.ends_with(".pem")
        && !path.ends_with(".key")
}

/// Read NUL-separated Git paths without shell interpolation.
/// Đọc path Git phân cách NUL không nội suy shell.
fn paths(args: &[&str]) -> Result<Vec<String>> {
    let output = Command::new("git").args(args).output()?;
    if !output.status.success() {
        return Err("Cannot inspect release source paths".into());
    }
    output
        .stdout
        .split(|b| *b == 0)
        .filter(|v| !v.is_empty())
        .map(|v| String::from_utf8(v.to_vec()).map_err(Into::into))
        .collect()
}

/// Accept GitHub URLs and SSH aliases only when SSH resolves to GitHub with the git user.
/// Nhận URL GitHub và SSH alias chỉ khi SSH resolve tới GitHub bằng user git.
fn release_remote(remote: &str) -> Result<bool> {
    let remote = remote.trim().trim_end_matches(".git");
    if [
        format!("https://github.com/{REPOSITORY}"),
        format!("git@github.com:{REPOSITORY}"),
        format!("ssh://git@github.com/{REPOSITORY}"),
    ]
    .contains(&remote.to_owned())
    {
        return Ok(true);
    }
    let Some((host, repo)) = remote.strip_prefix("git@").and_then(|v| v.split_once(':')) else {
        return Ok(false);
    };
    if repo != REPOSITORY
        || host.is_empty()
        || !host
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_'))
    {
        return Ok(false);
    }
    let resolved = Command::new("ssh")
        .args(["-G", &format!("git@{host}")])
        .output()?;
    let config = String::from_utf8(resolved.stdout)?;
    Ok(resolved.status.success()
        && config.lines().any(|l| l == "hostname github.com")
        && config.lines().any(|l| l == "user git"))
}

/// Synchronize the release version across manifests and lock package records.
/// Đồng bộ version phát hành giữa manifest và record package trong lock file.
///
/// Only the package version fields are changed; dependency versions and user configuration
/// remain untouched so a release command cannot silently rewrite the dependency graph.
/// Chỉ thay trường version của package; version dependency và cấu hình người dùng được giữ nguyên.
fn sync_release_versions(root: &Path, value: &str, write: bool) -> Result<Vec<PathBuf>> {
    let files = [
        root.join("Cargo.toml"),
        root.join("installer/Cargo.toml"),
        root.join("Cargo.lock"),
        root.join("installer/Cargo.lock"),
    ];
    let mut changed = Vec::new();
    for path in files {
        let relative = path
            .strip_prefix(root)
            .map_err(|_| "Release source path is outside project root")?
            .to_str()
            .ok_or("Release source path is not UTF-8")?;
        let original = String::from_utf8(FileService::read_release_source(root, relative)?)?;
        let updated = if path.ends_with("Cargo.toml") {
            sync_manifest_version(&original, value)?
        } else {
            sync_lock_package_version(
                &original,
                value,
                if path.ends_with("installer/Cargo.lock") {
                    "forgerust-installer"
                } else {
                    "forgerust"
                },
            )?
        };
        if updated != original {
            if write {
                FileService::write_release_source(root, relative, updated.as_bytes())?;
            }
            changed.push(path);
        }
    }
    Ok(changed)
}

/// Replace only the root package version before the manifest dependency sections.
/// Chỉ thay version package gốc trước các section dependency trong manifest.
fn sync_manifest_version(contents: &str, value: &str) -> Result<String> {
    let boundary = contents.find("\n[dependencies").unwrap_or(contents.len());
    let head = &contents[..boundary];
    let marker = "version = \"";
    let start = head
        .find(marker)
        .ok_or("Cargo manifest has no package version")?;
    let value_start = start + marker.len();
    let end = head[value_start..]
        .find('"')
        .map(|offset| value_start + offset)
        .ok_or("Cargo manifest has an invalid package version")?;
    let mut updated = contents.to_owned();
    updated.replace_range(value_start..end, value);
    Ok(updated)
}

/// Replace the version in one named package block of a Cargo lock file.
/// Thay version trong đúng block package của Cargo lock file.
fn sync_lock_package_version(contents: &str, value: &str, package: &str) -> Result<String> {
    let marker = format!("name = \"{package}\"");
    let package_start = contents
        .find(&marker)
        .ok_or_else(|| format!("Cargo.lock has no {package} package"))?;
    let version_marker = "version = \"";
    let version_start = contents[package_start..]
        .find(version_marker)
        .map(|offset| package_start + offset + version_marker.len())
        .ok_or_else(|| format!("Cargo.lock has no version for {package}"))?;
    let end = contents[version_start..]
        .find('"')
        .map(|offset| version_start + offset)
        .ok_or_else(|| format!("Cargo.lock has an invalid version for {package}"))?;
    let mut updated = contents.to_owned();
    updated.replace_range(version_start..end, value);
    Ok(updated)
}

/// Commit scoped sources and atomically push the branch and immutable release tag.
/// Commit source đúng phạm vi và push nguyên tử branch cùng tag release bất biến.
pub(crate) fn release(value: &str, dry_run: bool) -> Result<()> {
    super::manifest::version(value)?;
    let top = Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .output()?;
    if !top.status.success()
        || std::path::Path::new(String::from_utf8(top.stdout)?.trim()).canonicalize()?
            != std::env::current_dir()?.canonicalize()?
    {
        return Err("Run release at the Git repository root".into());
    }
    let root = std::env::current_dir()?;
    let synchronized = sync_release_versions(&root, value, !dry_run)?;
    for path in synchronized {
        println!("Release version synchronized: {}", path.display());
    }
    // Let Cargo parse its own manifest dialect, including multiline inline tables.
    // Để Cargo parse đúng dialect manifest, gồm inline table nhiều dòng.
    let metadata = Command::new("cargo")
        .args([
            "metadata",
            "--no-deps",
            "--format-version",
            "1",
            "--offline",
        ])
        .output()?;
    if !metadata.status.success() {
        return Err("Cargo cannot read release manifest".into());
    }
    let parsed: serde_json::Value = serde_json::from_slice(&metadata.stdout)?;
    let manifest = root.join("Cargo.toml");
    let package = parsed["packages"]
        .as_array()
        .and_then(|packages| {
            packages
                .iter()
                .find(|p| p["manifest_path"].as_str() == manifest.to_str())
        })
        .ok_or("Release manifest is not a Cargo package")?;
    if !dry_run && package["version"].as_str() != Some(value) {
        return Err("Cargo version does not match release".into());
    }
    let branch_output = Command::new("git")
        .args(["symbolic-ref", "--quiet", "--short", "HEAD"])
        .output()?;
    if !branch_output.status.success() {
        return Err("Release requires a named branch, not detached HEAD".into());
    }
    let branch = String::from_utf8(branch_output.stdout)?.trim().to_owned();
    let staged = paths(&["diff", "--cached", "--name-only", "-z"])?;
    if staged.iter().any(|p| !source_path(p)) {
        return Err(
            "Staged runtime/credential or unsupported paths; unstage them before release".into(),
        );
    }
    let mut changed: BTreeSet<String> = paths(&["diff", "HEAD", "--name-only", "-z"])?
        .into_iter()
        .collect();
    changed.extend(staged);
    changed.extend(paths(&[
        "ls-files",
        "--others",
        "--exclude-standard",
        "-z",
    ])?);
    let selected: Vec<_> = changed.iter().filter(|p| source_path(p)).cloned().collect();
    for path in &selected {
        println!("Release source: {path}");
    }
    for path in changed.iter().filter(|p| !source_path(p)) {
        println!("Excluded from release commit: {path}");
    }
    let tag = format!("v{value}");
    let existing = Command::new("git")
        .args(["rev-parse", "--verify", &format!("refs/tags/{tag}")])
        .output()?;
    if existing.status.success() {
        return Err("Release tag already exists; tags are never overwritten".into());
    }
    if !Command::new("gh")
        .args(["auth", "status"])
        .status()?
        .success()
    {
        return Err("GitHub maintainer authentication required".into());
    }
    let remote = Command::new("git")
        .args(["remote", "get-url", "origin"])
        .output()?;
    let remote_url = String::from_utf8(remote.stdout)?;
    if !remote.status.success() || !release_remote(&remote_url)? {
        return Err("Origin must point to the pinned ForgeRust repository".into());
    }
    println!(
        "Release {tag}: commit {} source paths, push branch {branch} and tag atomically",
        selected.len()
    );
    if dry_run {
        return Ok(());
    }
    if !selected.is_empty() {
        if !Command::new("git")
            .args(["add", "-A", "--"])
            .args(&selected)
            .status()?
            .success()
        {
            return Err("Cannot stage release sources".into());
        }
        let pending = Command::new("git")
            .args(["diff", "--cached", "--quiet"])
            .status()?;
        if !matches!(pending.code(), Some(0 | 1)) {
            return Err("Cannot inspect staged release changes".into());
        }
        if pending.code() == Some(1)
            && !Command::new("git")
                .args(["commit", "-m", &format!("Release ForgeRust {value}")])
                .status()?
                .success()
        {
            return Err("Release commit failed; inspect staged source before retrying".into());
        }
    }
    let head = Command::new("git").args(["rev-parse", "HEAD"]).output()?;
    if !head.status.success() {
        return Err("Cannot resolve release commit".into());
    }
    let sha = String::from_utf8(head.stdout)?.trim().to_owned();
    if !Command::new("git")
        .args(["tag", "-a", &tag, "-m", &format!("ForgeRust {value}"), &sha])
        .status()?
        .success()
    {
        return Err("Cannot create release tag".into());
    }
    if !Command::new("git")
        .args([
            "push",
            "--atomic",
            "origin",
            &format!("HEAD:refs/heads/{branch}"),
            &format!("refs/tags/{tag}"),
        ])
        .status()?
        .success()
    {
        return Err("Commit/tag retained locally; atomic branch/tag push failed. Resolve the cause and retry git push --atomic; do not overwrite the tag".into());
    }
    println!(
        "Release workflow triggered; publication is complete only after required CI jobs pass."
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Reject runtime/credential paths while accepting production source and installer metadata.
    /// Từ chối path runtime/credential và nhận source production cùng metadata installer.
    #[test]
    fn distribution_release_source_scope() {
        for path in [
            "src/lib.rs",
            "installer/Cargo.lock",
            "docs/relese-update/plan.md",
            ".github/workflows/release.yml",
        ] {
            assert!(source_path(path), "{path}");
        }
        for path in [
            ".env",
            "src/.env.local",
            "scripts/signing.pem",
            "docs/private.key",
            ".forgerust/messages/a.jsonl",
            "installer/target/app",
            "step7-tool-fixture.txt",
        ] {
            assert!(!source_path(path), "{path}");
        }
    }
}
