//! Bounded scanner for global/project skill folders through FileService.
//! Scanner bounded cho thư mục skill global/project qua FileService.

use super::{
    error::SkillError,
    model::{ParsedSkill, SkillReferenceInput},
    parser::{parse_reference, parse_skill},
};
use crate::modules::files::service::FileService;
use std::path::Path;

/// Deterministic scanner result for one skill folder.
/// Kết quả scanner deterministic cho một thư mục skill.
#[derive(Debug)]
pub struct SkillScanItem {
    pub relative_path: String,
    pub parsed: Option<ParsedSkill>,
    pub error: Option<String>,
}

/// Scan skill files through the approved project FileService boundary.
/// Scan file skill qua boundary FileService được phê duyệt.
pub async fn scan(
    files: &FileService,
    project_id: u64,
    root: &Path,
) -> Result<Vec<SkillScanItem>, SkillError> {
    let service_root = files
        .directory_path(project_id, "")
        .await
        .map_err(|e| SkillError::Repository(e.to_string()))?;
    if root != service_root {
        return Err(SkillError::PathEscapesRoot);
    }
    scan_relative(files, project_id, "").await
}

/// Scan a bounded project-relative skill folder through FileService.
/// Quét thư mục skill tương đối trong project qua FileService.
pub async fn scan_relative(
    files: &FileService,
    project_id: u64,
    relative_root: &str,
) -> Result<Vec<SkillScanItem>, SkillError> {
    let entries = files
        .list_files_recursive(project_id, relative_root)
        .await
        .map_err(|e| SkillError::Repository(e.to_string()))?;
    let mut directories = std::collections::BTreeSet::new();
    for entry in entries {
        if entry.path == "SKILL.md" || entry.path.ends_with("/SKILL.md") {
            if let Some(parent) = Path::new(&entry.path).parent() {
                directories.insert(parent.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut result = Vec::new();
    for directory in directories.into_iter().take(256) {
        let skill_path = format!("{directory}/SKILL.md")
            .trim_start_matches("./")
            .to_string();
        let slug = Path::new(&directory)
            .file_name()
            .and_then(|v| v.to_str())
            .unwrap_or_default();
        let bytes = files
            .read_file(project_id, &skill_path)
            .await
            .map_err(|e| SkillError::Repository(e.to_string()))?
            .content;
        match parse_skill(slug, "SKILL.md", &bytes) {
            Ok(mut parsed) => {
                let mut references: Vec<SkillReferenceInput> = Vec::new();
                let reference_root = format!("{directory}/references");
                let reference_entries = files
                    .list_files_recursive(project_id, &reference_root)
                    .await
                    .map_err(|e| SkillError::Repository(e.to_string()))?;
                for entry in reference_entries.into_iter().take(256) {
                    if !entry.path.ends_with(".md") {
                        continue;
                    }
                    let content = files
                        .read_file(project_id, &entry.path)
                        .await
                        .map_err(|e| SkillError::Repository(e.to_string()))?
                        .content;
                    references.push(parse_reference(&entry.path, &content)?);
                }
                references.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
                parsed.references = references;
                result.push(SkillScanItem {
                    relative_path: directory,
                    parsed: Some(parsed),
                    error: None,
                });
            }
            Err(error) => result.push(SkillScanItem {
                relative_path: directory,
                parsed: None,
                error: Some(error.to_string()),
            }),
        }
    }
    Ok(result)
}

/// Scan an approved global root without using any project FileService.
/// Quét global root được phê duyệt mà không dùng FileService project.
pub async fn scan_global(root: &Path) -> Result<Vec<SkillScanItem>, SkillError> {
    let canonical = root
        .canonicalize()
        .map_err(|_| SkillError::PathEscapesRoot)?;
    let mut files = Vec::new();
    collect_global_files(&canonical, &canonical, &mut files)?;
    let mut result = Vec::new();
    let mut directories = std::collections::BTreeSet::new();
    for path in &files {
        if path.file_name().and_then(|v| v.to_str()) == Some("SKILL.md") {
            if let Some(parent) = path.parent() {
                directories.insert(parent.to_path_buf());
            }
        }
    }
    for directory in directories.into_iter().take(256) {
        let skill_path = directory.join("SKILL.md");
        let relative = skill_path
            .strip_prefix(&canonical)
            .map_err(|_| SkillError::PathEscapesRoot)?
            .to_string_lossy()
            .replace('\\', "/");
        let slug = directory
            .file_name()
            .and_then(|v| v.to_str())
            .unwrap_or_default();
        let bytes =
            std::fs::read(&skill_path).map_err(|e| SkillError::Repository(e.to_string()))?;
        match parse_skill(slug, "SKILL.md", &bytes) {
            Ok(mut parsed) => {
                let mut refs = Vec::new();
                let ref_dir = directory.join("references");
                if ref_dir.exists() {
                    for path in files.iter().filter(|p| p.starts_with(&ref_dir)).take(256) {
                        if path.extension().and_then(|v| v.to_str()) == Some("md") {
                            let content = std::fs::read(path)
                                .map_err(|e| SkillError::Repository(e.to_string()))?;
                            let rel = path
                                .strip_prefix(&canonical)
                                .map_err(|_| SkillError::PathEscapesRoot)?
                                .to_string_lossy()
                                .replace('\\', "/");
                            refs.push(parse_reference(&rel, &content)?);
                        }
                    }
                }
                refs.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
                parsed.references = refs;
                result.push(SkillScanItem {
                    relative_path: relative.trim_end_matches("/SKILL.md").to_string(),
                    parsed: Some(parsed),
                    error: None,
                });
            }
            Err(error) => result.push(SkillScanItem {
                relative_path: relative,
                parsed: None,
                error: Some(error.to_string()),
            }),
        }
    }
    Ok(result)
}

/// Recursively collect files while rejecting symlink escapes in the approved root.
/// Thu thập file đệ quy và từ chối symlink thoát khỏi root được phê duyệt.
fn collect_global_files(
    root: &Path,
    directory: &Path,
    output: &mut Vec<std::path::PathBuf>,
) -> Result<(), SkillError> {
    for entry in std::fs::read_dir(directory).map_err(|e| SkillError::Repository(e.to_string()))? {
        let entry = entry.map_err(|e| SkillError::Repository(e.to_string()))?;
        let path = entry.path();
        let meta =
            std::fs::symlink_metadata(&path).map_err(|e| SkillError::Repository(e.to_string()))?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_global_files(root, &path, output)?;
        } else if path.starts_with(root) {
            output.push(path);
        }
    }
    Ok(())
}
