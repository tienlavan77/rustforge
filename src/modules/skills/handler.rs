//! Authenticated HTTP adapters for shared skill ingestion.
//! Adapter HTTP đã xác thực cho ingest skill dùng chung.

use axum::{
    Json,
    extract::{Path, State},
};

use super::{
    dto::{SkillRequest, SkillResponse},
    ingest::{SkillIngestOutcome, SkillIngestRequest, SkillIngestSource, ingest},
    model::{SkillMetadata, SkillScope},
};
use crate::{app_state::AppState, shared::error::AppError};

/// Create or update a skill in an explicitly selected scope.
/// Tạo hoặc cập nhật skill trong scope được chọn rõ ràng.
pub async fn create(
    State(state): State<AppState>,
    Json(request): Json<SkillRequest>,
) -> Result<Json<SkillResponse>, AppError> {
    let scope = resolve_scope(request.scope.as_deref(), request.project_id)?;
    let result = ingest(&state.db, to_ingest(scope, request)).await?;
    Ok(Json(response(
        result.outcome,
        result.skill_id,
        result.scope,
        result.slug,
        result.version,
        result.content_checksum,
        result.reference_count,
    )))
}

/// Update a skill while treating the URL scope and slug as authoritative.
/// Cập nhật skill với scope và slug trên URL là nguồn authoritative.
pub async fn update(
    State(state): State<AppState>,
    Path((scope, slug)): Path<(String, String)>,
    Json(mut request): Json<SkillRequest>,
) -> Result<Json<SkillResponse>, AppError> {
    let selected = match scope.as_str() {
        "global" => SkillScope::Global,
        value => SkillScope::Project(
            value
                .parse()
                .map_err(|_| AppError::BadRequest("Invalid project scope".into()))?,
        ),
    };
    if request.slug != slug
        || request
            .project_id
            .is_some_and(|id| selected != SkillScope::Project(id))
    {
        return Err(AppError::BadRequest(
            "Path and body scope/slug conflict".into(),
        ));
    }
    request.slug = slug;
    let result = ingest(&state.db, to_ingest(selected, request)).await?;
    Ok(Json(response(
        result.outcome,
        result.skill_id,
        result.scope,
        result.slug,
        result.version,
        result.content_checksum,
        result.reference_count,
    )))
}

/// Resolve exactly one global or project scope from the request.
/// Xác định chính xác một scope global hoặc project từ request.
fn resolve_scope(scope: Option<&str>, project_id: Option<u64>) -> Result<SkillScope, AppError> {
    match (scope, project_id) {
        (Some("global"), None) => Ok(SkillScope::Global),
        (None, Some(id)) if id > 0 => Ok(SkillScope::Project(id)),
        _ => Err(AppError::BadRequest(
            "Provide exactly one explicit skill scope".into(),
        )),
    }
}

/// Convert an HTTP DTO into the shared ingest request.
/// Chuyển DTO HTTP thành request ingest dùng chung.
fn to_ingest(scope: SkillScope, request: SkillRequest) -> SkillIngestRequest {
    SkillIngestRequest {
        scope,
        source: SkillIngestSource::Api,
        metadata: SkillMetadata {
            slug: request.slug,
            name: request.name,
            description: request.description,
            version: request.version,
            languages: request.languages,
            tasks: request.tasks,
            triggers: request.triggers,
            priority: request.priority,
            precedence: request.precedence.unwrap_or_else(|| {
                if matches!(scope, SkillScope::Global) {
                    "global".into()
                } else {
                    "project".into()
                }
            }),
            source_path: "api".into(),
        },
        content: request.content,
        references: request.references,
    }
}

/// Map the typed ingest result to a secret-free HTTP response.
/// Ánh xạ kết quả ingest typed thành response HTTP không lộ secret.
fn response(
    outcome: SkillIngestOutcome,
    skill_id: u64,
    scope: SkillScope,
    slug: String,
    version: String,
    checksum: String,
    reference_count: usize,
) -> SkillResponse {
    SkillResponse {
        outcome: format!("{outcome:?}").to_lowercase(),
        skill_id,
        project_id: match scope {
            SkillScope::Global => None,
            SkillScope::Project(id) => Some(id),
        },
        slug,
        version,
        content_checksum: checksum,
        reference_count,
    }
}
