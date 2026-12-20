//! Durable MCP registry, validated compiled manifests and atomic mutation receipts.
//! Registry MCP bền vững, manifest biên dịch đã kiểm tra và biên nhận nguyên tử.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{MySqlConnection, MySqlPool};
use uuid::Uuid;

use super::{
    audit,
    error::McpAdminError,
    integrity,
    policy::Rule,
    registry::{ToolDefinition, ToolStatus, handler_from_key, handler_key, schema_hash},
    server::builtin_definitions,
};

const PREVIEW: &str = "skills_discover_preview";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Operation {
    Register,
    Publish,
    Enable,
    Drain,
    Disable,
    Remove,
}

impl Operation {
    /// Parse only the fixed lifecycle segments exposed by the control plane.
    /// Chỉ nhận các segment vòng đời cố định mà control plane cung cấp.
    pub(super) fn parse(action: &str) -> Option<Self> {
        Some(match action {
            "publish" => Self::Publish,
            "enable" => Self::Enable,
            "drain" => Self::Drain,
            "disable" => Self::Disable,
            "remove" => Self::Remove,
            _ => return None,
        })
    }

    /// Identify lifecycle operations requiring two distinct administrators.
    /// Xác định thao tác vòng đời cần hai quản trị viên riêng biệt.
    fn protected(self) -> bool {
        matches!(self, Self::Drain | Self::Disable | Self::Remove)
    }

