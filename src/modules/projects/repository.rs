use sqlx::MySqlConnection;

use super::model::{NewProject, Project, ProjectMetadata, UpdateProject};

/// Repository for project CRUD operations.
/// Repository cung cấp các thao tác CRUD cho project.
pub struct ProjectRepository;

const PROJECT_COLUMNS: &str = "id, name, slug, root_path, git_repository_url, description, language, status, is_active, CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at";

impl ProjectRepository {
    /// Create and return a project record.
    /// Tạo và trả về bản ghi project.
    pub async fn create(
        pool: &sqlx::MySqlPool,
        project: &NewProject,
    ) -> Result<Project, sqlx::Error> {
        let result = sqlx::query("INSERT INTO projects (name, slug, root_path, git_repository_url, description, language) VALUES (?, ?, ?, ?, ?, ?)")
            .bind(&project.name).bind(&project.slug).bind(&project.root_path)
            .bind(&project.git_repository_url).bind(&project.description).bind(&project.language)
            .execute(pool).await?;
        Self::find_by_id(pool, result.last_insert_id())
            .await?
            .ok_or(sqlx::Error::RowNotFound)
    }

    /// Find a project by ID.
    /// Tìm project theo ID.
    pub async fn find_by_id(
        pool: &sqlx::MySqlPool,
        id: u64,
    ) -> Result<Option<Project>, sqlx::Error> {
        sqlx::query_as(&format!(
            "SELECT {PROJECT_COLUMNS} FROM projects WHERE id = ? LIMIT 1"
        ))
        .bind(id)
        .fetch_optional(pool)
        .await
    }

    /// Find a project by slug.
    /// Tìm project theo slug.
    pub async fn find_by_slug(
        pool: &sqlx::MySqlPool,
        slug: &str,
    ) -> Result<Option<Project>, sqlx::Error> {
        sqlx::query_as(&format!(
            "SELECT {PROJECT_COLUMNS} FROM projects WHERE slug = ? LIMIT 1"
        ))
        .bind(slug)
        .fetch_optional(pool)
        .await
    }

    /// Return all projects ordered by ID.
    /// Lấy tất cả project theo thứ tự ID.
    pub async fn find_all(pool: &sqlx::MySqlPool) -> Result<Vec<Project>, sqlx::Error> {
        sqlx::query_as(&format!(
            "SELECT {PROJECT_COLUMNS} FROM projects ORDER BY id ASC"
        ))
        .fetch_all(pool)
        .await
    }

    /// Update project metadata and return the updated record.
    /// Cập nhật metadata và trả về project sau cập nhật.
    pub async fn update(
        pool: &sqlx::MySqlPool,
        id: u64,
        project: &UpdateProject,
    ) -> Result<Option<Project>, sqlx::Error> {
        let mut query = sqlx::QueryBuilder::<sqlx::MySql>::new("UPDATE projects SET ");
        let mut changed = false;
        if let Some(value) = &project.name {
            if changed {
                query.push(", ");
            }
            query.push("name = ").push_bind(value);
            changed = true;
        }
        if let Some(value) = &project.slug {
            if changed {
                query.push(", ");
            }
            query.push("slug = ").push_bind(value);
            changed = true;
        }
        if let Some(value) = &project.root_path {
            if changed {
                query.push(", ");
            }
            query.push("root_path = ").push_bind(value);
            changed = true;
        }
        if let Some(value) = &project.git_repository_url {
            if changed {
                query.push(", ");
            }
            query.push("git_repository_url = ").push_bind(value);
            changed = true;
        }
        if let Some(value) = &project.description {
            if changed {
                query.push(", ");
            }
            query.push("description = ").push_bind(value);
            changed = true;
        }
        if let Some(value) = &project.language {
            if changed {
                query.push(", ");
            }
            query.push("language = ").push_bind(value);
            changed = true;
        }
        if !changed {
            return Self::find_by_id(pool, id).await;
        }
        query
            .push(" WHERE id = ")
            .push_bind(id)
            .build()
            .execute(pool)
            .await?;
        Self::find_by_id(pool, id).await
    }

    /// Delete a project by ID.
    /// Xóa project theo ID.
    pub async fn delete(pool: &sqlx::MySqlPool, id: u64) -> Result<bool, sqlx::Error> {
        Ok(sqlx::query("DELETE FROM projects WHERE id = ?")
            .bind(id)
            .execute(pool)
            .await?
            .rows_affected()
            > 0)
    }
}

/// Insert a project row inside the caller's database transaction.
/// Thêm một project vào transaction database do caller quản lý.
pub(super) async fn insert(
    connection: &mut MySqlConnection,
    project: &ProjectMetadata,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "INSERT INTO projects (name, slug, root_path, git_repository_url, description, language)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(&project.name)
    .bind(&project.slug)
    .bind(&project.root_path)
    .bind(&project.git_repository_url)
    .bind(&project.description)
    .bind(&project.language)
    .execute(connection)
    .await?;

    Ok(result.last_insert_id())
}
