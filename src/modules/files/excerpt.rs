//! Parser and matcher for the project-local `.forgerust/excerpt` policy file.
//! Parser và bộ matcher cho file policy `.forgerust/excerpt` của project.

use super::{error::FileServiceError, model::ExcerptPattern};

/// Parse validated excerpt patterns from UTF-8 text.
/// Parse các pattern excerpt hợp lệ từ nội dung UTF-8.
pub fn parse(content: &str) -> Result<Vec<ExcerptPattern>, FileServiceError> {
    content
        .lines()
        .filter_map(|line| {
            let pattern = line.trim();
            if pattern.is_empty() || pattern.starts_with('#') {
                return None;
            }
            Some(validate(pattern).map(|pattern| ExcerptPattern { pattern }))
        })
        .collect()
}

/// Validate one relative excerpt pattern.
/// Kiểm tra một pattern excerpt relative.
pub fn validate(pattern: &str) -> Result<String, FileServiceError> {
    if pattern.is_empty()
        || pattern.len() > 1024
        || pattern.starts_with('/')
        || pattern.contains('\0')
        || pattern.chars().any(char::is_control)
    {
        return Err(FileServiceError::InvalidExcerptPattern(pattern.to_string()));
    }
    let clean = pattern.trim_end_matches('/');
    if clean.is_empty() || clean.split('/').any(|part| part == "..") {
        return Err(FileServiceError::InvalidExcerptPattern(pattern.to_string()));
    }
    Ok(pattern.to_string())
}

/// Check whether a relative path matches one of the excerpt patterns.
/// Kiểm tra relative path có khớp một pattern excerpt hay không.
pub fn matches(patterns: &[ExcerptPattern], path: &str) -> bool {
    patterns.iter().any(|item| glob_match(&item.pattern, path))
}

/// Match one excerpt glob pattern against a relative project path.
/// So khớp một glob pattern excerpt với relative path của project.
fn glob_match(pattern: &str, path: &str) -> bool {
    let pattern = pattern.trim_end_matches('/');
    if pattern.ends_with("/*") {
        return path.starts_with(pattern.trim_end_matches('*'));
    }
    if pattern.contains('*') {
        let parts: Vec<_> = pattern.split('*').collect();
        return parts.len() == 2 && path.starts_with(parts[0]) && path.ends_with(parts[1]);
    }
    path == pattern || path.starts_with(&format!("{pattern}/"))
}
