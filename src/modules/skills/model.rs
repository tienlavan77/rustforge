//! Skill catalog models with explicit global/project scope.
//! Model catalog skill với scope global/project rõ ràng.

use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

/// Distinguish a global skill from a project-specific skill.
/// Phân biệt skill global và skill riêng của project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillScope {
    Global,
    Project(u64),
}

/// Lifecycle state of a catalog skill.
/// Trạng thái vòng đời của skill trong catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SkillStatus {
    Active,
    Stale,
    Deleted,
    Invalid,
}

/// Persistent skill catalog record.
/// Bản ghi skill catalog persistent.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Skill {
    pub id: u64,
    pub project_id: Option<u64>,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub source_path: String,
    pub source_scope: String,
    pub version: String,
    pub languages: Option<serde_json::Value>,
    pub tasks: Option<serde_json::Value>,
    pub triggers: Option<serde_json::Value>,
    pub priority: i32,
    pub precedence: String,
    pub content: String,
    pub content_checksum: String,
    pub status: String,
    pub source_revision: Option<String>,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

/// Persistent reference document belonging to one skill.
/// Tài liệu reference persistent thuộc một skill.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct SkillReference {
    pub id: u64,
    pub skill_id: u64,
    pub relative_path: String,
    pub title: String,
    pub content: String,
    pub content_checksum: String,
    pub status: String,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

/// Markdown heading captured in source order.
/// Heading Markdown được giữ theo thứ tự xuất hiện.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillHeading {
    pub level: u8,
    pub title: String,
}

/// Parsed skill source before persistence or ingest.
/// Skill đã parse trước persistence hoặc ingest.
#[derive(Debug, Clone)]
pub struct ParsedSkill {
    pub slug: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub languages: Vec<String>,
    pub tasks: Vec<String>,
    pub triggers: Vec<String>,
    pub priority: i32,
    pub precedence: String,
    pub body: String,
    pub headings: Vec<SkillHeading>,
    pub references: Vec<SkillReferenceInput>,
    pub content_checksum: String,
}

/// Reference source captured by the scanner.
/// Source reference được scanner thu thập.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillReferenceInput {
    pub relative_path: String,
    pub title: String,
    pub content: String,
    pub content_checksum: String,
}

/// Normalized metadata accepted by the shared skill ingest service.
/// Metadata đã chuẩn hóa được shared skill ingest service chấp nhận.
#[derive(Debug, Clone)]
pub struct SkillMetadata {
    pub slug: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub languages: Vec<String>,
    pub tasks: Vec<String>,
    pub triggers: Vec<String>,
    pub priority: i32,
    pub precedence: String,
    pub source_path: String,
}
