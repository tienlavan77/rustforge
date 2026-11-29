use std::{
    fs, io,
    path::{Path, PathBuf},
};

use sqlx::MySqlPool;
use url::Url;

use super::{
    model::{CreateProjectInput, ProjectMetadata},
    project_file::{self, StagedMetadata},
    repository,
};

use crate::shared::error::AppError;

/// Project CRUD business service.
/// Service nghiệp vụ CRUD project.
#[derive(Clone)]
pub struct ProjectService {
    pool: MySqlPool,
}

impl ProjectService {
    /// Create a project service from a database pool.
    /// Tạo project service từ database pool.
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    /// Create a project after validating its metadata.
    /// Tạo project sau khi kiểm tra metadata.
    pub async fn create(
        &self,
        project: &super::model::NewProject,
    ) -> Result<super::model::Project, AppError> {
        validate_api_project(project)?;
        validate_root_path(Path::new(project.root_path.trim()))
            .map_err(|error| AppError::BadRequest(error.to_string()))?;
        repository::ProjectRepository::create(&self.pool, project)
            .await
            .map_err(map_database_error)
    }

    /// Find a project by ID.
    /// Tìm project theo ID.
    pub async fn find_by_id(&self, id: u64) -> Result<super::model::Project, AppError> {
        repository::ProjectRepository::find_by_id(&self.pool, id)
            .await
            .map_err(map_database_error)?
            .ok_or(AppError::NotFound)
    }

    /// List all projects.
    /// Lấy toàn bộ project.
    pub async fn find_all(&self) -> Result<Vec<super::model::Project>, AppError> {
        repository::ProjectRepository::find_all(&self.pool)
            .await
            .map_err(map_database_error)
    }

    /// Update project metadata.
    /// Cập nhật metadata project.
    pub async fn update(
        &self,
        id: u64,
        project: &super::model::UpdateProject,
    ) -> Result<super::model::Project, AppError> {
        if project
            .name
            .as_deref()
            .is_some_and(|value| value.trim().is_empty())
        {
            return Err(AppError::BadRequest("Project name cannot be empty".into()));
        }
        if let Some(root_path) = project.root_path.as_deref() {
            validate_root_path(Path::new(root_path.trim()))
                .map_err(|error| AppError::BadRequest(error.to_string()))?;
        }
        repository::ProjectRepository::update(&self.pool, id, project)
            .await
            .map_err(map_database_error)?
            .ok_or(AppError::NotFound)
    }

    /// Delete a project unless it is active.
    /// Xóa project nếu project không active.
    pub async fn delete(&self, id: u64) -> Result<(), AppError> {
        let project = self.find_by_id(id).await?;
        if project.is_active {
            return Err(AppError::Conflict(
                "Active projects cannot be deleted".into(),
            ));
        }
        if repository::ProjectRepository::delete(&self.pool, id)
            .await
            .map_err(map_database_error)?
        {
            Ok(())
        } else {
            Err(AppError::NotFound)
        }
    }
}

fn validate_api_project(project: &super::model::NewProject) -> Result<(), AppError> {
    if project.name.trim().is_empty() {
        return Err(AppError::BadRequest("Project name cannot be empty".into()));
    }
    if project.root_path.trim().is_empty() {
        return Err(AppError::BadRequest(
            "Project root path cannot be empty".into(),
        ));
    }
    Ok(())
}

fn map_database_error(error: sqlx::Error) -> AppError {
    if let sqlx::Error::Database(database_error) = &error {
        if database_error.is_unique_violation() {
            return AppError::Conflict("Project name or slug already exists".into());
        }
    }
    tracing::error!(error = %error, "Project database operation failed");
    AppError::InternalServerError("Project database operation failed".into())
}

pub use super::project_file::METADATA_PATH;

/// Resolve a project root and verify that it can be read and written.
/// Chuẩn hóa root project và kiểm tra có thể đọc, ghi hay không.
pub fn validate_root_path(path: &Path) -> io::Result<PathBuf> {
    let root = fs::canonicalize(path)
        .map_err(|error| file_error("Cannot resolve project root", path, error))?;
    project_file::check_root(&root)
        .map_err(|error| file_error("Cannot read or write project root", &root, error))?;
    Ok(root)
}

