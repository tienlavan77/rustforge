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
