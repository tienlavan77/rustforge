//! Transactional skill catalog ingestion shared by folder, CLI, and API adapters.
//! Ingest catalog skill theo transaction dùng chung cho adapter folder, CLI và API.

use sha2::{Digest, Sha256};
use sqlx::{MySql, MySqlPool, Row, Transaction};

use super::{
    error::SkillError,
    model::{SkillMetadata, SkillReferenceInput, SkillScope},
};

const MAX_CONTENT_BYTES: usize = 1024 * 1024;
const MAX_REFERENCES: usize = 256;

/// Identify the adapter that supplied an ingest request.
/// Xác định adapter cung cấp ingest request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillIngestSource {
    Folder,
    Cli,
    Api,
}

/// Carry normalized skill data into the shared persistence boundary.
/// Đưa dữ liệu skill đã chuẩn hóa vào boundary persistence dùng chung.
#[derive(Debug, Clone)]
pub struct SkillIngestRequest {
    pub scope: SkillScope,
    pub source: SkillIngestSource,
    pub metadata: SkillMetadata,
    pub content: String,
    pub references: Vec<SkillReferenceInput>,
}

/// Classify the result without creating duplicate catalog rows.
/// Phân loại kết quả mà không tạo duplicate catalog row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillIngestOutcome {
    Added,
    Updated,
    Unchanged,
}

/// Return the persisted identity and server-computed checksums.
/// Trả identity đã lưu và checksum do server tính.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillIngestResult {
    pub outcome: SkillIngestOutcome,
    pub skill_id: u64,
    pub scope: SkillScope,
    pub slug: String,
    pub version: String,
    pub content_checksum: String,
    pub reference_count: usize,
}