/// Validate project data, write metadata and persist the project atomically.
/// Kiểm tra dữ liệu, ghi metadata và lưu project theo transaction.
pub async fn create_project(
    pool: &MySqlPool,
    input: CreateProjectInput,
) -> io::Result<ProjectMetadata> {
    let mut project = validate(input)?;
    let root = Path::new(&project.root_path);
    validate_root_path(root)?;
    let destination = root.join(METADATA_PATH);
    let staged = StagedMetadata::prepare(root)
        .map_err(|error| file_error("Cannot prepare project metadata", &destination, error))?;

    let mut transaction = pool
        .begin()
        .await
        .map_err(|_| io::Error::other("Could not start the database transaction"))?;
    match repository::insert(&mut transaction, &project).await {
        Ok(id) => project.id = id,
        Err(error) => {
            transaction.rollback().await.map_err(|_| {
                io::Error::other(
                    "Project insert failed and database rollback could not be confirmed",
                )
            })?;
            if matches!(&error, sqlx::Error::Database(error) if error.is_unique_violation()) {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "A project with this name or slug already exists",
                ));
            }
            return Err(io::Error::other(
                "Could not insert project; verify that the project migrations have been applied",
            ));
        }
    }

    if let Err(error) = staged.publish(&project) {
        transaction.rollback().await.map_err(|_| {
            io::Error::other("Metadata write failed and database rollback could not be confirmed")
        })?;
        return Err(file_error(
            "Cannot write project metadata",
            &destination,
            error,
        ));
    }

    // A connection failure during COMMIT can hide a successful commit.
    // Keep the metadata in that case so the operator can reconcile the two stores.
    transaction.commit().await.map_err(|_| {
        io::Error::other(format!(
            "Database commit could not be confirmed. Metadata was kept at {}. Check project ID {} before retrying.",
            destination.display(),
            project.id
        ))
    })?;
    Ok(project)
}

/// Validate and normalize project input before database access.
/// Kiểm tra và chuẩn hóa input project trước khi truy cập database.
fn validate(input: CreateProjectInput) -> io::Result<ProjectMetadata> {
    let name = input.name.trim().to_owned();
    validate_text(&name, 191, "Project name")?;

    let slug = optional_text(input.slug).unwrap_or_else(|| slug_from_name(&name));
    if slug.is_empty()
        || slug.len() > 191
        || slug.split('-').any(|part| {
            part.is_empty()
                || !part
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        })
    {
        return Err(invalid(
            "Enter a slug of up to 191 characters with lowercase ASCII letters, digits and single hyphens",
        ));
    }

    let git_repository_url = optional_text(input.git_repository_url);
    if let Some(value) = &git_repository_url {
        validate_text(value, 500, "Git repository URL")?;
        let url = Url::parse(value)
            .map_err(|_| invalid("Git repository URL must be an HTTP(S) or SSH repository URL"))?;
        if !matches!(url.scheme(), "http" | "https" | "ssh")
            || url.host_str().is_none()
            || url.path().trim_matches('/').is_empty()
            || (url.scheme() != "ssh" && !url.username().is_empty())
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || value.chars().any(char::is_whitespace)
        {
            return Err(invalid(
                "Enter an HTTP(S) or SSH repository URL without credentials, query or fragment",
            ));
        }
    }

    let description = optional_text(input.description);
    if description
        .as_ref()
        .is_some_and(|value| value.len() > 65_535)
    {
        return Err(invalid("Description must be at most 65535 bytes"));
    }
    let language = optional_text(input.language).map(|value| value.to_lowercase());
    if let Some(value) = &language {
        validate_text(value, 50, "Language")?;
    }

    if input.root_path.as_os_str().is_empty() {
        return Err(invalid("Project root path is required"));
    }
    let root = validate_root_path(&input.root_path)?;
    let root_path = root
        .to_str()
        .ok_or_else(|| invalid("Project root path must be valid UTF-8"))?;
    validate_text(root_path, 1024, "Project root path")?;

    Ok(ProjectMetadata {
        id: 0,
        name,
        slug,
        root_path: root_path.to_owned(),
        git_repository_url,
        description,
        language,
    })
}

/// Generate a lowercase kebab-case slug from a project name.
/// Tạo slug dạng kebab-case chữ thường từ tên project.
fn slug_from_name(name: &str) -> String {
    name.split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase()
}

/// Trim optional text and convert blank values to `None`.
/// Cắt khoảng trắng và chuyển giá trị rỗng thành `None`.
fn optional_text(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// Validate a text field's length and control characters.
/// Kiểm tra độ dài và ký tự điều khiển của một trường text.
fn validate_text(value: &str, max: usize, field: &str) -> io::Result<()> {
    if value.is_empty() || value.chars().count() > max || value.chars().any(char::is_control) {
        return Err(invalid(format!(
            "{field} must contain 1 to {max} characters without control characters"
        )));
    }
    Ok(())
}

/// Build a validation error for CLI input.
/// Tạo lỗi validation cho dữ liệu nhập từ CLI.
fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}

/// Add a filesystem path to an I/O error message.
/// Bổ sung đường dẫn filesystem vào thông báo lỗi I/O.
fn file_error(action: &str, path: &Path, error: io::Error) -> io::Error {
    io::Error::new(
        error.kind(),
        format!("{action} ({}): {error}", path.display()),
    )
}