    /// Return the fixed audit operation name.
    /// Trả tên thao tác audit cố định.
    pub(super) fn code(self) -> &'static str {
        match self {
            Self::Register => "register",
            Self::Publish => "publish",
            Self::Enable => "enable",
            Self::Drain => "drain",
            Self::Disable => "disable",
            Self::Remove => "remove",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Reason {
    Maintenance,
    Release,
    Validation,
}

impl Reason {
    /// Parse one bounded reason accepted by both local and HTTP lifecycle adapters.
    /// Phân tích một reason giới hạn được cả adapter lifecycle local và HTTP chấp nhận.
    pub(super) fn parse(value: &str) -> Option<Self> {
        match value {
            "maintenance" => Some(Self::Maintenance),
            "release" => Some(Self::Release),
            "validation" => Some(Self::Validation),
            _ => None,
        }
    }

    /// Return a bounded reason without accepting arbitrary diagnostic text.
    /// Trả lý do có giới hạn, không nhận nội dung chẩn đoán tùy ý.
    fn code(&self) -> &'static str {
        match self {
            Self::Maintenance => "maintenance",
            Self::Release => "release",
            Self::Validation => "validation",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Mutation {
    pub expected_revision: u64,
    pub mutation_id: Uuid,
    pub reason_code: Reason,
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Receipt {
    pub revision: u64,
    pub mutation_id: Uuid,
    pub operation: OperationReceipt,
    pub name: String,
    pub version: String,
    pub status: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct OperationReceipt(String);

#[derive(sqlx::FromRow)]
struct Row {
    id: u64,
    name: String,
    version: String,
    description: String,
    input_schema: sqlx::types::Json<Value>,
    schema_hash: String,
    handler: String,
    handler_key: String,
    status: String,
}

/// Map status to its persisted, fixed spelling.
/// Ánh xạ trạng thái sang tên cố định trong database.
pub(super) fn status_code(status: ToolStatus) -> &'static str {
    match status {
        ToolStatus::Draft => "draft",
        ToolStatus::Published => "published",
        ToolStatus::Enabled => "enabled",
        ToolStatus::Draining => "draining",
        ToolStatus::Disabled => "disabled",
        ToolStatus::Removed => "removed",
    }
}

/// Return an exact compiled manifest; preview uses the same read-only handler and schema.
/// Trả manifest biên dịch chính xác; preview dùng cùng handler chỉ đọc và schema.
fn manifest(name: &str) -> Option<ToolDefinition> {
    let template = if name == PREVIEW {
        "skills_discover"
    } else {
        name
    };
    let mut item = builtin_definitions()
        .into_iter()
        .find(|tool| tool.name == template)?;
    item.name = name.to_owned();
    Some(item)
}

/// Insert a manifest and its required capabilities on the same connection.
/// Ghi manifest và capability cần thiết trên cùng kết nối.
async fn insert(
    conn: &mut MySqlConnection,
    item: &ToolDefinition,
    status: &str,
) -> Result<u64, McpAdminError> {
    let id = sqlx::query("INSERT INTO mcp_tools (name,version,description,input_schema,schema_hash,handler,handler_key,status) VALUES (?,?,?,?,?,?,?,?)")
        .bind(&item.name).bind(&item.version).bind(&item.description).bind(sqlx::types::Json(&item.input_schema))
        .bind(&item.schema_hash).bind(handler_key(item.handler)).bind(handler_key(item.handler)).bind(status)
        .execute(&mut *conn).await?.last_insert_id();
    for cap in &item.capabilities {
        sqlx::query("INSERT INTO mcp_tool_capabilities (tool_id,capability) VALUES (?,?)")
            .bind(id)
            .bind(format!("{cap:?}"))
            .execute(&mut *conn)
            .await?;
    }
    Ok(id)
}

/// Seed default manifests once and validate the complete projection before serving traffic.
/// Khởi tạo manifest mặc định một lần và kiểm tra projection trước khi phục vụ.
pub(super) async fn initialize(
    pool: &MySqlPool,
) -> Result<(u64, Vec<ToolDefinition>, Vec<Rule>), McpAdminError> {
    let mut tx = pool.begin().await?;
    let current: u64 =
        sqlx::query_scalar("SELECT revision FROM mcp_registry_head WHERE singleton=1 FOR UPDATE")
            .fetch_one(&mut *tx)
            .await?;
    {
        for item in builtin_definitions() {
            let exists: Option<u64> =
                sqlx::query_scalar("SELECT id FROM mcp_tools WHERE name=? AND version=?")
                    .bind(&item.name)
                    .bind(&item.version)
                    .fetch_optional(&mut *tx)
                    .await?;
            if let Some(existing_id) = exists {
                if matches!(
                    item.name.as_str(),
                    "code_search"
                        | "code_read"
                        | "file_read"
                        | "code_grep"
                        | "edit_begin"
                        | "edit_status"
                        | "edit_diff"
                        | "edit_file"
                        | "write_file"
                        | "delete_file"
                        | "apply_patch"
                        | "edit_review"
                        | "edit_commit"
                        | "edit_discard"
                        | "cargo"
                        | "git"
                        | "node"
                        | "npm"
                        | "session_search"
                        | "session_read"
                ) {
                    sqlx::query(
                        "UPDATE mcp_tools SET description=?, input_schema=?, schema_hash=? WHERE id=?",
                    )
                    .bind(&item.description)
                    .bind(sqlx::types::Json(&item.input_schema))
                    .bind(&item.schema_hash)
                    .bind(existing_id)
                    .execute(&mut *tx)
                    .await?;
                }
                continue;
            }
            let id = insert(&mut tx, &item, "enabled").await?;
            let scopes = if matches!(
                item.name.as_str(),
                "code_search"
                    | "code_read"
                    | "file_read"
                    | "code_grep"
                    | "edit_begin"
                    | "edit_status"
                    | "edit_diff"
                    | "edit_file"
                    | "write_file"
                    | "delete_file"
                    | "apply_patch"
                    | "edit_review"
                    | "edit_commit"
                    | "edit_discard"
                    | "cargo"
                    | "git"
                    | "node"
                    | "npm"
                    | "session_search"
                    | "session_read"
            ) {
                vec![("project", "admin")]
            } else {
                vec![("global", "authenticated"), ("project", "admin")]
            };
            for (scope, role) in scopes {
                for cap in &item.capabilities {
                    sqlx::query("INSERT INTO mcp_tool_policies (tool_id,scope,principal_role,capability,effect) VALUES (?,?,?,?, 'allow')")
                        .bind(id).bind(scope).bind(role)
                        .bind(format!("{cap:?}")).execute(&mut *tx).await?;
                }
            }
        }
    }
    validate_head(&mut tx, current).await?;
    let definitions = load(&mut tx).await?;
    let rules = rules(&mut tx).await?;
    tx.commit().await?;
    Ok((current, definitions, rules))
}

/// Rebuild a consistent, verified projection from one database snapshot.
/// Dựng projection nhất quán đã kiểm tra từ một snapshot database.
pub(super) async fn projection(
    pool: &MySqlPool,
) -> Result<(u64, Vec<ToolDefinition>, Vec<Rule>), McpAdminError> {
    let mut tx = pool.begin().await?;
    let revision = sqlx::query_scalar(
        "SELECT revision FROM mcp_registry_head WHERE singleton=1 LOCK IN SHARE MODE",
    )
    .fetch_one(&mut *tx)
    .await?;
    validate_head(&mut tx, revision).await?;
    let definitions = load(&mut tx).await?;
    let rules = rules(&mut tx).await?;
    tx.commit().await?;
    Ok((revision, definitions, rules))
}

/// Reject missing revision receipts and inconsistent durable heads.
/// Từ chối biên nhận revision bị thiếu và head bền vững không nhất quán.
async fn validate_head(conn: &mut MySqlConnection, revision: u64) -> Result<(), McpAdminError> {
    let (count, first, last, valid): (i64, Option<u64>, Option<u64>, i64) = sqlx::query_as(
        "SELECT COUNT(*), MIN(revision), MAX(revision), COUNT(receipt) FROM mcp_registry_revisions",
    )
    .fetch_one(conn)
    .await?;
    if (revision == 1 && count == 0)
        || (first == Some(2)
            && last == Some(revision)
            && count == valid
            && u64::try_from(count).ok() == revision.checked_sub(1))
    {
        Ok(())
    } else {
        Err(McpAdminError::Unavailable)
    }
}

/// Read bounded active rules and fail closed if the audit dependency cannot be read.
/// Đọc rule active có giới hạn và dừng an toàn nếu không đọc được audit.
async fn rules(conn: &mut MySqlConnection) -> Result<Vec<Rule>, McpAdminError> {
    sqlx::query("SELECT event_id FROM mcp_audit_events LIMIT 1")
        .fetch_optional(&mut *conn)
        .await?;
    let rows: Vec<Rule> = sqlx::query_as("SELECT t.name,p.scope,p.project_id,p.principal_role,p.capability,p.effect FROM mcp_tool_policies p JOIN mcp_tools t ON t.id=p.tool_id WHERE p.status='active' ORDER BY p.policy_id LIMIT 129")
        .fetch_all(conn).await?;
    if rows.len() > 128
        || rows.iter().any(|r| {
            !matches!(
                (r.scope.as_str(), r.principal_role.as_str()),
                ("global", "authenticated") | ("project", "admin")
            ) || (r.scope == "global" && r.project_id.is_some())
                || !matches!(r.effect.as_str(), "allow" | "deny")
                || !manifest(&r.name).is_some_and(|item| {
                    item.capabilities
                        .iter()
                        .any(|cap| format!("{cap:?}") == r.capability)
                })
        })
    {
        return Err(McpAdminError::Unavailable);
    }
    Ok(rows)
}

/// Evaluate every required capability with wildcard grants and deny precedence for stdio.
/// Kiểm tra mọi capability cần thiết với grant wildcard và ưu tiên deny cho stdio.
pub(super) async fn stdio_visible_names(
    pool: &MySqlPool,
    project_id: Option<u64>,
) -> Result<std::collections::BTreeSet<String>, McpAdminError> {
    let mut tx = pool.begin().await?;
    let definitions = load(&mut tx).await?;
    let rules = rules(&mut tx).await?;
    tx.commit().await?;
    Ok(super::policy::allowed(
        definitions.iter().filter(|definition| {
            definition.status == ToolStatus::Enabled
                && (project_id.is_some()
                    || !matches!(
                        definition.name.as_str(),
                        "code_search"
                            | "code_read"
                            | "file_read"
                            | "code_grep"
                            | "edit_begin"
                            | "edit_status"
                            | "edit_diff"
                            | "edit_file"
                            | "write_file"
                            | "delete_file"
                            | "apply_patch"
                            | "edit_review"
                            | "edit_commit"
                            | "edit_discard"
                            | "cargo"
                            | "git"
                            | "node"
                            | "npm"
                            | "session_search"
                            | "session_read"
                    ))
        }),
        &rules,
        project_id,
    ))
}

/// Ensure the default project CodeSearch allow exists unless an explicit wildcard deny is active.
/// Bảo đảm allow CodeSearch project mặc định tồn tại nếu không có deny wildcard tường minh.
async fn ensure_code_search_project_policy(
    conn: &mut MySqlConnection,
    tool_id: u64,
    capability: &str,
) -> Result<(), McpAdminError> {
    let denied: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM mcp_tool_policies WHERE tool_id=? AND scope='project' AND project_id IS NULL AND principal_role='admin' AND capability=? AND effect='deny' AND status='active')")
        .bind(tool_id).bind(capability)
        .fetch_one(&mut *conn)
        .await?;
    if denied {
        return Ok(());
    }
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM mcp_tool_policies WHERE tool_id=? AND scope='project' AND project_id IS NULL AND principal_role='admin' AND capability=? AND effect='allow' AND status='active')")
        .bind(tool_id).bind(capability)
        .fetch_one(&mut *conn)
        .await?;
    if !exists {
        sqlx::query("INSERT INTO mcp_tool_policies (tool_id,scope,principal_role,capability,effect,status) VALUES (?,'project','admin',?,'allow','active')")
            .bind(tool_id).bind(capability)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

/// Validate rows against immutable compiled manifest evidence before loading them.
/// Kiểm tra các dòng bằng manifest biên dịch bất biến trước khi nạp.
async fn load(conn: &mut MySqlConnection) -> Result<Vec<ToolDefinition>, McpAdminError> {
    let rows: Vec<Row> = sqlx::query_as("SELECT id,name,version,description,input_schema,schema_hash,handler,handler_key,status FROM mcp_tools ORDER BY id LIMIT 32")
        .fetch_all(&mut *conn).await?;
    if rows.len() > builtin_definitions().len() + 1 {
        return Err(McpAdminError::Unavailable);
    }
    let mut definitions = Vec::new();
    for row in rows {
        let mut item = manifest(&row.name).ok_or(McpAdminError::Unavailable)?;
        let caps: Vec<String> = sqlx::query_scalar("SELECT capability FROM mcp_tool_capabilities WHERE tool_id=? ORDER BY capability LIMIT 3")
            .bind(row.id).fetch_all(&mut *conn).await?;
        let mut expected: Vec<_> = item
            .capabilities
            .iter()
            .map(|cap| format!("{cap:?}"))
            .collect();
        expected.sort();
        if row.version != item.version
            || row.description != item.description
            || row.input_schema.0 != item.input_schema
            || row.schema_hash != item.schema_hash
            || handler_from_key(&row.handler_key) != Some(item.handler)
            || !matches!(
                (row.handler.as_str(), row.handler_key.as_str()),
                ("skills_discover", "skills_discover")
                    | ("skills_load", "skills_load")
                    | ("skills_discover_and_load", "skills_discover_and_load")
                    | ("code_search", "code_search")
                    | ("code_read", "code_read")
                    | ("file_read", "file_read")
                    | ("code_grep", "code_grep")
                    | ("SkillsDiscover", "skills_discover")
                    | ("SkillsLoad", "skills_load")
                    | ("SkillsDiscoverAndLoad", "skills_discover_and_load")
                    | ("CodeSearch", "code_search")
                    | ("CodeRead", "code_read")
                    | ("CodeGrep", "code_grep")
                    | ("edit_begin", "edit_begin")
                    | ("edit_status", "edit_status")
                    | ("edit_diff", "edit_diff")
                    | ("edit_file", "edit_file")
                    | ("write_file", "write_file")
                    | ("delete_file", "delete_file")
                    | ("apply_patch", "apply_patch")
                    | ("edit_review", "edit_review")
                    | ("edit_commit", "edit_commit")
                    | ("edit_discard", "edit_discard")
                    | ("cargo", "cargo")
                    | ("git", "git")
                    | ("node", "node")
                    | ("npm", "npm")
                    | ("session_search", "session_search")
                    | ("session_read", "session_read")
            )
            || caps != expected
        {
            return Err(McpAdminError::Unavailable);
        }
        item.status = match row.status.as_str() {
            "draft" => ToolStatus::Draft,
            "published" => ToolStatus::Published,
            "enabled" => ToolStatus::Enabled,
            "draining" => ToolStatus::Draining,
            "disabled" => ToolStatus::Disabled,
            "removed" => ToolStatus::Removed,
            _ => return Err(McpAdminError::Unavailable),
        };
        definitions.push(item);
    }
    Ok(definitions)
}

/// Verify durable evidence and commit manifest, revision, receipt and audit atomically.
/// Kiểm tra bằng chứng bền vững rồi commit manifest, revision, receipt và audit nguyên tử.
pub(super) async fn mutate(
    pool: &MySqlPool,
    actor: u64,
    correlation: &str,
    name: &str,
    version: &str,
    operation: Operation,
    request: Mutation,
) -> Result<Receipt, McpAdminError> {
    let item = manifest(name)
        .filter(|item| item.version == version)
        .ok_or(McpAdminError::NotFound)?;
    let id = request.mutation_id.to_string();
    let hash = mutation_hash(actor, name, version, operation, &request);
    let mut tx = pool.begin().await?;
    let current: u64 =
        sqlx::query_scalar("SELECT revision FROM mcp_registry_head WHERE singleton=1 FOR UPDATE")
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(McpAdminError::UnavailableCause("registry_head_missing"))?;
    validate_head(&mut tx, current).await?;
    integrity::verify_on(&mut tx).await?;
    if let Some((previous, receipt)) =
        sqlx::query_as::<_, (Option<String>, Option<sqlx::types::Json<Receipt>>)>(
            "SELECT payload_hash,receipt FROM mcp_registry_revisions WHERE mutation_id=?",
        )
        .bind(&id)
        .fetch_optional(&mut *tx)
        .await?
    {
        return if previous.as_deref() == Some(&hash) {
            receipt
                .map(|value| value.0)
                .ok_or(McpAdminError::Unavailable)
        } else {
            Err(McpAdminError::Conflict("mutation_id_conflict"))
        };
    }
    let old: Option<String> =
        sqlx::query_scalar("SELECT status FROM mcp_tools WHERE name=? AND version=?")
            .bind(name)
            .bind(version)
            .fetch_optional(&mut *tx)
            .await?;
    let approved = if operation.protected() && current == request.expected_revision {
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mcp_approval_requests a JOIN users u ON u.id=a.approved_by AND u.is_active=1
            JOIN user_roles ur ON ur.user_id=u.id JOIN roles r ON r.id=ur.role_id AND r.role_key='admin'
            WHERE a.mutation_id=? AND a.payload_hash=? AND a.requested_by=? AND a.consumed=0 AND a.expires_at>UTC_TIMESTAMP(6)")
            .bind(&id).bind(&hash).bind(actor).fetch_one(&mut *tx).await?;
        count == 1
    } else {
        false
    };
    let next = match (operation, old.as_deref()) {
        _ if current != request.expected_revision => {
            Err(McpAdminError::Conflict("registry_revision_conflict"))
        }
        (operation, _) if operation.protected() && !approved => {
            Err(McpAdminError::ApprovalRequired)
        }
        (Operation::Drain, Some("enabled")) => Ok("draining"),
        (Operation::Disable, Some("draining")) => Ok("disabled"),
        (Operation::Remove, Some("disabled")) => Ok("removed"),
        (Operation::Register, None) if manifest(name).is_some() => Ok("draft"),
        (Operation::Publish, Some("draft")) => Ok("published"),
        (Operation::Enable, Some("published" | "disabled")) if name == PREVIEW => {
            // This compiled alias only searches skills and inherits the established scope split.
            let policy = rules(&mut tx).await?;
            let allows_global =
                super::policy::allowed(std::iter::once(&item), &policy, None).contains(name);
            let allows_project =
                super::policy::allowed(std::iter::once(&item), &policy, Some(0)).contains(name);
            if allows_global && allows_project {
                Ok("enabled")
            } else {
                Err(McpAdminError::PolicyRequired)
            }
        }
        (Operation::Enable, Some("published" | "disabled")) => Ok("enabled"),
        // An enabled legacy CodeSearch row may still be missing its default policy.
        // Bản ghi CodeSearch legacy đã enabled vẫn có thể thiếu policy mặc định.
        (Operation::Enable, Some("enabled")) if name == "code_search" => Ok("enabled"),
        _ => Err(McpAdminError::Conflict("invalid_transition")),
    };
    let resource = format!("{name}:{version}");
    let next = match next {
        Ok(next) => next,
        Err(error) => {
            audit::append(
                &mut tx,
                &id,
                actor,
                operation.code(),
                &resource,
                "rejected",
                error.code(),
                current,
                correlation,
            )
            .await?;
            tx.commit().await?;
            return Err(error);
        }
    };
    if old.is_none() {
        let tool_id = insert(&mut tx, &item, next).await?;
        if matches!(name, "code_search" | "code_grep") {
            ensure_code_search_project_policy(
                &mut tx,
                tool_id,
                if name == "code_grep" {
                    "CodeGrep"
                } else {
                    "CodeSearch"
                },
            )
            .await?;
        } else {
            for (scope, role) in [("global", "authenticated"), ("project", "admin")] {
                for capability in &item.capabilities {
                    sqlx::query("INSERT INTO mcp_tool_policies (tool_id,scope,principal_role,capability,effect) VALUES (?,?,?,?, 'allow')")
                        .bind(tool_id)
                        .bind(scope)
                        .bind(role)
                        .bind(format!("{capability:?}"))
                        .execute(&mut *tx)
                        .await?;
                }
            }
        }
    } else {
        if operation == Operation::Enable && matches!(name, "code_search" | "code_grep") {
            let tool_id: u64 =
                sqlx::query_scalar("SELECT id FROM mcp_tools WHERE name=? AND version=?")
                    .bind(name)
                    .bind(version)
                    .fetch_one(&mut *tx)
                    .await?;
            ensure_code_search_project_policy(
                &mut tx,
                tool_id,
                if name == "code_grep" {
                    "CodeGrep"
                } else {
                    "CodeSearch"
                },
            )
            .await?;
        }
        sqlx::query("UPDATE mcp_tools SET status=?, removed_at=IF(?='removed',UTC_TIMESTAMP(6),NULL) WHERE name=? AND version=?")
            .bind(next).bind(next)
            .bind(name)
            .bind(version)
            .execute(&mut *tx)
            .await?;
    }
    if operation.protected() {
        // Consume the exact approval only if it remains unexpired at commit time.
        let result = sqlx::query("UPDATE mcp_approval_requests SET consumed=1 WHERE mutation_id=? AND consumed=0 AND expires_at>UTC_TIMESTAMP(6)")
            .bind(&id).execute(&mut *tx).await?;
        if result.rows_affected() != 1 {
            return Err(McpAdminError::ApprovalRequired);
        }
    }
    let revision = current.checked_add(1).ok_or(McpAdminError::Unavailable)?;
    let receipt = Receipt {
        revision,
        mutation_id: request.mutation_id,
        operation: OperationReceipt(operation.code().into()),
        name: name.into(),
        version: version.into(),
        status: next.into(),
    };
    sqlx::query("INSERT INTO mcp_registry_revisions (revision,mutation_id,actor_id,operation,payload_hash,receipt) VALUES (?,?,?,?,?,?)")
        .bind(revision).bind(&id).bind(actor).bind(operation.code()).bind(hash).bind(sqlx::types::Json(&receipt)).execute(&mut *tx).await?;
    sqlx::query("UPDATE mcp_registry_head SET revision=? WHERE singleton=1")
        .bind(revision)
        .execute(&mut *tx)
        .await?;
    audit::append(
        &mut tx,
        &id,
        actor,
        operation.code(),
        &resource,
        "committed",
        request.reason_code.code(),
        revision,
        correlation,
    )
    .await?;
    tx.commit().await?;
    Ok(receipt)
}

/// Apply a local mutation with a DB-backed Admin and the caller's exact revision, UUID and reason.
/// Áp dụng mutation local bằng Admin từ DB và đúng revision, UUID, reason của người gọi.
pub(crate) async fn local_mutate(
    pool: &MySqlPool,
    name: &str,
    version: &str,
    action: &str,
    expected_revision: u64,
    mutation_id: Uuid,
    reason_code: &str,
) -> Result<Receipt, McpAdminError> {
    let actor: u64 = sqlx::query_scalar(
        "SELECT u.id FROM users u JOIN user_roles ur ON ur.user_id=u.id JOIN roles r ON r.id=ur.role_id WHERE u.is_active=1 AND r.role_key='admin' ORDER BY u.id LIMIT 1",
    )
    .fetch_optional(pool)
    .await?
    .ok_or(McpAdminError::UnavailableCause("actor_missing"))?;
    let operation = Operation::parse(action).ok_or(McpAdminError::NotFound)?;
    let reason_code =
        Reason::parse(reason_code).ok_or(McpAdminError::Conflict("invalid_reason_code"))?;
    mutate(
        pool,
        actor,
        "local-cli",
        name,
        version,
        operation,
        Mutation {
            expected_revision,
            mutation_id,
            reason_code,
        },
    )
    .await
}

/// Register a trusted builtin idempotently while retaining Admin and audit checks on replay.
/// Đăng ký builtin idempotent và vẫn kiểm tra Admin, audit khi gọi lặp lại.
pub(crate) async fn local_register_builtin(
    pool: &MySqlPool,
    name: &str,
) -> Result<Value, McpAdminError> {
    let item = manifest(name)
        .filter(|item| item.version == "1")
        .ok_or(McpAdminError::NotFound)?;
    let actor: u64 = sqlx::query_scalar(
        "SELECT u.id FROM users u JOIN user_roles ur ON ur.user_id=u.id JOIN roles r ON r.id=ur.role_id WHERE u.is_active=1 AND r.role_key='admin' ORDER BY u.id LIMIT 1",
    )
    .fetch_optional(pool)
    .await?
    .ok_or(McpAdminError::UnavailableCause("actor_missing"))?;
    integrity::verify(pool).await?;
    let existing: Option<(String, String, String)> = sqlx::query_as(
        "SELECT version,handler_key,status FROM mcp_tools WHERE name=? AND version=?",
    )
    .bind(&item.name)
    .bind(&item.version)
    .fetch_optional(pool)
    .await?;
    if let Some((version, key, status)) = existing {
        if key != handler_key(item.handler) {
            return Err(McpAdminError::Conflict("handler_key_conflict"));
        }
        return Ok(
            json!({"name":name,"version":version,"handler":key,"status":status,"idempotent":true,"transport":"local"}),
        );
    }
    let revision: u64 =
        sqlx::query_scalar("SELECT revision FROM mcp_registry_head WHERE singleton=1")
            .fetch_optional(pool)
            .await?
            .ok_or(McpAdminError::UnavailableCause("registry_head_missing"))?;
    let receipt = mutate(
        pool,
        actor,
        "local-cli",
        name,
        "1",
        Operation::Register,
        Mutation {
            expected_revision: revision,
            mutation_id: Uuid::new_v4(),
            reason_code: Reason::Release,
        },
    )
    .await?;
    Ok(serde_json::to_value(receipt).unwrap_or_else(|_| json!({"name":name,"transport":"local"})))
}

/// Bind a receipt or approval to the actor and canonical mutation fields.
/// Gắn biên nhận hoặc phê duyệt với actor và các trường mutation chuẩn.
fn mutation_hash(
    actor: u64,
    name: &str,
    version: &str,
    op: Operation,
    request: &Mutation,
) -> String {
    schema_hash(&json!([
        actor,
        name,
        version,
        op,
        request.expected_revision,
        request.reason_code.code()
    ]))
}

/// Request or approve a protected change using distinct database-authenticated administrators.
/// Yêu cầu hoặc phê duyệt thay đổi được bảo vệ bằng hai Admin được xác thực riêng.
pub(super) async fn approval(
    pool: &MySqlPool,
    actor: u64,
    correlation: &str,
    (name, version): (&str, &str),
    operation: Operation,
    request: Mutation,
    approve: bool,
) -> Result<Value, McpAdminError> {
    if !operation.protected() || !manifest(name).is_some_and(|item| item.version == version) {
        return Err(McpAdminError::NotFound);
    }
    let id = request.mutation_id.to_string();
    let resource = format!("{name}:{version}");
    let event = if approve {
        "approval_grant"
    } else {
        "approval_request"
    };
    let mut tx = pool.begin().await?;
    let revision: u64 =
        sqlx::query_scalar("SELECT revision FROM mcp_registry_head WHERE singleton=1 FOR UPDATE")
            .fetch_one(&mut *tx)
            .await?;
    let existing: Option<(u64, String, Option<u64>, bool, bool)> = sqlx::query_as(
        "SELECT requested_by,payload_hash,approved_by,consumed,expires_at>UTC_TIMESTAMP(6) FROM mcp_approval_requests WHERE mutation_id=?"
    ).bind(&id).fetch_optional(&mut *tx).await?;
    let result = match existing {
        _ if request.expected_revision != revision => {
            Err(McpAdminError::Conflict("registry_revision_conflict"))
        }
        None if !approve => {
            sqlx::query("INSERT INTO mcp_approval_requests (mutation_id,payload_hash,requested_by,expires_at) VALUES (?,?,?,UTC_TIMESTAMP(6)+INTERVAL 10 MINUTE)")
                .bind(&id).bind(mutation_hash(actor,name,version,operation,&request)).bind(actor).execute(&mut *tx).await?;
            Ok("pending")
        }
        Some((requester, hash, None, false, true))
            if approve
                && requester != actor
                && hash == mutation_hash(requester, name, version, operation, &request) =>
        {
            let changed = sqlx::query("UPDATE mcp_approval_requests SET approved_by=? WHERE mutation_id=? AND expires_at>UTC_TIMESTAMP(6)")
                .bind(actor).bind(&id).execute(&mut *tx).await?.rows_affected();
            if changed == 1 {
                Ok("approved")
            } else {
                Err(McpAdminError::ApprovalRequired)
            }
        }
        _ => Err(McpAdminError::ApprovalRequired),
    };
    let (outcome, reason) = match &result {
        Ok(status) => ("accepted", *status),
        Err(error) => ("rejected", error.code()),
    };
    audit::append(
        &mut tx,
        &id,
        actor,
        event,
        &resource,
        outcome,
        reason,
        revision,
        correlation,
    )
    .await?;
    tx.commit().await?;
    Ok(json!({"mutation_id":request.mutation_id,"status":result?}))
}
