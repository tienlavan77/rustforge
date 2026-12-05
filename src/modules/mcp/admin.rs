//! Authenticated MCP control-plane routes, separate from agent JSON-RPC.
//! Route quản trị MCP đã xác thực, tách khỏi JSON-RPC của agent.

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Extension, Path, Query, State},
    middleware,
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    app_state::AppState,
    modules::auth::middleware::{AuthenticatedUser, authenticate_with_app_state, require_role},
    server::middleware::request_id::RequestId,
};

use super::{
    audit,
    error::McpAdminError,
    http, operations,
    persistence::{self, Mutation, Operation, Receipt},
};

#[derive(Deserialize)]
struct AuditQuery {
    limit: Option<u32>,
    before: Option<u64>,
    confirm: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Registration {
    name: String,
    version: String,
    expected_revision: u64,
    mutation_id: uuid::Uuid,
    reason_code: persistence::Reason,
}

/// Build bounded control-plane routes gated by database-backed Admin roles.
/// Tạo route control plane có giới hạn, kiểm tra role Admin từ database.
pub fn routes(state: AppState) -> Router<AppState> {
    Router::new()
        .route("/api/mcp/admin/tools", get(list_tools).post(register))
        .route("/api/mcp/admin/v1/tools", get(list_tools).post(register))
        .route(
            "/api/mcp/admin/tools/{name}/{version}/{action}",
            post(transition),
        )
        .route(
            "/api/mcp/admin/v1/tools/{name}/{version}/{action}",
            post(transition),
        )
        .route(
            "/api/mcp/admin/tools/{name}/{version}/{action}/approval/{step}",
            post(approve),
        )
        .route(
            "/api/mcp/admin/v1/tools/{name}/{version}/{action}/approval/{step}",
            post(approve),
        )
        .route("/api/mcp/admin/audit", get(list_audit))
        .route("/api/mcp/admin/v1/audit", get(list_audit))
        .route("/api/mcp/admin/metrics", get(metrics))
        .route("/api/mcp/admin/v1/metrics", get(metrics))
        .route("/api/mcp/admin/reconcile", get(reconcile))
        .route("/api/mcp/admin/v1/reconcile", get(reconcile))
        .route("/api/mcp/admin/backup", get(backup_manifest))
        .route("/api/mcp/admin/v1/backup", get(backup_manifest))
        .route("/api/mcp/admin/audit/verify", get(verify_audit))
        .route("/api/mcp/admin/v1/audit/verify", get(verify_audit))
        .route("/api/mcp/admin/audit/export", get(export_audit))
        .route("/api/mcp/admin/v1/audit/export", get(export_audit))
        .route("/api/mcp/admin/audit/archive", post(archive_audit))
        .route("/api/mcp/admin/v1/audit/archive", post(archive_audit))
        .route_layer(middleware::from_fn_with_state(
            "Admin".to_string(),
            require_role,
        ))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            authenticate_with_app_state,
        ))
        .layer(DefaultBodyLimit::max(16 * 1024))
        .layer(middleware::from_fn_with_state(state, http::bound_request))
}

