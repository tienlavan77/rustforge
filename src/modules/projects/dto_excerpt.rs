//! HTTP DTOs for administering project excerpt patterns.
//! DTO HTTP cho việc quản trị pattern excerpt của project.

use serde::{Deserialize, Serialize};

/// Request payload for adding or removing an excerpt pattern.
/// Payload request để thêm hoặc xóa một pattern excerpt.
#[derive(Debug, Deserialize)]
pub struct ExcerptPatternRequest {
    pub pattern: String,
}

/// Response containing all configured excerpt patterns for a project.
/// Response chứa toàn bộ pattern excerpt của một project.
#[derive(Debug, Serialize)]
pub struct ExcerptPatternResponse {
    pub project_id: u64,
    pub patterns: Vec<String>,
}