/// Persist one skill and all references atomically in the requested scope.
/// Lưu một skill và toàn bộ reference nguyên tử trong scope được yêu cầu.
pub async fn ingest(
    pool: &MySqlPool,
    request: SkillIngestRequest,
) -> Result<SkillIngestResult, SkillError> {
    validate(&request)?;
    let project_id = match request.scope {
        SkillScope::Global => None,
        SkillScope::Project(id) if id > 0 => Some(id),
        SkillScope::Project(_) => return Err(SkillError::InvalidScope),
    };
    if let Some(id) = project_id {
        let exists: Option<u64> = sqlx::query_scalar("SELECT id FROM projects WHERE id=? LIMIT 1")
            .bind(id)
            .fetch_optional(pool)
            .await
            .map_err(|e| SkillError::Repository(e.to_string()))?;
        if exists.is_none() {
            return Err(SkillError::ProjectNotFound);
        }
    }

    let content_checksum = checksum(request.content.as_bytes());
    let languages = serde_json::to_value(&request.metadata.languages)
        .map_err(|e| SkillError::Repository(e.to_string()))?;
    let tasks = serde_json::to_value(&request.metadata.tasks)
        .map_err(|e| SkillError::Repository(e.to_string()))?;
    let triggers = serde_json::to_value(&request.metadata.triggers)
        .map_err(|e| SkillError::Repository(e.to_string()))?;
    let scope_name = if project_id.is_some() {
        "project"
    } else {
        "global"
    };
    let mut tx = pool
        .begin()
        .await
        .map_err(|e| SkillError::Repository(e.to_string()))?;
    let existing = find_existing(
        &mut tx,
        project_id,
        &request.metadata.slug,
        &request.metadata.version,
    )
    .await
    .map_err(|e| SkillError::Repository(format!("find existing: {e}")))?;
    let references_equal = if existing.is_some() {
        let reference_query = if project_id.is_some() {
            "SELECT relative_path,content_checksum FROM skill_references WHERE skill_id=(SELECT id FROM skills WHERE project_id=? AND slug=? AND version=? LIMIT 1) ORDER BY relative_path ASC"
        } else {
            "SELECT relative_path,content_checksum FROM skill_references WHERE skill_id=(SELECT id FROM skills WHERE project_id IS NULL AND slug=? AND version=? LIMIT 1) ORDER BY relative_path ASC"
        };
        let mut reference_statement = sqlx::query(reference_query);
        if let Some(id) = project_id {
            reference_statement = reference_statement.bind(id);
        }
        let rows = reference_statement
            .bind(&request.metadata.slug)
            .bind(&request.metadata.version)
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| SkillError::Repository(format!("find references: {e}")))?;
        rows.len() == request.references.len()
            && rows
                .iter()
                .zip(sorted_references(&request.references))
                .all(|(row, reference)| {
                    row.get::<String, _>("relative_path") == reference.relative_path
                        && row.get::<String, _>("content_checksum")
                            == checksum(reference.content.as_bytes())
                })
    } else {
        false
    };
    let outcome = match existing {
        Some(ref row)
            if row.get::<String, _>("content_checksum") == content_checksum
                && row.get::<String, _>("name") == request.metadata.name
                && row.get::<String, _>("description") == request.metadata.description
                && row.get::<i32, _>("priority") == request.metadata.priority
                && row.get::<String, _>("precedence") == request.metadata.precedence
                && references_equal =>
        {
            SkillIngestOutcome::Unchanged
        }
        Some(_) => SkillIngestOutcome::Updated,
        None => SkillIngestOutcome::Added,
    };
    if existing.is_some() {
        let update = if project_id.is_some() {
            "UPDATE skills SET name=?,description=?,source_path=?,source_scope=?,languages=?,tasks=?,triggers=?,priority=?,precedence=?,content=?,content_checksum=?,status='active' WHERE project_id=? AND slug=? AND version=?"
        } else {
            "UPDATE skills SET name=?,description=?,source_path=?,source_scope=?,languages=?,tasks=?,triggers=?,priority=?,precedence=?,content=?,content_checksum=?,status='active' WHERE project_id IS NULL AND slug=? AND version=?"
        };
        let mut statement = sqlx::query(update)
            .bind(&request.metadata.name)
            .bind(&request.metadata.description)
            .bind(&request.metadata.source_path)
            .bind(scope_name)
            .bind(languages)
            .bind(tasks)
            .bind(triggers)
            .bind(request.metadata.priority)
            .bind(&request.metadata.precedence)
            .bind(&request.content)
            .bind(&content_checksum);
        if let Some(id) = project_id {
            statement = statement.bind(id);
        }
        statement
            .bind(&request.metadata.slug)
            .bind(&request.metadata.version)
            .execute(&mut *tx)
            .await
            .map_err(|e| SkillError::Repository(format!("update skill: {e}")))?;
    } else {
        sqlx::query("INSERT INTO skills (project_id,slug,name,description,source_path,source_scope,version,languages,tasks,triggers,priority,precedence,content,content_checksum,status) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,'active')")
            .bind(project_id).bind(&request.metadata.slug).bind(&request.metadata.name)
            .bind(&request.metadata.description).bind(&request.metadata.source_path).bind(scope_name)
            .bind(&request.metadata.version).bind(languages).bind(tasks).bind(triggers)
            .bind(request.metadata.priority).bind(&request.metadata.precedence).bind(&request.content)
            .bind(&content_checksum).execute(&mut *tx).await.map_err(|e| SkillError::Repository(format!("insert skill: {e}")))?;
    }
    let skill_query = if project_id.is_some() {
        "SELECT id FROM skills WHERE project_id=? AND slug=? AND version=? LIMIT 1"
    } else {
        "SELECT id FROM skills WHERE project_id IS NULL AND slug=? AND version=? LIMIT 1"
    };
    let mut skill_statement = sqlx::query_scalar::<_, u64>(skill_query);
    if let Some(id) = project_id {
        skill_statement = skill_statement.bind(id);
    }
    let skill_id: u64 = skill_statement
        .bind(&request.metadata.slug)
        .bind(&request.metadata.version)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| SkillError::Repository(format!("find skill id: {e}")))?;
    if outcome != SkillIngestOutcome::Unchanged {
        sqlx::query("DELETE FROM skill_references WHERE skill_id=?")
            .bind(skill_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| SkillError::Repository(format!("upsert skill: {e}")))?;
        for reference in &request.references {
            sqlx::query("INSERT INTO skill_references (skill_id,relative_path,title,content,content_checksum,status) VALUES (?,?,?,?,?,'active')")
                .bind(skill_id).bind(&reference.relative_path).bind(&reference.title).bind(&reference.content).bind(checksum(reference.content.as_bytes()))
                .execute(&mut *tx).await.map_err(|e| SkillError::Repository(e.to_string()))?;
        }
    }
    tx.commit()
        .await
        .map_err(|e| SkillError::Repository(format!("find skill id: {e}")))?;
    Ok(SkillIngestResult {
        outcome,
        skill_id,
        scope: request.scope,
        slug: request.metadata.slug,
        version: request.metadata.version,
        content_checksum,
        reference_count: request.references.len(),
    })
}