/// List validated registry metadata without serializing manifests.
/// Liệt kê metadata registry đã kiểm tra mà không trả manifest.
async fn list_tools(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<Value>, McpAdminError> {
    charge(&state, user.id, false).await?;
    state.mcp_http.sync_persistent(&state.db).await?;
    let (revision, tools) = state.mcp_http.admin_snapshot();
    Ok(Json(json!({"revision":revision,"tools":tools})))
}

/// Register only a known compiled tool definition.
/// Chỉ đăng ký định nghĩa tool đã biên dịch và có trong allowlist.
async fn register(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Extension(request_id): Extension<RequestId>,
    Json(body): Json<Registration>,
) -> Result<Json<Value>, McpAdminError> {
    let request = Mutation {
        expected_revision: body.expected_revision,
        mutation_id: body.mutation_id,
        reason_code: body.reason_code,
    };
    let receipt = persist(
        &state,
        user.id,
        &request_id.0,
        (&body.name, &body.version),
        Operation::Register,
        request,
    )
    .await?;
    Ok(receipt)
}

/// Dispatch a fixed lifecycle operation without trusting actor identity in JSON.
/// Điều phối thao tác vòng đời cố định, không lấy danh tính actor từ JSON.
async fn transition(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Extension(request_id): Extension<RequestId>,
    Path((name, version, action)): Path<(String, String, String)>,
    Json(request): Json<Mutation>,
) -> Result<Json<Value>, McpAdminError> {
    let operation = Operation::parse(&action).ok_or(McpAdminError::NotFound)?;
    persist(
        &state,
        user.id,
        &request_id.0,
        (&name, &version),
        operation,
        request,
    )
    .await
}

/// Publish a committed change to the runtime, reporting pending recovery independently.
/// Đưa thay đổi đã commit vào runtime, báo phục hồi đang chờ riêng biệt.
async fn persist(
    state: &AppState,
    actor: u64,
    correlation: &str,
    (name, version): (&str, &str),
    operation: Operation,
    request: Mutation,
) -> Result<Json<Value>, McpAdminError> {
    charge(state, actor, true).await?;
    state.mcp_http.verify_audit(&state.db).await?;
    state.mcp_http.sync_persistent(&state.db).await?;
    let receipt: Receipt = match persistence::mutate(
        &state.db,
        actor,
        correlation,
        name,
        version,
        operation,
        request,
    )
    .await
    {
        Ok(value) => {
            state.mcp_http.record(
                "mcp_admin_mutations_total",
                operation.code(),
                "committed_response",
            );
            value
        }
        Err(error) => {
            state.mcp_http.record(
                "mcp_admin_mutations_total",
                operation.code(),
                "rejected_or_failed",
            );
            if matches!(
                error,
                McpAdminError::PolicyRequired | McpAdminError::ApprovalRequired
            ) {
                state
                    .mcp_http
                    .record("mcp_policy_denials_total", error.code(), "rejected");
            }
            return Err(error);
        }
    };
    let projected = state.mcp_http.sync_persistent(&state.db).await.is_ok();
    if !projected {
        tracing::warn!(
            revision = receipt.revision,
            "MCP committed projection requires reconciliation"
        );
    }
    Ok(Json(
        json!({"receipt":receipt,"outcome":"committed","projection":if projected {"current"} else {"pending"}}),
    ))
}

/// Query bounded audit history with a deterministic event cursor.
/// Truy vấn lịch sử audit có giới hạn bằng cursor event ổn định.
async fn list_audit(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(query): Query<AuditQuery>,
) -> Result<Json<Vec<audit::AuditEvent>>, McpAdminError> {
    charge(&state, user.id, false).await?;
    Ok(Json(
        audit::list(&state.db, query.limit.unwrap_or(50), query.before).await?,
    ))
}

/// Verify the audit chain without returning event contents.
/// Verify chuỗi audit mà không trả nội dung event.
async fn verify_audit(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Extension(request): Extension<RequestId>,
) -> Result<Json<Value>, McpAdminError> {
    charge(&state, user.id, false).await?;
    let result = state.mcp_http.verify_audit(&state.db).await;
    tracing::info!(actor_id = user.id, correlation_id = %request.0,
        outcome = if result.is_ok() { "verified" } else { "failed" }, "MCP audit verification");
    let events = result?;
    Ok(Json(json!({"status":"verified","events":events})))
}

/// Export bounded redacted audit metadata in deterministic order.
/// Export metadata audit đã lọc, có giới hạn và deterministic.
async fn export_audit(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Extension(request): Extension<RequestId>,
    Query(query): Query<AuditQuery>,
) -> Result<Json<Value>, McpAdminError> {
    charge(&state, user.id, false).await?;
    let rows = audit::list(&state.db, query.limit.unwrap_or(50).min(100), query.before).await?;
    tracing::info!(actor_id = user.id, correlation_id = %request.0, rows = rows.len(), "MCP audit export");
    Ok(Json(
        json!({"format":"mcp-audit-v1","items":rows,"redacted":true}),
    ))
}

/// Soft-archive old audit rows under an explicit Admin control-plane request.
/// Soft-archive row audit cũ qua request control plane Admin rõ ràng.
async fn archive_audit(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Extension(request): Extension<RequestId>,
    Query(query): Query<AuditQuery>,
) -> Result<Json<Value>, McpAdminError> {
    charge(&state, user.id, true).await?;
    let before = query
        .before
        .ok_or(McpAdminError::Conflict("archive_cursor_required"))?;
    if query.confirm != Some(true) {
        return Err(McpAdminError::ApprovalRequired);
    }
    let archived = audit::archive_before(&state.db, before).await?;
    tracing::info!(actor_id = user.id, correlation_id = %request.0, rows = archived, "MCP audit soft archive");
    state
        .mcp_http
        .record("mcp_audit_archive_total", "soft_archive", "committed");
    Ok(Json(
        json!({"outcome":"committed","archived":archived,"deletion":"not_performed"}),
    ))
}

/// Return metadata-only backup evidence after integrity verification.
/// Trả metadata backup sau khi verify integrity.
async fn backup_manifest(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<Value>, McpAdminError> {
    charge(&state, user.id, false).await?;
    Ok(Json(
        serde_json::to_value(super::backup::manifest(&state.db).await?)
            .unwrap_or_else(|_| json!({"error":"serialization"})),
    ))
}

/// Enforce the shared budget and count denials using fixed labels.
/// Áp dụng hạn mức dùng chung và đếm từ chối bằng nhãn cố định.
async fn charge(state: &AppState, user: u64, write: bool) -> Result<(), McpAdminError> {
    let result = operations::charge(
        &state.db,
        user,
        if write {
            operations::Budget::Mutation
        } else {
            operations::Budget::Query
        },
    )
    .await;
    if matches!(result, Err(McpAdminError::RateLimit(_))) {
        state.mcp_http.record(
            "mcp_rate_limit_rejections_total",
            if write { "mutation" } else { "query" },
            "rejected",
        );
    } else if result.is_err() {
        state.mcp_http.record(
            "mcp_rate_limit_backend_errors_total",
            if write { "mutation" } else { "query" },
            "failure",
        );
    }
    result
}

/// Export bounded process metrics to an authenticated operator.
/// Trả metric tiến trình có giới hạn cho operator đã xác thực.
async fn metrics(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<Value>, McpAdminError> {
    charge(&state, user.id, false).await?;
    let mut result = state.mcp_http.operational_snapshot();
    result["mcp_audit_events_total"] = json!(audit::outcome_counts(&state.db).await?);
    Ok(Json(result))
}

/// Validate the durable projection without modifying the registry or audit.
/// Kiểm tra projection bền vững mà không sửa registry hay audit.
async fn reconcile(State(state): State<AppState>) -> Result<Json<Value>, McpAdminError> {
    let (revision, tools, _) = persistence::projection(&state.db).await?;
    Ok(Json(
        json!({"dry_run":true,"revision":revision,"tools":tools.len(),"status":"consistent"}),
    ))
}

/// Apply an approval step using the same authentication boundary as mutations.
/// Thực hiện bước phê duyệt qua cùng boundary xác thực với mutation.
async fn approve(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Extension(correlation): Extension<RequestId>,
    Path((name, version, action, step)): Path<(String, String, String, String)>,
    Json(request): Json<Mutation>,
) -> Result<Json<Value>, McpAdminError> {
    charge(&state, user.id, true).await?;
    state.mcp_http.verify_audit(&state.db).await?;
    let operation = Operation::parse(&action).ok_or(McpAdminError::NotFound)?;
    let approve = match step.as_str() {
        "request" => false,
        "grant" => true,
        _ => return Err(McpAdminError::NotFound),
    };
    Ok(Json(
        persistence::approval(
            &state.db,
            user.id,
            &correlation.0,
            (&name, &version),
            operation,
            request,
            approve,
        )
        .await?,
    ))
}
