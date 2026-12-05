//! Bounded skill document loading with scope, checksum, and revision guards.
//! Tải tài liệu skill bounded với guard scope, checksum và revision.

use sha2::{Digest, Sha256};
use sqlx::{MySqlPool, Row};

use super::{error::SkillError, source_loader};
use crate::modules::files::service::FileService;

/// Maximum skill content bytes returned by one load operation.
/// Số byte content skill tối đa được trả trong một lần load.
pub const MAX_CONTENT_BYTES: usize = 1024 * 1024;
/// Maximum reference count returned by one load operation.
/// Số reference tối đa được trả trong một lần load.
pub const MAX_REFERENCE_LIMIT: u16 = 64;
/// Maximum total reference content bytes returned in one operation.
/// Số byte content reference tối đa trong một lần load.
pub const MAX_REFERENCE_BYTES: usize = 512 * 1024;

/// Request to load one skill by identity and evidence.
/// Request tải một skill theo identity và evidence.
#[derive(Debug, Clone)]
pub struct SkillLoadRequest {
    pub skill_id: u64,
    pub project_id: Option<u64>,
    pub expected_checksum: String,
    pub expected_revision: Option<String>,
    pub include_references: bool,
    pub reference_limit: u16,
}

/// Bounded reference document belonging to the loaded skill.
/// Tài liệu reference bounded thuộc skill được tải.
#[derive(Debug, Clone, serde::Serialize)]
pub struct SkillReferenceDocument {
    pub relative_path: String,
    pub title: String,
    pub checksum: String,
    pub content: String,
}

/// Verified skill content and optional bounded references.
/// Content skill đã verify và references bounded tùy chọn.
#[derive(Debug, Clone, serde::Serialize)]
pub struct SkillDocument {
    pub skill_id: u64,
    pub scope: SkillScopeResponse,
    pub slug: String,
    pub version: String,
    pub checksum: String,
    pub source_revision: Option<String>,
    pub content: String,
    pub references: Vec<SkillReferenceDocument>,
}

/// Serializable scope evidence returned by the loader.
/// Evidence scope có thể serialize được trả bởi loader.
#[derive(Debug, Clone, serde::Serialize, PartialEq, Eq)]
pub struct SkillScopeResponse {
    pub project_id: Option<u64>,
}

