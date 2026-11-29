use std::path::PathBuf;

use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

/// Project record stored in MariaDB.
/// Bản ghi project được lưu trong MariaDB.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Project {
    pub id: u64,
    pub name: String,
    pub slug: String,
    pub root_path: String,
    pub git_repository_url: Option<String>,
    pub description: Option<String>,
    pub language: Option<String>,
    pub status: String,
    pub is_active: bool,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

/// Data required to create a project through the API.
/// Dữ liệu cần thiết để tạo project qua API.
#[derive(Debug, Deserialize)]
pub struct NewProject {
    pub name: String,
    pub slug: Option<String>,
    pub root_path: String,
    pub git_repository_url: Option<String>,
    pub description: Option<String>,
    pub language: Option<String>,
}

/// Data used to update project metadata.
/// Dữ liệu dùng để cập nhật metadata project.
#[derive(Debug, Deserialize)]
pub struct UpdateProject {
    pub name: Option<String>,
    pub slug: Option<String>,
    pub root_path: Option<String>,
    pub git_repository_url: Option<String>,
    pub description: Option<String>,
    pub language: Option<String>,
}

#[derive(Debug)]
pub struct CreateProjectInput {
    pub name: String,
    pub slug: Option<String>,
    pub root_path: PathBuf,
    pub git_repository_url: Option<String>,
    pub description: Option<String>,
    pub language: Option<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectMetadata {
    pub id: u64,
    pub name: String,
    pub slug: String,
    pub root_path: String,
    pub git_repository_url: Option<String>,
    pub description: Option<String>,
    pub language: Option<String>,
}
