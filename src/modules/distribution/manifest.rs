//! Signed manifest validation and bounded HTTPS artifact downloads.
//! Xác minh manifest có chữ ký và tải artifact HTTPS có giới hạn.
use super::{PUBLIC_KEY, Result};
use crate::modules::files::{checksum, distribution::atomic};
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Manifest {
    pub schema_version: u8,
    pub version: String,
    pub target: String,
    pub commit: String,
    pub schema_sha256: String,
    pub files: Vec<Artifact>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Artifact {
    pub name: String,
    pub bytes: u64,
    pub sha256: String,
}
/// Validate a release identifier before it can enter any path or URL.
/// Kiểm tra version trước khi dùng trong path hoặc URL.
pub(crate) fn version(value: &str) -> Result<semver::Version> {
    let v = semver::Version::parse(value)?;
    if v.to_string() != value || !v.build.is_empty() || value.len() > 64 {
        return Err("Invalid canonical release version".into());
    }
    Ok(v)
}
/// Return the only production target currently supported by the process manager.
/// Trả target production duy nhất hiện được process manager hỗ trợ.
pub(crate) fn target() -> Result<&'static str> {
    if std::env::consts::OS != "linux" || std::env::consts::ARCH != "x86_64" {
        return Err("This release supports Linux x86_64 only".into());
    }
    Ok("x86_64-unknown-linux-gnu")
}
/// Verify exact bytes using OpenSSL's established Ed25519 implementation before parsing JSON.
/// Xác minh byte chính xác bằng Ed25519 OpenSSL trước khi parse JSON.
pub(crate) fn verify(dir: &Path, bytes: &[u8], signature: &[u8], key: &str) -> Result<Manifest> {
    if key.is_empty() {
        return Err(
            "Release trust key is missing from this build; no artifact was executed".into(),
        );
    }
    if bytes.len() > 65536 || signature.len() != 64 {
        return Err("Invalid signed manifest size".into());
    }
    atomic(&dir.join("manifest.json"), bytes, 0o600)?;
    atomic(&dir.join("manifest.sig"), signature, 0o600)?;
    atomic(&dir.join("release-key.pem"), key.as_bytes(), 0o600)?;
    let result = Command::new("openssl")
        .args(["pkeyutl", "-verify", "-pubin", "-rawin", "-inkey"])
        .arg(dir.join("release-key.pem"))
        .arg("-in")
        .arg(dir.join("manifest.json"))
        .arg("-sigfile")
        .arg(dir.join("manifest.sig"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if !result.success() {
        return Err("Release manifest signature verification failed".into());
    }
    let manifest: Manifest = serde_json::from_slice(bytes)?;
    manifest.validate()?;
    Ok(manifest)
}
impl Manifest {
    /// Reject ambiguous layouts and noncanonical hashes before selecting executable paths.
    /// Từ chối layout mơ hồ và hash không canonical trước khi chọn executable.
    fn validate(&self) -> Result<()> {
        version(&self.version)?;
        let hash = |v: &str| {
            v.len() == 71
                && v.starts_with("sha256:")
                && v[7..]
                    .bytes()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        };
        if self.schema_version != 1
            || self.target != target()?
            || self.commit.len() != 40
            || !self.commit.bytes().all(|c| c.is_ascii_hexdigit())
            || !hash(&self.schema_sha256)
            || self.files.len() != 2
        {
            return Err("Unsupported release manifest".into());
        }
        for name in ["forgerust", "forgerust-server"] {
            let files: Vec<_> = self.files.iter().filter(|f| f.name == name).collect();
            if files.len() != 1
                || files[0].bytes == 0
                || files[0].bytes > 1_073_741_824
                || !hash(&files[0].sha256)
            {
                return Err("Invalid release executable manifest".into());
            }
        }
        Ok(())
    }
    /// Recheck installed binaries against authenticated manifest before rollback or execution.
    /// Kiểm tra lại binary đã cài theo manifest xác thực trước rollback hoặc chạy.
    pub(crate) fn verify_files(&self, dir: &Path) -> Result<()> {
        for file in &self.files {
            let path = dir.join(&file.name);
            let metadata = std::fs::symlink_metadata(&path)?;
            if !metadata.is_file()
                || metadata.file_type().is_symlink()
                || metadata.len() != file.bytes
            {
                return Err("Installed executable size/type mismatch".into());
            }
            if checksum::calculate(&std::fs::read(path)?) != file.sha256 {
                return Err("Installed executable checksum mismatch".into());
            }
        }
        Ok(())
    }
}
/// Download one bounded HTTPS resource, accepting redirects only over HTTPS.
/// Tải tài nguyên HTTPS bounded, chỉ cho redirect qua HTTPS.
pub(crate) async fn download(url: &str, limit: usize) -> Result<Vec<u8>> {
    let url = url::Url::parse(url)?;
    if url.scheme() != "https" {
        return Err("Release download requires HTTPS".into());
    }
    let client = reqwest::Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(600))
        .connect_timeout(Duration::from_secs(15))
        .user_agent("ForgeRust-updater")
        .build()?;
    let mut response = client.get(url).send().await?.error_for_status()?;
    if response
        .content_length()
        .is_some_and(|size| size > limit as u64)
    {
        return Err("Release resource exceeds limit".into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if bytes.len().saturating_add(chunk.len()) > limit {
            return Err("Release resource exceeds limit".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
/// Verify a stored signed manifest without changing the release directory.
/// Xác minh manifest đã lưu, không thay đổi thư mục release.
pub(crate) fn installed(dir: &Path, scratch: &Path) -> Result<Manifest> {
    let bytes = std::fs::read(dir.join("manifest.json"))?;
    let sig = std::fs::read(dir.join("manifest.sig"))?;
    let manifest = verify(scratch, &bytes, &sig, PUBLIC_KEY)?;
    manifest.verify_files(dir)?;
    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Authenticate a valid fixture and reject altered bytes before any artifact runs.
    /// Xác thực fixture hợp lệ và từ chối byte bị đổi trước khi chạy artifact.
    #[test]
    fn distribution_signature_and_manifest_guards() {
        let root = std::env::temp_dir().join(format!("fr-signature-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&root).unwrap();
        let key = root.join("private.pem");
        assert!(
            Command::new("openssl")
                .args(["genpkey", "-algorithm", "Ed25519", "-out"])
                .arg(&key)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .unwrap()
                .success()
        );
        let public = Command::new("openssl")
            .args(["pkey", "-in"])
            .arg(&key)
            .arg("-pubout")
            .output()
            .unwrap();
        let public = String::from_utf8(public.stdout).unwrap();
        let value = Manifest {
            schema_version: 1,
            version: "1.0.0".into(),
            target: target().unwrap().into(),
            commit: "a".repeat(40),
            schema_sha256: format!("sha256:{}", "a".repeat(64)),
            files: ["forgerust", "forgerust-server"]
                .into_iter()
                .map(|name| Artifact {
                    name: name.into(),
                    bytes: 1,
                    sha256: checksum::calculate(b"x"),
                })
                .collect(),
        };
        let bytes = serde_json::to_vec(&value).unwrap();
        atomic(&root.join("source.json"), &bytes, 0o600).unwrap();
        assert!(
            Command::new("openssl")
                .args(["pkeyutl", "-sign", "-rawin", "-inkey"])
                .arg(&key)
                .arg("-in")
                .arg(root.join("source.json"))
                .arg("-out")
                .arg(root.join("source.sig"))
                .status()
                .unwrap()
                .success()
        );
        let signature = std::fs::read(root.join("source.sig")).unwrap();
        assert!(verify(&root, &bytes, &signature, &public).is_ok());
        let mut tampered = bytes.clone();
        tampered.push(b' ');
        assert!(verify(&root, &tampered, &signature, &public).is_err());
        assert!(verify(&root, &bytes, &signature, "").is_err());
        let mut wrong = value;
        wrong.files[0].name = "../evil".into();
        assert!(wrong.validate().is_err());
        assert!(version("../1.0.0").is_err());
        assert!(version("01.0.0").is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
