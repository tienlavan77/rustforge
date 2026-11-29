use serde::Serialize;

use super::model::Project;

/// API payload returned for a project.
/// Dữ liệu project trả về qua API.
#[derive(Debug, Serialize)]
pub struct ProjectResponse {
    pub id: u64,
    pub name: String,
    pub slug: String,
    pub root_path: String,
    pub git_repository_url: Option<String>,
    pub description: Option<String>,
    pub language: Option<String>,
    pub status: String,
    pub is_active: bool,
}

/// Paginated-style project list response.
/// Response danh sách project.
#[derive(Debug, Serialize)]
pub struct ProjectListResponse {
    pub items: Vec<ProjectResponse>,
    pub total: usize,
}

impl From<Project> for ProjectResponse {
    /// Convert a database project into a safe API response.
    /// Chuyển project database thành response API an toàn.
    fn from(project: Project) -> Self {
        Self {
            id: project.id,
            name: project.name,
            slug: project.slug,
            root_path: project.root_path,
            git_repository_url: project.git_repository_url,
            description: project.description,
            language: project.language,
            status: project.status,
            is_active: project.is_active,
        }
    }
}
