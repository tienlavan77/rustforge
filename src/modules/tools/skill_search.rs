//! Shared deterministic search over the ingested skill catalog.
//! Search deterministic dùng chung trên catalog skill đã ingest.

use serde::Serialize;
use serde_json::Value;
use sqlx::MySqlPool;

use crate::modules::skills::{
    error::SkillError,
    model::{Skill, SkillReference},
    repository,
};

/// Maximum query size accepted by skill search.
/// Kích thước query tối đa được skill search chấp nhận.
pub const MAX_QUERY_CHARS: usize = 512;
/// Maximum result count accepted by skill search.
/// Số kết quả tối đa được skill search chấp nhận.
pub const MAX_SEARCH_LIMIT: u16 = 50;

/// Bounded request shared by future CLI, HTTP, and agent adapters.
/// Request bounded dùng chung cho adapter CLI, HTTP và agent sau này.
#[derive(Debug, Clone)]
pub struct SkillSearchRequest {
    pub project_id: Option<u64>,
    pub query: String,
    pub language: Option<String>,
    pub task: Option<String>,
    pub limit: u16,
}

/// Evidence-backed reference metadata returned with a skill result.
/// Metadata reference có evidence được trả cùng kết quả skill.
#[derive(Debug, Clone, Serialize)]
pub struct SkillSearchReference {
    pub relative_path: String,
    pub title: String,
    pub content_checksum: String,
}

/// One ranked skill result without unbounded source content.
/// Một kết quả skill được xếp hạng không kèm source content không giới hạn.
#[derive(Debug, Clone, Serialize)]
pub struct SkillSearchResult {
    pub skill_id: u64,
    pub project_id: Option<u64>,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub source_path: String,
    pub version: String,
    pub content_checksum: String,
    pub source_revision: Option<String>,
    pub status: String,
    pub score: i64,
    pub priority: i32,
    pub matched_fields: Vec<String>,
    pub references: Vec<SkillSearchReference>,
}

/// Complete deterministic search response with explicit project scope.
/// Response search deterministic đầy đủ với project scope rõ ràng.
#[derive(Debug, Clone, Serialize)]
pub struct SkillSearchResponse {
    pub project_id: Option<u64>,
    pub query: String,
    pub terms: Vec<String>,
    pub results: Vec<SkillSearchResult>,
}

/// Search active skills with bounded filters, precedence, and evidence.
/// Tìm skill active với filter bounded, precedence và evidence.
pub async fn search(
    pool: &MySqlPool,
    request: SkillSearchRequest,
) -> Result<SkillSearchResponse, SkillError> {
    validate(&request)?;
    let terms = normalize(&request.query);
    let skills = repository::find_active_for_search(pool, request.project_id).await?;
    let mut candidates = skills
        .into_iter()
        .filter(|skill| valid_current(skill))
        .filter(|skill| matches_filters(skill, &request))
        .filter_map(|skill| rank(skill, &terms))
        .collect::<Vec<_>>();
    let mut effective: std::collections::BTreeMap<(String, String), SkillSearchResult> =
        std::collections::BTreeMap::new();
    for candidate in candidates {
        let key = (candidate.slug.clone(), candidate.version.clone());
        match effective.get(&key) {
            Some(current) if current.project_id.is_some() => {}
            _ => {
                effective.insert(key, candidate);
            }
        }
    }
    let mut candidates = effective.into_values().collect::<Vec<_>>();
    candidates.sort_by(|left, right| {
        right
            .score
            .cmp(&left.score)
            .then_with(|| precedence(&right.project_id).cmp(&precedence(&left.project_id)))
            .then_with(|| right.priority.cmp(&left.priority))
            .then_with(|| left.slug.cmp(&right.slug))
            .then_with(|| left.version.cmp(&right.version))
            .then_with(|| left.skill_id.cmp(&right.skill_id))
    });
    candidates.truncate(request.limit as usize);
    for result in &mut candidates {
        let refs = repository::find_references_by_skill_id(pool, result.skill_id).await?;
        result.references = refs
            .into_iter()
            .filter(valid_reference)
            .map(reference)
            .collect();
    }
    Ok(SkillSearchResponse {
        project_id: request.project_id,
        query: request.query,
        terms,
        results: candidates,
    })
}