/// Validate bounded metadata, content and reference identity before opening a transaction.
/// Kiểm tra metadata, content và identity reference bounded trước khi mở transaction.
fn validate(request: &SkillIngestRequest) -> Result<(), SkillError> {
    let m = &request.metadata;
    if m.slug.is_empty() || m.slug.len() > 128 || m.slug.contains('/') || m.slug.contains('\\') {
        return Err(SkillError::InvalidMetadata("invalid skill slug".into()));
    }
    if m.name.is_empty()
        || m.name.len() > 255
        || m.description.is_empty()
        || m.description.len() > 2000
        || m.version.is_empty()
        || m.version.len() > 64
    {
        return Err(SkillError::InvalidMetadata(
            "skill metadata is out of bounds".into(),
        ));
    }
    if !matches!(m.precedence.as_str(), "global" | "project")
        || !(-10_000..=10_000).contains(&m.priority)
    {
        return Err(SkillError::InvalidMetadata(
            "skill precedence or priority is invalid".into(),
        ));
    }
    if request.content.len() > MAX_CONTENT_BYTES || request.references.len() > MAX_REFERENCES {
        return Err(SkillError::SizeLimit);
    }
    let mut paths = std::collections::BTreeSet::new();
    for reference in &request.references {
        if reference.content.len() > MAX_CONTENT_BYTES
            || !paths.insert(&reference.relative_path)
            || reference.relative_path.starts_with('/')
            || reference.relative_path.contains("..")
            || !reference.relative_path.ends_with(".md")
        {
            return Err(SkillError::InvalidReferencePath);
        }
    }
    Ok(())
}

/// Find the existing row using the generated MariaDB scope key.
/// Tìm row hiện tại bằng scope key được MariaDB sinh.
async fn find_existing(
    tx: &mut Transaction<'_, MySql>,
    project_id: Option<u64>,
    slug: &str,
    version: &str,
) -> Result<Option<sqlx::mysql::MySqlRow>, SkillError> {
    let query = if project_id.is_some() {
        "SELECT content_checksum,name,description,priority,precedence FROM skills WHERE project_id=? AND slug=? AND version=? LIMIT 1"
    } else {
        "SELECT content_checksum,name,description,priority,precedence FROM skills WHERE project_id IS NULL AND slug=? AND version=? LIMIT 1"
    };
    let mut statement = sqlx::query(query);
    if let Some(id) = project_id {
        statement = statement.bind(id);
    }
    statement
        .bind(slug)
        .bind(version)
        .fetch_optional(&mut **tx)
        .await
        .map_err(|e| SkillError::Repository(e.to_string()))
}

/// Compute a checksum from server-owned bytes rather than caller metadata.
/// Tính checksum từ bytes do server quản lý thay vì metadata caller.
fn checksum(bytes: &[u8]) -> String {
    let mut digest = Sha256::new();
    digest.update(bytes);
    format!("{:x}", digest.finalize())
}

/// Return references in deterministic relative-path order for equality checks.
/// Trả references theo thứ tự relative path deterministic để kiểm tra bằng nhau.
fn sorted_references(references: &[SkillReferenceInput]) -> Vec<&SkillReferenceInput> {
    let mut sorted = references.iter().collect::<Vec<_>>();
    sorted.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));
    sorted
}
