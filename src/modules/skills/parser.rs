//! Bounded parser for SKILL.md frontmatter, headings, and references.
//! Parser bounded cho frontmatter, heading và reference của SKILL.md.

use sha2::{Digest, Sha256};

use super::{
    error::SkillError,
    model::{ParsedSkill, SkillHeading, SkillReferenceInput},
};

/// Parse one validated SKILL.md byte payload without filesystem access.
/// Parse bytes SKILL.md đã xác minh mà không truy cập filesystem.
pub fn parse_skill(
    slug: &str,
    relative_path: &str,
    bytes: &[u8],
) -> Result<ParsedSkill, SkillError> {
    if slug.is_empty()
        || slug.len() > 128
        || slug.contains('/')
        || slug.contains('\\')
        || relative_path != "SKILL.md"
    {
        return Err(SkillError::InvalidMetadata(
            "invalid skill slug or path".into(),
        ));
    }
    if bytes.len() > 1024 * 1024 {
        return Err(SkillError::SizeLimit);
    }
    let text = std::str::from_utf8(bytes).map_err(|e| SkillError::Parse(e.to_string()))?;
    let (frontmatter, body) = split_frontmatter(text)?;
    let values = parse_frontmatter(frontmatter)?;
    let name = required(&values, "name")?;
    let description = required(&values, "description")?;
    if name.len() > 255 || description.len() > 2000 {
        return Err(SkillError::SizeLimit);
    }
    let headings = body.lines().filter_map(parse_heading).collect();
    let priority = values
        .get("priority")
        .map(|v| v.parse::<i32>())
        .transpose()
        .map_err(|_| SkillError::InvalidMetadata("priority must be an integer".into()))?
        .unwrap_or(0);
    if !(-10_000..=10_000).contains(&priority) {
        return Err(SkillError::InvalidMetadata(
            "priority is out of bounds".into(),
        ));
    }
    let precedence = values
        .get("precedence")
        .cloned()
        .unwrap_or_else(|| "global".into());
    if !matches!(precedence.as_str(), "global" | "project") {
        return Err(SkillError::InvalidMetadata("precedence is invalid".into()));
    }
    Ok(ParsedSkill {
        slug: slug.into(),
        name,
        description,
        version: values.get("version").cloned().unwrap_or_else(|| "1".into()),
        languages: list_value(&values, "languages")?,
        tasks: list_value(&values, "tasks")?,
        triggers: list_value(&values, "triggers")?,
        priority,
        precedence,
        body: body.into(),
        headings,
        references: Vec::new(),
        content_checksum: checksum(bytes),
    })
}

/// Validate and normalize one project-relative Markdown reference.
/// Kiểm tra và chuẩn hóa một Markdown reference tương đối với project.
///
/// The caller must obtain bytes through `FileService`; this parser never opens paths.
/// Caller phải lấy bytes qua `FileService`; parser này không tự mở path.
pub fn parse_reference(relative: &str, bytes: &[u8]) -> Result<SkillReferenceInput, SkillError> {
    if bytes.len() > 1024 * 1024 {
        return Err(SkillError::SizeLimit);
    }
    let relative = relative.replace('\\', "/");
    let path = std::path::Path::new(&relative);
    if relative.is_empty()
        || path.is_absolute()
        || relative.starts_with(".git/")
        || !relative.ends_with(".md")
        || path
            .components()
            .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        return Err(SkillError::InvalidReferencePath);
    }
    let text = std::str::from_utf8(bytes).map_err(|e| SkillError::Parse(e.to_string()))?;
    let title = text
        .lines()
        .find_map(parse_heading)
        .map(|h| h.title)
        .unwrap_or_else(|| relative.clone());
    Ok(SkillReferenceInput {
        relative_path: relative,
        title,
        content: text.into(),
        content_checksum: checksum(bytes),
    })
}

/// Split optional YAML-style frontmatter from Markdown body.
/// Tách frontmatter YAML tùy chọn khỏi body Markdown.
fn split_frontmatter(text: &str) -> Result<(&str, &str), SkillError> {
    if !text.starts_with("---\n") {
        return Err(SkillError::InvalidMetadata(
            "frontmatter is required".into(),
        ));
    }
    let rest = &text[4..];
    let end = rest
        .find("\n---")
        .ok_or_else(|| SkillError::InvalidMetadata("frontmatter delimiter is missing".into()))?;
    Ok((&rest[..end], &rest[end + 5..]))
}

/// Parse bounded scalar and simple list frontmatter fields.
/// Parse field scalar và list đơn giản trong frontmatter bounded.
fn parse_frontmatter(text: &str) -> Result<std::collections::BTreeMap<String, String>, SkillError> {
    let mut values: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(item) = trimmed.strip_prefix("- ") {
            let key = current
                .clone()
                .ok_or_else(|| SkillError::InvalidMetadata("list item has no key".into()))?;
            let entry = values.entry(key).or_default();
            if !entry.is_empty() {
                entry.push('\u{1f}');
            }
            entry.push_str(item.trim_matches(['"', '\'']));
            continue;
        }
        let (key, value) = trimmed
            .split_once(':')
            .ok_or_else(|| SkillError::InvalidMetadata("frontmatter line is invalid".into()))?;
        let key = key.trim().to_string();
        if !matches!(
            key.as_str(),
            "name"
                | "description"
                | "version"
                | "languages"
                | "tasks"
                | "triggers"
                | "priority"
                | "precedence"
        ) {
            return Err(SkillError::InvalidMetadata(format!(
                "unknown metadata key: {key}"
            )));
        }
        if values.contains_key(&key) {
            return Err(SkillError::InvalidMetadata("duplicate metadata key".into()));
        }
        let value = value.trim().trim_matches(['"', '\'']).to_string();
        current = Some(key.clone());
        values.insert(key, value);
    }
    Ok(values)
}

/// Read a required bounded metadata value.
/// Đọc metadata bắt buộc và bounded.
fn required(
    values: &std::collections::BTreeMap<String, String>,
    key: &str,
) -> Result<String, SkillError> {
    values
        .get(key)
        .filter(|v| !v.is_empty())
        .cloned()
        .ok_or_else(|| SkillError::InvalidMetadata(format!("{key} is required")))
}

/// Parse a list field encoded with the internal separator.
/// Parse field list được encode bằng separator nội bộ.
fn list_value(
    values: &std::collections::BTreeMap<String, String>,
    key: &str,
) -> Result<Vec<String>, SkillError> {
    Ok(values
        .get(key)
        .map(|v| {
            v.split('\u{1f}')
                .filter(|x| !x.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default())
}

/// Parse one Markdown heading.
/// Parse một heading Markdown.
fn parse_heading(line: &str) -> Option<SkillHeading> {
    let trimmed = line.trim();
    let hashes = trimmed.chars().take_while(|c| *c == '#').count();
    (1..=6).contains(&hashes).then(|| SkillHeading {
        level: hashes as u8,
        title: trimmed[hashes..].trim().to_string(),
    })
}

/// Compute the server-side SHA-256 checksum of source bytes.
/// Tính checksum SHA-256 phía server từ bytes source.
fn checksum(bytes: &[u8]) -> String {
    let mut digest = Sha256::new();
    digest.update(bytes);
    format!("{:x}", digest.finalize())
}