/// Validate query, filters, and result bounds before database access.
/// Kiểm tra query, filter và giới hạn trước khi truy cập database.
fn validate(request: &SkillSearchRequest) -> Result<(), SkillError> {
    if request.project_id == Some(0)
        || request.query.trim().is_empty()
        || request.query.chars().count() > MAX_QUERY_CHARS
    {
        return Err(SkillError::InvalidMetadata(
            "invalid skill search request".into(),
        ));
    }
    if request.limit == 0 || request.limit > MAX_SEARCH_LIMIT {
        return Err(SkillError::InvalidMetadata(
            "skill search limit is out of bounds".into(),
        ));
    }
    for value in [request.language.as_deref(), request.task.as_deref()]
        .into_iter()
        .flatten()
    {
        if value.trim().is_empty() || value.chars().count() > 128 {
            return Err(SkillError::InvalidMetadata(
                "skill filter is out of bounds".into(),
            ));
        }
    }
    Ok(())
}

/// Normalize query terms using stable case folding and whitespace splitting.
/// Chuẩn hóa query bằng case folding và tách whitespace ổn định.
fn normalize(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .map(|term| term.to_lowercase())
        .filter(|term| !term.is_empty())
        .collect()
}

/// Ensure an active row carries a server checksum and safe status.
/// Bảo đảm row active có checksum server và status an toàn.
fn valid_current(skill: &Skill) -> bool {
    skill.status.eq_ignore_ascii_case("active")
        && skill.content_checksum.len() == 64
        && skill
            .content_checksum
            .chars()
            .all(|value| value.is_ascii_hexdigit())
}

/// Apply declared language and task metadata filters without semantic inference.
/// Áp dụng filter language/task đã khai báo, không suy luận semantic.
fn matches_filters(skill: &Skill, request: &SkillSearchRequest) -> bool {
    let values = |field: &Option<Value>| {
        field
            .as_ref()
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_lowercase)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    request
        .language
        .as_ref()
        .map(|filter| {
            values(&skill.languages)
                .iter()
                .any(|item| item == &filter.to_lowercase())
        })
        .unwrap_or(true)
        && request
            .task
            .as_ref()
            .map(|filter| {
                values(&skill.tasks)
                    .iter()
                    .any(|item| item == &filter.to_lowercase())
            })
            .unwrap_or(true)
}

/// Rank one skill from evidence-bearing metadata and content fields.
/// Xếp hạng một skill từ metadata và content có evidence.
fn rank(skill: Skill, terms: &[String]) -> Option<SkillSearchResult> {
    let fields = [
        ("slug", skill.slug.to_lowercase(), 100),
        ("name", skill.name.to_lowercase(), 95),
        ("triggers", json_text(&skill.triggers), 70),
        ("tasks", json_text(&skill.tasks), 65),
        ("languages", json_text(&skill.languages), 60),
        ("description", skill.description.to_lowercase(), 40),
        ("content", skill.content.to_lowercase(), 15),
    ];
    let mut matched = Vec::new();
    let mut score = 0;
    for term in terms {
        let mut found = false;
        for (field, value, weight) in &fields {
            if value.contains(term) {
                found = true;
                score += *weight;
                if !matched.iter().any(|item| item == field) {
                    matched.push((*field).into());
                }
            }
        }
        if !found {
            return None;
        }
    }
    Some(SkillSearchResult {
        skill_id: skill.id,
        project_id: skill.project_id,
        slug: skill.slug,
        name: skill.name,
        description: skill.description,
        source_path: skill.source_path,
        version: skill.version,
        content_checksum: skill.content_checksum,
        source_revision: skill.source_revision,
        status: skill.status,
        score,
        priority: skill.priority,
        matched_fields: matched,
        references: Vec::new(),
    })
}

/// Serialize optional JSON metadata for evidence-backed matching.
/// Chuyển metadata JSON tùy chọn thành text để matching có evidence.
fn json_text(value: &Option<Value>) -> String {
    value
        .as_ref()
        .map(Value::to_string)
        .unwrap_or_default()
        .to_lowercase()
}

/// Prefer project-scoped skills over global skills in deterministic ordering.
/// Ưu tiên skill project hơn skill global trong thứ tự deterministic.
fn precedence(project_id: &Option<u64>) -> u8 {
    u8::from(project_id.is_some())
}

/// Validate a reference lifecycle row before exposing its evidence.
/// Kiểm tra lifecycle reference trước khi trả evidence.
fn valid_reference(reference: &SkillReference) -> bool {
    reference.status.eq_ignore_ascii_case("active")
        && reference.content_checksum.len() == 64
        && reference
            .content_checksum
            .chars()
            .all(|value| value.is_ascii_hexdigit())
}

/// Convert a persistent reference into bounded search evidence.
/// Chuyển reference persistent thành evidence search bounded.
fn reference(reference: SkillReference) -> SkillSearchReference {
    SkillSearchReference {
        relative_path: reference.relative_path,
        title: reference.title,
        content_checksum: reference.content_checksum,
    }
}
