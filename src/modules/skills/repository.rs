//! Project-scoped SQL repository for global/project skill catalog records.
//! Repository SQL theo project scope cho catalog skill global/project.

use sqlx::MySqlPool;

use super::{
    error::SkillError,
    model::{Skill, SkillReference, SkillScope},
};

const SKILL_COLUMNS: &str = "id,project_id,slug,name,description,source_path,source_scope,version,languages,tasks,triggers,priority,precedence,content,content_checksum,status,source_revision,CAST(created_at AS DATETIME) AS created_at,CAST(updated_at AS DATETIME) AS updated_at";

/// Insert one skill and return its generated identifier.
/// Thêm một skill và trả về ID được sinh.
pub async fn insert_skill(
    pool: &MySqlPool,
    scope: SkillScope,
    slug: &str,
    name: &str,
    description: &str,
    source_path: &str,
    version: &str,
    content: &str,
    checksum: &str,
) -> Result<u64, SkillError> {
    let project_id = match scope {
        SkillScope::Global => None,
        SkillScope::Project(id) if id > 0 => Some(id),
        SkillScope::Project(_) => return Err(SkillError::InvalidScope),
    };
    let scope_name = if project_id.is_some() {
        "project"
    } else {
        "global"
    };
    let result = sqlx::query("INSERT INTO skills (project_id,slug,name,description,source_path,source_scope,version,content,content_checksum) VALUES (?,?,?,?,?,?,?,?,?)")
        .bind(project_id).bind(slug).bind(name).bind(description).bind(source_path).bind(scope_name).bind(version).bind(content).bind(checksum)
        .execute(pool).await.map_err(|e| SkillError::Repository(e.to_string()))?;
    Ok(result.last_insert_id())
}

/// Find a skill by global or project scope and version.
/// Tìm skill theo scope global/project và version.
pub async fn find_by_scope_slug_version(
    pool: &MySqlPool,
    scope: SkillScope,
    slug: &str,
    version: &str,
) -> Result<Option<Skill>, SkillError> {
    let row =
        match scope {
            SkillScope::Global => sqlx::query_as(&format!("SELECT {SKILL_COLUMNS} FROM skills WHERE project_id IS NULL AND slug=? AND version=? LIMIT 1"))
            .bind(slug)
            .bind(version)
            .fetch_optional(pool)
            .await,
            SkillScope::Project(id) if id > 0 => {
                sqlx::query_as(&format!("SELECT {SKILL_COLUMNS} FROM skills WHERE project_id=? AND slug=? AND version=? LIMIT 1"))
                .bind(id)
                .bind(slug)
                .bind(version)
                .fetch_optional(pool)
                .await
            }
            SkillScope::Project(_) => return Err(SkillError::InvalidScope),
        };
    row.map_err(|e| SkillError::Repository(e.to_string()))
}

/// List global skills and skills visible to one project.
/// Liệt kê skill global và skill visible với một project.
pub async fn find_visible_for_project(
    pool: &MySqlPool,
    project_id: u64,
) -> Result<Vec<Skill>, SkillError> {
    if project_id == 0 {
        return Err(SkillError::InvalidScope);
    }
    sqlx::query_as(&format!("SELECT {SKILL_COLUMNS} FROM skills WHERE status='active' AND (project_id IS NULL OR project_id=?) ORDER BY priority DESC, slug ASC, id ASC"))
        .bind(project_id).fetch_all(pool).await.map_err(|e| SkillError::Repository(e.to_string()))
}

/// Read active global skills or global-plus-project skills for the search domain.
/// Đọc skill global active hoặc global cộng project cho domain search.
pub async fn find_active_for_search(
    pool: &MySqlPool,
    project_id: Option<u64>,
) -> Result<Vec<Skill>, SkillError> {
    if project_id == Some(0) {
        return Err(SkillError::InvalidScope);
    }
    let query = match project_id {
        Some(_) => format!(
            "SELECT {SKILL_COLUMNS} FROM skills WHERE status='active' AND (project_id IS NULL OR project_id=?) ORDER BY slug ASC, version ASC, id ASC"
        ),
        None => format!(
            "SELECT {SKILL_COLUMNS} FROM skills WHERE status='active' AND project_id IS NULL ORDER BY slug ASC, version ASC, id ASC"
        ),
    };
    let mut statement = sqlx::query_as::<_, Skill>(&query);
    if let Some(id) = project_id {
        statement = statement.bind(id);
    }
    statement
        .fetch_all(pool)
        .await
        .map_err(|error| SkillError::Repository(error.to_string()))
}

/// Insert or update one project/global skill by its scope key.
/// Upsert một skill global/project theo scope key.
pub async fn upsert_skill(pool: &MySqlPool, skill: &Skill) -> Result<(), SkillError> {
    sqlx::query("INSERT INTO skills (id,project_id,slug,name,description,source_path,source_scope,version,languages,tasks,triggers,priority,precedence,content,content_checksum,status,source_revision) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) ON DUPLICATE KEY UPDATE name=VALUES(name),description=VALUES(description),source_path=VALUES(source_path),languages=VALUES(languages),tasks=VALUES(tasks),triggers=VALUES(triggers),priority=VALUES(priority),precedence=VALUES(precedence),content=VALUES(content),content_checksum=VALUES(content_checksum),status=VALUES(status),source_revision=VALUES(source_revision)")
        .bind(skill.id).bind(skill.project_id).bind(&skill.slug).bind(&skill.name).bind(&skill.description).bind(&skill.source_path).bind(&skill.source_scope).bind(&skill.version).bind(&skill.languages).bind(&skill.tasks).bind(&skill.triggers).bind(skill.priority).bind(&skill.precedence).bind(&skill.content).bind(&skill.content_checksum).bind(&skill.status).bind(&skill.source_revision)
        .execute(pool).await.map_err(|e| SkillError::Repository(e.to_string()))?;
    Ok(())
}

/// Read references belonging to one project-scoped skill.
/// Đọc references thuộc một skill theo project scope.
pub async fn find_references_by_skill_id(
    pool: &MySqlPool,
    skill_id: u64,
) -> Result<Vec<SkillReference>, SkillError> {
    sqlx::query_as("SELECT id,skill_id,relative_path,title,content,content_checksum,status,CAST(created_at AS DATETIME) AS created_at,CAST(updated_at AS DATETIME) AS updated_at FROM skill_references WHERE skill_id=? ORDER BY relative_path ASC, id ASC")
    .bind(skill_id)
    .fetch_all(pool)
    .await
    .map_err(|e| SkillError::Repository(e.to_string()))
}