/// Load one active skill visible in the requested project scope.
/// Tải một skill active visible trong project scope được yêu cầu.
pub async fn load(
    pool: &MySqlPool,
    request: SkillLoadRequest,
) -> Result<SkillDocument, SkillError> {
    if request.skill_id == 0
        || request.project_id == Some(0)
        || request.expected_checksum.len() != 64
        || request.reference_limit > MAX_REFERENCE_LIMIT
    {
        return Err(SkillError::InvalidScope);
    }
    let query = match request.project_id {
        Some(_) => {
            "SELECT id,project_id,slug,version,source_path,content,content_checksum,source_revision,status FROM skills WHERE id=? AND status='active' AND (project_id IS NULL OR project_id=?) LIMIT 1"
        }
        None => {
            "SELECT id,project_id,slug,version,source_path,content,content_checksum,source_revision,status FROM skills WHERE id=? AND status='active' AND project_id IS NULL LIMIT 1"
        }
    };
    let mut statement = sqlx::query(query).bind(request.skill_id);
    if let Some(project_id) = request.project_id {
        statement = statement.bind(project_id);
    }
    let row = statement
        .fetch_optional(pool)
        .await
        .map_err(|e| SkillError::Repository(e.to_string()))?
        .ok_or(SkillError::NotFound)?;
    let source_path: String = row
        .try_get("source_path")
        .map_err(|e| SkillError::Repository(e.to_string()))?;
    let projected_content: String = row
        .try_get("content")
        .map_err(|e| SkillError::Repository(e.to_string()))?;
    let checksum: String = row
        .try_get("content_checksum")
        .map_err(|e| SkillError::Repository(e.to_string()))?;
    let revision: Option<String> = row
        .try_get("source_revision")
        .map_err(|e| SkillError::Repository(e.to_string()))?;
    if checksum != request.expected_checksum {
        return Err(SkillError::ChecksumMismatch);
    }
    if request.expected_revision != revision {
        return Err(SkillError::RevisionMismatch);
    }
    let skill_project: Option<u64> = row
        .try_get("project_id")
        .map_err(|e| SkillError::Repository(e.to_string()))?;
    if source_path.contains([':', '\\'])
        || std::path::Path::new(&source_path).components().any(|c| {
            matches!(
                c,
                std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
                    | std::path::Component::ParentDir
            )
        })
    {
        return Err(SkillError::PathEscapesRoot);
    }
    let file_backed = source_path.ends_with("SKILL.md");
    let content = if file_backed {
        read_source(pool, skill_project, &source_path, None).await?
    } else {
        projected_content
    };
    if content.len() > MAX_CONTENT_BYTES {
        return Err(SkillError::SizeLimit);
    }
    if checksum_bytes(content.as_bytes()) != checksum {
        return Err(SkillError::ChecksumMismatch);
    }
    let skill_id: u64 = row
        .try_get("id")
        .map_err(|e| SkillError::Repository(e.to_string()))?;
    let mut references = Vec::new();
    if request.include_references {
        let mut total_reference_bytes = 0;
        let rows = sqlx::query("SELECT relative_path,title,content,content_checksum,status FROM skill_references WHERE skill_id=? AND status='active' ORDER BY relative_path ASC LIMIT ?")
            .bind(skill_id).bind(request.reference_limit as u32).fetch_all(pool).await.map_err(|e| SkillError::Repository(e.to_string()))?;
        for row in rows {
            let relative_path: String = row
                .try_get("relative_path")
                .map_err(|e| SkillError::Repository(e.to_string()))?;
            let body: String = if file_backed {
                let directory = source_path.strip_suffix("SKILL.md").unwrap_or_default();
                if !relative_path.starts_with(&format!("{directory}references/")) {
                    return Err(SkillError::PathEscapesRoot);
                }
                read_source(
                    pool,
                    skill_project,
                    &relative_path,
                    Some(MAX_REFERENCE_BYTES - total_reference_bytes),
                )
                .await?
            } else {
                row.try_get("content")
                    .map_err(|e| SkillError::Repository(e.to_string()))?
            };
            let stored: String = row
                .try_get("content_checksum")
                .map_err(|e| SkillError::Repository(e.to_string()))?;
            total_reference_bytes += body.len();
            if total_reference_bytes > MAX_REFERENCE_BYTES {
                return Err(SkillError::ReferenceSizeLimit);
            }
            if checksum_bytes(body.as_bytes()) != stored {
                return Err(SkillError::ChecksumMismatch);
            }
            references.push(SkillReferenceDocument {
                relative_path,
                title: row
                    .try_get("title")
                    .map_err(|e| SkillError::Repository(e.to_string()))?,
                checksum: stored,
                content: body,
            });
        }
    }
    Ok(SkillDocument {
        skill_id,
        scope: SkillScopeResponse {
            project_id: skill_project,
        },
        slug: row
            .try_get("slug")
            .map_err(|e| SkillError::Repository(e.to_string()))?,
        version: row
            .try_get("version")
            .map_err(|e| SkillError::Repository(e.to_string()))?,
        checksum,
        source_revision: revision,
        content,
        references,
    })
}

/// Read a verified catalog locator through the loader for its own scope.
/// Đọc đường dẫn trong catalog qua loader của đúng phạm vi.
async fn read_source(
    pool: &MySqlPool,
    project_id: Option<u64>,
    path: &str,
    reference_budget: Option<usize>,
) -> Result<String, SkillError> {
    use source_loader::SkillSourceError;
    let maximum = reference_budget.unwrap_or(MAX_CONTENT_BYTES);
    let result = match project_id {
        Some(id) => {
            source_loader::load_project(&FileService::new(pool.clone()), id, path, maximum).await
        }
        None => match source_loader::configured_global_root() {
            Ok(root) => source_loader::load_global_bounded(&root, path, maximum).await,
            Err(error) => Err(error),
        },
    };
    let bytes = result.map_err(|error| match error {
        SkillSourceError::SizeLimit if reference_budget.is_some() => SkillError::ReferenceSizeLimit,
        SkillSourceError::SizeLimit => SkillError::SizeLimit,
        SkillSourceError::NotFound => SkillError::SourceNotFound,
        SkillSourceError::InvalidPath => SkillError::PathEscapesRoot,
        _ => SkillError::SourceUnavailable,
    })?;
    String::from_utf8(bytes).map_err(|_| SkillError::SourceUnavailable)
}

/// Compute the server-side checksum used for load evidence verification.
/// Tính checksum phía server dùng để verify load evidence.
fn checksum_bytes(content: &[u8]) -> String {
    let mut digest = Sha256::new();
    digest.update(content);
    format!("{:x}", digest.finalize())
}
