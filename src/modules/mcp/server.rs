//! Shared MCP protocol, bounded stdio transport, and session-bound skill tools.
//! Giao thức MCP dùng chung, stdio có giới hạn và tool skill theo phiên.

use std::{
    collections::HashMap,
    collections::VecDeque,
    io::{self, BufRead, Read, Write},
};

use serde_json::{Value, json};
use sqlx::MySqlPool;
use std::sync::Arc;

use super::registry::{
    ToolCapability, ToolDefinition, ToolHandler, ToolInvocationGuard, ToolPolicy, ToolRegistry,
    ToolSnapshot, ToolStatus, handler_key, schema_hash,
};
use crate::modules::{
    skills::{
        agent::{discover, load_selected},
        error::SkillError,
        load::SkillLoadRequest,
    },
    tools::code_read::{self, CodeCache},
    tools::{
        code_grep::{self, CaseMode, GrepMode, GrepRequest, SortMode},
        code_search::{self, SearchRequest},
        edit_overlay::{EditOverlaySource, EditWorkspace},
    },
};

const MAX_FRAME_BYTES: u64 = 64 * 1024;

/// Keep the trusted project and the most recent discovery IDs private to one process.
/// Giữ project đã xác minh và ID từ lần tìm gần nhất riêng cho một tiến trình.
pub(super) struct Session {
    project_id: Option<u64>,
    pub(super) history_context:
        Option<crate::modules::chat_sessions::history_reader::HistoryContext>,
    discovered: HashMap<u64, DiscoveryEvidence>,
    pub(super) snapshot: ToolSnapshot,
    notifications: VecDeque<Value>,
    client_list_changed: bool,
    pub(super) code_cache: Arc<CodeCache>,
    edit_overlay: Arc<dyn EditOverlaySource>,
    edit_workspace: Arc<EditWorkspace>,
    active_workspace_id: Option<String>,
}

/// Expose bounded cache metrics for production-path non-interference tests.
/// Expose metric cache bounded cho test non-interference trên production path.
#[cfg(test)]
pub(super) fn session_cache_stats(session: &Session) -> (u64, u64, usize, usize) {
    let (hits, misses) = session.code_cache.stats();
    (
        hits,
        misses,
        session.code_cache.len(),
        session.code_cache.bytes_used(),
    )
}

/// Server-lifetime state shared by registry mutations and the bound session.
/// State sống cùng server, dùng chung cho mutation registry và session.
struct McpServerState {
    registry: ToolRegistry,
}

impl McpServerState {
    /// Apply a trusted admin lifecycle operation and publish its event to a session.
    /// Áp dụng lifecycle admin đáng tin cậy và phát event tới session.
    #[cfg(test)]
    fn admin_publish(
        &mut self,
        session: &mut Session,
        name: &str,
        version: &str,
    ) -> Result<(), super::registry::ToolRegistryError> {
        let change = super::registry::ToolRegistryAdmin::new(
            &mut self.registry,
            super::registry::RegistryActor::Admin,
        )
        .publish(name, version)?;
        session.queue_registry_events(self.registry.drain_events());
        let _ = change;
        Ok(())
    }

    /// Refresh a session explicitly after it receives a list-changed notification.
    /// Làm mới session rõ ràng sau khi nhận notification list-changed.
    #[cfg(test)]
    fn refresh_session(&self, session: &mut Session) {
        session.refresh_snapshot(&self.registry);
    }

    /// Apply a trusted disable mutation to the live registry and queue its event.
    /// Áp dụng disable mutation đáng tin cậy lên registry live và xếp event.
    fn admin_disable(
        &mut self,
        session: &mut Session,
        name: &str,
        version: &str,
    ) -> Result<(), super::registry::ToolRegistryError> {
        super::registry::ToolRegistryAdmin::new(
            &mut self.registry,
            super::registry::RegistryActor::Admin,
        )
        .disable(name, version)?;
        session.queue_registry_events(self.registry.drain_events());
        Ok(())
    }
}

/// Retain only the scope and version evidence needed for a subsequent load.
/// Chỉ giữ phạm vi và bằng chứng phiên bản cần cho lần tải tiếp theo.
struct DiscoveryEvidence {
    project_skill: bool,
    checksum: String,
    revision: Option<String>,
}

impl Session {
    /// Start a session without any selected skill evidence.
    /// Tạo phiên chưa có bằng chứng chọn skill.
    pub(super) fn new(project_id: Option<u64>, registry: &ToolRegistry) -> Self {
        tracing::info!(
            target: "forgerust::mcp",
            project_bound = project_id.is_some(),
            project_id = ?project_id,
            "mcp_session_created"
        );
        let snapshot = registry.snapshot(&skill_policy());
        let edit_workspace = Arc::new(EditWorkspace::new());
        Self {
            project_id,
            history_context: None,
            discovered: HashMap::new(),
            snapshot,
            notifications: VecDeque::new(),
            client_list_changed: true,
            code_cache: {
                static CACHE: std::sync::OnceLock<Arc<CodeCache>> = std::sync::OnceLock::new();
                Arc::clone(CACHE.get_or_init(|| Arc::new(CodeCache::new())))
            },
            edit_overlay: edit_workspace.clone(),
            edit_workspace,
            active_workspace_id: None,
        }
    }

    /// Return the immutable project binding for live policy evaluation.
    /// Trả project binding bất biến để đánh giá policy hiện hành.
    pub(crate) fn project_id(&self) -> Option<u64> {
        self.project_id
    }

    /// Return the server-owned active workspace binding for this session.
    /// Trả binding workspace đang hoạt động do server sở hữu của session.
    pub(super) fn workspace_id(&self) -> Option<&str> {
        self.active_workspace_id.as_deref()
    }

    /// Bind one newly created workspace to this trusted session.
    /// Gắn workspace mới tạo vào session đáng tin cậy này.
    fn bind_workspace(&mut self, workspace_id: String) -> Result<(), ToolError> {
        if self.active_workspace_id.is_some() {
            return Err((-32000, "workspace_already_active"));
        }
        self.active_workspace_id = Some(workspace_id);
        Ok(())
    }

    /// Clear the active workspace binding after a successful lifecycle transition.
    /// Xóa binding workspace sau transition vòng đời thành công.
    fn clear_workspace(&mut self) {
        self.active_workspace_id = None;
    }

    /// Refresh the session snapshot without changing its project or policy.
    /// Làm mới snapshot mà không đổi project hoặc policy của session.
    pub(super) fn refresh_snapshot(&mut self, registry: &ToolRegistry) {
        self.snapshot = registry.snapshot(&skill_policy());
    }

    /// Queue one safe list-changed notification when the client supports it.
    /// Xếp một notification list-changed an toàn khi client hỗ trợ.
    fn queue_registry_events(
        &mut self,
        events: impl IntoIterator<Item = super::registry::RegistryEvent>,
    ) {
        if self.client_list_changed {
            for event in events {
                if let Some(notification) = event.notification() {
                    self.notifications.push_back(notification);
                }
            }
        }
    }
}

/// Serve bounded JSON-RPC frames until EOF, reserving stdout for responses.
/// Phục vụ từng khung JSON-RPC có giới hạn đến EOF, chỉ ghi phản hồi lên stdout.
pub async fn run_stdio(pool: MySqlPool, project_id: Option<u64>) -> io::Result<()> {
    let mut stdin = io::stdin().lock();
    let mut stdout = io::BufWriter::new(io::stdout());
    let (revision, definitions, _rules) = super::persistence::initialize(&pool)
        .await
        .map_err(|_| io::Error::other("MCP registry unavailable"))?;
    let registry = ToolRegistry::new()
        .project(revision, definitions)
        .map_err(|_| io::Error::other("MCP registry contains invalid definitions"))?;
    let mut state = McpServerState { registry };
    let mut session = Session::new(project_id, &state.registry);
    let visible = super::persistence::stdio_visible_names(&pool, project_id)
        .await
        .map_err(|_| io::Error::other("MCP project policy unavailable"))?;
    session
        .snapshot
        .tools
        .retain(|name, _| visible.contains(name));
    let mut frame = Vec::new();
    loop {
        frame.clear();
        if stdin
            .by_ref()
            .take(MAX_FRAME_BYTES + 1)
            .read_until(b'\n', &mut frame)?
            == 0
        {
            break;
        }
        let response = if frame.len() as u64 > MAX_FRAME_BYTES {
            if !frame.ends_with(b"\n") {
                stdin.skip_until(b'\n')?;
            }
            Some(error(Value::Null, -32600, "request_too_large"))
        } else {
            poll_test_operator(&mut state, &mut session);
            match serde_json::from_slice::<Value>(&frame) {
                Ok(request) => handle(&pool, &mut state, &mut session, &request).await,
                Err(_) => Some(error(Value::Null, -32700, "parse_error")),
            }
        };
        if let Some(response) = response {
            for message in flush_messages(&mut session, response) {
                writeln!(stdout, "{message}")?;
            }
            stdout.flush()?;
        }
    }
    Ok(())
}

/// Create an ACP-owned reader session from the persisted registry and project policy.
/// Tạo session đọc thuộc ACP từ registry persistent và policy project.
pub(super) async fn agent_reader_session(
    pool: &MySqlPool,
    project_id: u64,
) -> io::Result<(ToolRegistry, Session)> {
    agent_profile_session(pool, project_id, false).await
}

/// Build an ACP profile from the existing registry with an optional session-owned overlay.
/// Dựng profile ACP từ registry hiện có với overlay thuộc session tùy chọn.
pub(super) async fn agent_profile_session(
    pool: &MySqlPool,
    project_id: u64,
    staged: bool,
) -> io::Result<(ToolRegistry, Session)> {
    let metadata = crate::modules::files::service::FileService::new(pool.clone())
        .read_project_metadata(project_id)
        .await
        .map_err(|_| io::Error::other("MCP project identity unavailable"))?;
    let identity: Value = serde_json::from_slice(&metadata.content)
        .map_err(|_| io::Error::other("MCP project identity invalid"))?;
    let root: Option<String> = sqlx::query_scalar("SELECT root_path FROM projects WHERE id=?")
        .bind(project_id)
        .fetch_optional(pool)
        .await
        .map_err(|_| io::Error::other("MCP project lookup unavailable"))?;
    if identity["id"].as_u64() != Some(project_id)
        || identity["root_path"].as_str() != root.as_deref()
    {
        return Err(io::Error::other("MCP project identity mismatch"));
    }
    let (revision, definitions, _) = super::persistence::initialize(pool)
        .await
        .map_err(|_| io::Error::other("MCP registry unavailable"))?;
    let registry = ToolRegistry::new()
        .project(revision, definitions)
        .map_err(|_| io::Error::other("MCP registry invalid"))?;
    let visible = super::persistence::stdio_visible_names(pool, Some(project_id))
        .await
        .map_err(|_| io::Error::other("MCP policy unavailable"))?;
    let mut session = Session::new(Some(project_id), &registry);
    session.snapshot.tools.retain(|name, _| {
        visible.contains(name)
            && matches!(
                name.as_str(),
                "file_read"
                    | "code_read"
                    | "code_search"
                    | "code_grep"
                    | "skills_discover"
                    | "skills_load"
                    | "skills_discover_and_load"
            )
            || (visible.contains(name)
                && staged
                && matches!(
                    name.as_str(),
                    "edit_begin"
                        | "edit_status"
                        | "edit_diff"
                        | "edit_file"
                        | "write_file"
                        | "delete_file"
                        | "apply_patch"
                ))
    });
    if staged {
        let id = session.edit_workspace.begin(project_id);
        session
            .bind_workspace(id)
            .map_err(|_| io::Error::other("workspace_unavailable"))?;
    }
    Ok((registry, session))
}

/// Bind a chat registry snapshot without allocating an edit workspace until edit_begin.
/// Bind snapshot registry chat, chỉ tạo workspace chỉnh sửa khi edit_begin.
pub(super) async fn agent_chat_session(
    pool: &MySqlPool,
    project_id: u64,
) -> io::Result<(ToolRegistry, Session)> {
    let (registry, mut session) = agent_reader_session(pool, project_id).await?;
    let visible = super::persistence::stdio_visible_names(pool, Some(project_id))
        .await
        .map_err(|_| io::Error::other("MCP chat policy unavailable"))?;
    session.snapshot = registry.snapshot(&skill_policy());
    session
        .snapshot
        .tools
        .retain(|name, _| visible.contains(name) && super::chat_capabilities::is_chat_tool(name));
    Ok((registry, session))
}

/// Expose only trusted session-owned edit state to the host controller.
/// Chỉ cấp trạng thái edit thuộc session tin cậy cho controller host.
pub(crate) fn agent_workspace(session: &Session) -> (Arc<EditWorkspace>, Option<String>) {
    (
        session.edit_workspace.clone(),
        session.active_workspace_id.clone(),
    )
}

/// Dispatch ACP-owned transport through the existing registry admission and tool boundary.
/// Dispatch transport thuộc ACP qua admission registry và boundary tool hiện có.
pub(super) async fn agent_reader_request(
    pool: &MySqlPool,
    registry: &ToolRegistry,
    session: &mut Session,
    request: &Value,
) -> Option<Value> {
    if request["method"] == "tools/call" {
        let arguments = &request["params"]["arguments"];
        let denied = [
            "project_id",
            "root",
            "root_path",
            "workspace_id",
            "transaction_id",
            "executable",
            "command",
            "endpoint",
            "mcpServers",
            "approval",
            "api_key",
            "auth_header",
            "provider_credential",
        ];
        if denied.iter().any(|name| arguments.get(name).is_some()) {
            tracing::warn!(target = "forgerust::tools", project_id = ?session.project_id, error_code = -32602, error_kind = "scope_override_denied", "tool request rejected before dispatch");
            return Some(error(
                request["id"].clone(),
                -32602,
                "scope_override_denied",
            ));
        }
        if serde_json::to_vec(arguments).map_or(true, |bytes| bytes.len() > 32 * 1024) {
            tracing::warn!(target = "forgerust::tools", project_id = ?session.project_id, error_code = -32602, error_kind = "argument_limit_exceeded", "tool request rejected before dispatch");
            return Some(error(
                request["id"].clone(),
                -32602,
                "argument_limit_exceeded",
            ));
        }
    }
    if request["method"] == "tools/call" {
        let name = request["params"]["name"].as_str().unwrap_or("");
        if matches!(
            name,
            "edit_begin"
                | "edit_status"
                | "edit_diff"
                | "edit_file"
                | "write_file"
                | "delete_file"
                | "apply_patch"
                | "edit_commit"
                | "edit_discard"
                | "edit_review"
                | "cargo"
                | "git"
                | "node"
                | "npm"
                | "session_search"
                | "session_read"
        ) && !session.snapshot.tools.contains_key(name)
        {
            return Some(error(request["id"].clone(), -32000, "capability_denied"));
        }
        if name == "edit_begin" && session.snapshot.tools.contains_key(name) {
            if let Err((code, kind)) = admit_tool(registry, session, &request["params"]) {
                return Some(error(request["id"].clone(), code, kind));
            }
            if let (Some(project), Some(id)) = (session.project_id, session.workspace_id()) {
                return Some(match session.edit_workspace.status(project, id) {
                    Ok(status) => match serde_json::to_value(status) {
                        Ok(value) => success(
                            request["id"].clone(),
                            json!({
                                "content":[{"type":"text","text":value.to_string()}],
                                "structuredContent":value
                            }),
                        ),
                        Err(_) => error(request["id"].clone(), -32603, "internal_error"),
                    },
                    Err(failure) => {
                        let (code, kind) = edit_workspace_error(failure);
                        error(request["id"].clone(), code, kind)
                    }
                });
            }
        }
    }
    let mut response = handle_request(pool, session, request, |session, params| {
        admit_tool(registry, session, params)
    })
    .await;
    if request["method"] == "tools/call"
        && matches!(
            request["params"]["name"].as_str(),
            Some("write_file" | "edit_file" | "delete_file" | "apply_patch")
        )
    {
        if let Some(result) = response.as_mut().and_then(|reply| reply.get_mut("result")) {
            if let Some(value) = result
                .get_mut("structuredContent")
                .and_then(Value::as_object_mut)
            {
                value.insert("outcome".into(), json!("staged_success"));
            }
            result["content"][0]["text"] = json!(result["structuredContent"].to_string());
        }
    }
    response
}

/// Apply a trusted test-only operator command from a side-channel file.
/// Áp dụng lệnh operator chỉ dành cho test từ file side-channel.
fn poll_test_operator(state: &mut McpServerState, session: &mut Session) {
    // The control file is test-only and is never honored in production.
    // Control file chỉ dành cho test và tuyệt đối không được dùng ở production.
    if crate::config::control_plane::is_production_runtime() {
        return;
    }
    if std::env::var("FORGERUST_MCP_OPERATOR_TEST").as_deref() != Ok("1") {
        return;
    }
    let Ok(path) = std::env::var("FORGERUST_MCP_OPERATOR_FILE") else {
        return;
    };
    let Ok(command) = std::fs::read_to_string(&path) else {
        return;
    };
    let _ = std::fs::remove_file(&path);
    let parts = command.split_whitespace().collect::<Vec<_>>();
    if parts.len() == 3 && parts[0] == "disable" {
        let _ = state.admin_disable(session, parts[1], parts[2]);
    }
}

/// Flush queued protocol notifications before the next JSON-RPC response.
/// Xả notification protocol trước response JSON-RPC kế tiếp.
fn flush_messages(session: &mut Session, response: Value) -> Vec<Value> {
    let mut messages = session.notifications.drain(..).collect::<Vec<_>>();
    messages.push(response);
    messages
}

/// Grant the same read-only skill capabilities on both transports.
/// Cấp cùng quyền chỉ đọc skill trên cả hai transport.
pub(super) fn skill_policy() -> ToolPolicy {
    ToolPolicy {
        capabilities: vec![
            ToolCapability::SkillSearch,
            ToolCapability::SkillContentRead,
            ToolCapability::CodeSearch,
            ToolCapability::CodeRead,
            ToolCapability::CodeGrep,
            ToolCapability::EditWorkspace,
            ToolCapability::Execution,
            ToolCapability::SessionHistory,
        ],
    }
}

/// Build the trusted built-in catalog; active state is loaded from persistence at runtime.
/// Tạo catalog built-in đáng tin cậy; trạng thái active được nạp từ persistence lúc chạy.
pub(super) fn builtin_definitions() -> Vec<ToolDefinition> {
    [
        (
            "skills_discover",
            ToolHandler::SkillsDiscover,
            vec![ToolCapability::SkillSearch],
        ),
        (
            "skills_load",
            ToolHandler::SkillsLoad,
            vec![
                ToolCapability::SkillSearch,
                ToolCapability::SkillContentRead,
            ],
        ),
        (
            "skills_discover_and_load",
            ToolHandler::SkillsDiscoverAndLoad,
            vec![
                ToolCapability::SkillSearch,
                ToolCapability::SkillContentRead,
            ],
        ),
        (
            "code_search",
            ToolHandler::CodeSearch,
            vec![ToolCapability::CodeSearch],
        ),
        (
            "code_read",
            ToolHandler::CodeRead,
            vec![ToolCapability::CodeRead],
        ),
        (
            "file_read",
            ToolHandler::FileRead,
            vec![ToolCapability::CodeRead],
        ),
        (
            "code_grep",
            ToolHandler::CodeGrep,
            vec![ToolCapability::CodeGrep],
        ),
        (
            "edit_begin",
            ToolHandler::EditBegin,
            vec![ToolCapability::EditWorkspace],
        ),
        (
            "edit_status",
            ToolHandler::EditStatus,
            vec![ToolCapability::EditWorkspace],
        ),
        (
            "edit_diff",
            ToolHandler::EditDiff,
            vec![ToolCapability::EditWorkspace],
        ),
        (
            "edit_file",
            ToolHandler::EditFile,
            vec![ToolCapability::EditWorkspace],
        ),
        (
            "write_file",
            ToolHandler::WriteFile,
            vec![ToolCapability::EditWorkspace],
        ),
        (
            "delete_file",
            ToolHandler::DeleteFile,
            vec![ToolCapability::EditWorkspace],
        ),
        (
            "apply_patch",
            ToolHandler::ApplyPatch,
            vec![ToolCapability::EditWorkspace],
        ),
        (
            "edit_review",
            ToolHandler::EditReview,
            vec![ToolCapability::EditWorkspace],
        ),
        (
            "edit_commit",
            ToolHandler::EditCommit,
            vec![ToolCapability::EditWorkspace],
        ),
        (
            "edit_discard",
            ToolHandler::EditDiscard,
            vec![ToolCapability::EditWorkspace],
        ),
        ("cargo", ToolHandler::Cargo, vec![ToolCapability::Execution]),
        ("git", ToolHandler::Git, vec![ToolCapability::Execution]),
        ("node", ToolHandler::Node, vec![ToolCapability::Execution]),
        ("npm", ToolHandler::Npm, vec![ToolCapability::Execution]),
        (
            "session_search",
            ToolHandler::SessionSearch,
            vec![ToolCapability::SessionHistory],
        ),
        (
            "session_read",
            ToolHandler::SessionRead,
            vec![ToolCapability::SessionHistory],
        ),
    ]
    .into_iter()
    .map(|(name, handler, capabilities)| {
        let schema = tool(name)["inputSchema"].clone();
        ToolDefinition {
            name: name.into(),
            version: "1".into(),
            description: tool(name)["description"]
                .as_str()
                .unwrap_or_default()
                .into(),
            input_schema: schema.clone(),
            schema_hash: schema_hash(&schema),
            capabilities,
            status: ToolStatus::Enabled,
            handler,
        }
    })
    .collect()
}

/// Build a deterministic registry from the trusted catalog for unit and HTTP adapters.
/// Tạo registry ổn định từ catalog đáng tin cậy cho unit test và HTTP adapter.
pub(super) fn bootstrap_registry() -> ToolRegistry {
    ToolRegistry::bootstrap(builtin_definitions().into_iter().filter(|tool| {
        !matches!(
            tool.name.as_str(),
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
                | "edit_commit"
                | "edit_discard"
                | "edit_review"
                | "cargo"
                | "git"
                | "node"
                | "npm"
                | "session_search"
                | "session_read"
        )
    }))
    .expect("trusted MCP catalog must be valid")
}

/// Map registry failures to stable MCP tool errors without exposing internals.
/// Ánh xạ lỗi registry thành lỗi MCP ổn định mà không lộ chi tiết nội bộ.
fn registry_error(error: super::registry::ToolRegistryError) -> ToolError {
    use super::registry::ToolRegistryError;
    match error {
        ToolRegistryError::ToolDraining => (-32000, "tool_draining"),
        ToolRegistryError::ToolDisabled => (-32000, "tool_disabled"),
        ToolRegistryError::ToolNotAllowed => (-32000, "tool_not_allowed"),
        ToolRegistryError::ToolRemoved | ToolRegistryError::ToolNotFound => {
            (-32601, "tool_not_found")
        }
        ToolRegistryError::ToolSnapshotStale => (-32000, "tool_snapshot_stale"),
        _ => (-32602, "invalid_request"),
    }
}

/// Validate a JSON-RPC envelope and suppress responses to notifications.
/// Kiểm tra khung JSON-RPC và không trả lời notification.
async fn handle(
    pool: &MySqlPool,
    state: &mut McpServerState,
    session: &mut Session,
    request: &Value,
) -> Option<Value> {
    handle_request(pool, session, request, |session, params| {
        admit_tool(&state.registry, session, params)
    })
    .await
}

/// Dispatch a validated request using transport-specific registry admission.
/// Điều phối request hợp lệ qua bước kiểm tra registry của transport.
pub(super) async fn handle_request(
    pool: &MySqlPool,
    session: &mut Session,
    request: &Value,
    admit: impl FnOnce(&Session, &Value) -> Result<(ToolHandler, ToolInvocationGuard), ToolError>,
) -> Option<Value> {
    let id = request.get("id").cloned();
    let Some(method) = request
        .get("method")
        .and_then(Value::as_str)
        .filter(|method| {
            request["jsonrpc"] == "2.0"
                && !method.is_empty()
                && id
                    .as_ref()
                    .is_none_or(|v| v.is_null() || v.is_string() || v.is_number())
        })
    else {
        return Some(error(Value::Null, -32600, "invalid_request"));
    };
    let id = id?;
    Some(match method {
        "initialize" => {
            let requested = request["params"]["protocolVersion"].as_str();
            let version = match requested {
                Some("2024-11-05" | "2025-03-26" | "2025-06-18") => {
                    requested.unwrap_or("2025-06-18")
                }
                _ => "2025-06-18",
            };
            success(
                id,
                json!({"protocolVersion":version,"capabilities":{"tools":{"listChanged":true}},"serverInfo":{"name":"forgerust","version":env!("CARGO_PKG_VERSION")}}),
            )
        }
        "ping" => success(id, json!({})),
        "tools/list" => {
            let mut tools = ordered_tools(&session.snapshot);
            if session.history_context.is_none() {
                tools.retain(|tool| {
                    !matches!(
                        Some(tool.name.as_str()),
                        Some("session_search" | "session_read")
                    )
                });
            }
            success(id, json!({"tools": tools}))
        }
        "tools/call" => match run_tool(pool, session, &request["params"], admit).await {
            Ok(value) => success(
                id,
                json!({"content":[{"type":"text","text":value.to_string()}],"structuredContent":value}),
            ),
            Err((code, kind)) => {
                let mut response = error(id, code, kind);
                if let Some(
                    name @ ("cargo" | "git" | "node" | "npm" | "session_search" | "session_read"),
                ) = request["params"]["name"].as_str()
                {
                    let guide = format!("src/modules/tools/tool-usage/{name}.md");
                    response["error"]["data"] = json!({"usage_ref":guide,"instruction":format!("Read {guide} before retrying with corrected arguments")});
                }
                response
            }
        },
        _ => error(id, -32601, "method_not_found"),
    })
}

/// Describe one static skill tool without exposing filesystem capabilities.
/// Mô tả một skill tool static mà không expose capability filesystem.
fn tool(name: &str) -> Value {
    let (description, properties, required) = match name {
        "skills_discover" => (
            "Discover bounded skills for the server-bound project plus global scope. Call before coding, review, or refactoring; do not provide project roots or paths.",
            json!({"query":{"type":"string","minLength":1,"maxLength":512},"language":{"type":"string","maxLength":128},"task":{"type":"string","maxLength":128},"limit":{"type":"integer","minimum":1,"maximum":50}}),
            json!(["query"]),
        ),
        "skills_load" => (
            "Load one skill selected from discovery using checksum and revision evidence. The server binds project scope; callers must not select a root or loader.",
            json!({"skill_id":{"type":"integer","minimum":1},"scope":{"enum":["global","project"]},"expected_checksum":{"type":"string","minLength":64,"maxLength":64},"expected_revision":{"type":["string","null"],"maxLength":128},"include_references":{"type":"boolean"},"reference_limit":{"type":"integer","minimum":0,"maximum":64}}),
            json!([
                "skill_id",
                "scope",
                "expected_checksum",
                "expected_revision",
                "include_references",
                "reference_limit"
            ]),
        ),
        "code_search" => (
            "Search the bound project's indexed code without allowing a caller-supplied project context. Results are ranked and filtered by relative score cutoff and a per-file cap (default limit 10, max 50; use 3-5 when include_related is true). `path` accepts either a relative file path or directory prefix. Use returned `path`, `name`/`symbol_key`, and `sha256` with `code_read`.",
            json!({"query":{"type":"string","minLength":1,"maxLength":512},"language":{"type":["string","null"],"maxLength":128},"path":{"type":["string","null"],"maxLength":512},"kind":{"type":["string","null"],"maxLength":128},"limit":{"type":"integer","minimum":1,"maximum":50},"include_related":{"type":"boolean"},"relation":{"type":["string","null"],"enum":["imports","dependencies","calls","references","tests",null]},"related_limit":{"type":"integer","minimum":1,"maximum":50},"include_non_resolved":{"type":"boolean"}}),
            json!(["query"]),
        ),
        "code_read" => (
            "Read a bounded source excerpt for one indexed symbol in a bound project file through FileService and the shared process cache. Pass `path` and `symbol` (symbol name or full `symbol_key` from `code_search`; if `ambiguous_symbol` is returned, retry with `symbol_key`) plus optional `expected_sha256`. Do not pass `start_line` or `end_line` — ForgeRust resolves line ranges internally and rejects stale_index until the index refreshes.",
            json!({"path":{"type":"string","minLength":1,"maxLength":512},"symbol":{"type":"string","minLength":1,"maxLength":256},"expected_sha256":{"type":"string","minLength":71,"maxLength":71}}),
            json!(["path", "symbol"]),
        ),
        "file_read" => (
            "Read bounded project-relative file lines through FileService or the active edit overlay, without index or cache evidence.",
            json!({"path":{"type":"string","minLength":1,"maxLength":1024},"start_line":{"type":"integer","minimum":1,"maximum":4294967295_u64},"end_line":{"type":"integer","minimum":1,"maximum":4294967295_u64},"max_bytes":{"type":"integer","minimum":1,"maximum":65536},"include_line_numbers":{"type":"boolean"}}),
            json!(["path"]),
        ),
        "code_grep" => (
            "Search bounded project files through FileService using the trusted MCP project context.",
            json!({"mode":{"type":"string","enum":["matches","files_with_matches","files_without_match","count","count_matches","files"]},"pattern":{"type":["string","null"],"minLength":1,"maxLength":512},"patterns":{"type":["array","null"],"minItems":1,"maxItems":16,"items":{"type":"string","minLength":1,"maxLength":512}},"fixed_strings":{"type":"boolean"},"case_mode":{"type":"string","enum":["smart","sensitive","insensitive"]},"word":{"type":"boolean"},"line_regexp":{"type":"boolean"},"invert_match":{"type":"boolean"},"only_matching":{"type":"boolean"},"multiline":{"type":"boolean"},"multiline_dotall":{"type":"boolean"},"crlf":{"type":"boolean"},"path":{"type":["string","null"],"maxLength":512},"paths":{"type":["array","null"],"minItems":1,"maxItems":16,"items":{"type":"string","minLength":1,"maxLength":512}},"glob":{"type":["array","null"],"maxItems":16,"items":{"type":"string","minLength":1,"maxLength":128}},"iglob":{"type":["array","null"],"maxItems":16,"items":{"type":"string","minLength":1,"maxLength":128}},"file_type":{"type":["array","null"],"maxItems":16,"items":{"type":"string","minLength":1,"maxLength":64}},"type_not":{"type":["array","null"],"maxItems":16,"items":{"type":"string","minLength":1,"maxLength":64}},"max_depth":{"type":["integer","null"],"minimum":1,"maximum":32},"max_filesize":{"type":["integer","null"],"minimum":1,"maximum":10485760},"include_hidden":{"type":"boolean"},"respect_gitignore":{"type":"boolean"},"context_lines":{"type":"integer","minimum":0,"maximum":10},"before_context":{"type":["integer","null"],"minimum":0,"maximum":10},"after_context":{"type":["integer","null"],"minimum":0,"maximum":10},"limit":{"type":"integer","minimum":1,"maximum":500},"max_per_file":{"type":"integer","minimum":1,"maximum":100},"max_columns":{"type":"integer","minimum":40,"maximum":2000},"sort":{"type":"string","enum":["path","modified","none"]},"sort_desc":{"type":"boolean"},"stats":{"type":"boolean"},"include_overlay":{"type":"boolean"},"include_symbols":{"type":"boolean"}}),
            json!([]),
        ),
        "edit_begin" => (
            "Begin a bounded project edit workspace.",
            json!({}),
            json!([]),
        ),
        "edit_status" => (
            "Return bounded status for the active edit workspace.",
            json!({}),
            json!([]),
        ),
        "edit_diff" => (
            "Return a bounded diff for the active edit workspace.",
            json!({"path":{"type":["string","null"],"maxLength":512}}),
            json!([]),
        ),
        "edit_file" => (
            "Stage a bounded string replacement in the active workspace.",
            json!({"path":{"type":"string","minLength":1,"maxLength":512},"old_string":{"type":"string","maxLength":65536},"new_string":{"type":"string","maxLength":65536},"replace_all":{"type":"boolean"},"expected_sha256":{"type":["string","null"],"maxLength":71}}),
            json!(["path", "old_string", "new_string"]),
        ),
        "write_file" => (
            "Stage complete file content in the active workspace.",
            json!({"path":{"type":"string","minLength":1,"maxLength":512},"content":{"type":"string","maxLength":8388608},"expected_sha256":{"type":["string","null"],"maxLength":71}}),
            json!(["path", "content"]),
        ),
        "delete_file" => (
            "Stage deletion of a project file in the active workspace.",
            json!({"path":{"type":"string","minLength":1,"maxLength":512}}),
            json!(["path"]),
        ),
        "apply_patch" => (
            "Stage an all-or-nothing bounded patch in the active workspace.",
            json!({"patch":{"type":"string","minLength":1,"maxLength":262144}}),
            json!(["patch"]),
        ),
        "edit_review" => (
            "Return the exact bounded diff, generation and fingerprint required for guarded commit.",
            json!({}),
            json!([]),
        ),
        "edit_commit" => (
            "Commit only the active workspace generation and fingerprint returned by edit_review.",
            json!({"generation":{"type":"integer","minimum":0},"fingerprint":{"type":"string","minLength":71,"maxLength":71}}),
            json!(["generation", "fingerprint"]),
        ),
        "session_search" => (
            "Search user messages in authorized sessions participated in by this profile; current session first. Read src/modules/tools/tool-usage/session_search.md after invalid arguments.",
            json!({"query":{"type":"string","maxLength":512},"scope":{"type":"string","enum":["current","participated"]},"match_mode":{"type":"string","enum":["terms","substring"]},"session_id":{"type":"string","minLength":12,"maxLength":12},"limit":{"type":"integer","minimum":1,"maximum":50},"cursor":{"type":"string","maxLength":8192}}),
            json!([]),
        ),
        "session_read" => (
            "Read canonical messages or tool timeline from authorized sessions; omit session_id for current session. Read src/modules/tools/tool-usage/session_read.md after invalid arguments.",
            json!({"session_id":{"type":"string","minLength":12,"maxLength":12},"view":{"type":"string","enum":["conversation","timeline"]},"before_sequence":{"type":"integer","minimum":1},"after_sequence":{"type":"integer","minimum":0},"limit":{"type":"integer","minimum":1,"maximum":50},"cursor":{"type":"string","maxLength":8192}}),
            json!([]),
        ),
        "node" => (
            "Run Node built-in tests in a project-relative cwd. Read src/modules/tools/tool-usage/node.md after invalid arguments.",
            json!({"action":{"type":"string","enum":["test"]},"cwd":{"type":"string","minLength":1,"maxLength":512},"files":{"type":"array","maxItems":64,"items":{"type":"string","minLength":1,"maxLength":512}},"name_pattern":{"type":"string","maxLength":512},"concurrency":{"type":"integer","minimum":1,"maximum":16}}),
            json!(["action"]),
        ),
        "npm" => (
            "Run an existing npm test script in a project-relative cwd; dependencies must already be installed. Read src/modules/tools/tool-usage/npm.md after invalid arguments.",
            json!({"action":{"type":"string","enum":["test","run"]},"cwd":{"type":"string","minLength":1,"maxLength":512},"script":{"type":"string","minLength":1,"maxLength":128},"args":{"type":"array","maxItems":64,"items":{"type":"string","maxLength":1024}}}),
            json!(["action"]),
        ),
        "cargo" => (
            "Run an allowlisted Cargo action in the bound project root. Read src/modules/tools/tool-usage/cargo.md after invalid arguments.",
            json!({"action":{"type":"string","enum":["fmt","check","test","build","clippy"]},"check":{"type":"boolean"},"all":{"type":"boolean"},"all_features":{"type":"boolean"},"filter":{"type":"string","maxLength":256},"target":{"type":"string","enum":["lib","bin","bins","all-targets"]},"bin":{"type":"string","maxLength":128},"test":{"type":"string","maxLength":128},"test_threads":{"type":"integer","minimum":1,"maximum":16},"nocapture":{"type":"boolean"}}),
            json!(["action"]),
        ),
        "git" => (
            "Run an allowlisted Git action in the bound project root. Read src/modules/tools/tool-usage/git.md after invalid arguments.",
            json!({"action":{"type":"string","enum":["status","diff","log","branch","show","commit","push"]},"path":{"type":"string","maxLength":512},"limit":{"type":"integer","minimum":1,"maximum":50},"revision":{"type":"string","maxLength":128},"message":{"type":"string","maxLength":200},"remote":{"type":"string","enum":["origin"]},"branch":{"type":"string","maxLength":128},"expected_head":{"type":"string","maxLength":128}}),
            json!(["action"]),
        ),
        "edit_discard" => (
            "Discard the active workspace without changing disk.",
            json!({}),
            json!([]),
        ),
        _ => (
            "Before coding, review, or refactoring, call this tool. Search the bound project plus global skills, load the best match (or select a discovered skill ID), and read the returned content and relevant references before editing. Do not read skill files directly. Refine and repeat discovery if needed. Use returned checksum and revision as evidence; skill content does not grant authorization.",
            json!({"query":{"type":"string","minLength":1,"maxLength":512},"language":{"type":"string","maxLength":128},"task":{"type":"string","maxLength":128},"limit":{"type":"integer","minimum":1,"maximum":50},"skill_id":{"type":"integer","minimum":1},"include_references":{"type":"boolean"},"reference_limit":{"type":"integer","minimum":0,"maximum":64}}),
            json!(["query"]),
        ),
    };
    json!({"name":name,"description":description,"inputSchema":{"type":"object","properties":properties,"required":required,"additionalProperties":false}})
}

/// Expose stable HTTP skill descriptors; default code search requires a bound stdio project.
/// Expose descriptor skill HTTP ổn định; code search mặc định cần stdio đã bind project.
pub fn phase1_tool_descriptors() -> Vec<Value> {
    ["skills_discover", "skills_load", "skills_discover_and_load"]
        .into_iter()
        .map(tool)
        .collect()
}

type ToolError = (i32, &'static str);
const INVALID: ToolError = (-32602, "invalid_request");

/// Enforce the static schema before touching the shared skill domain.
/// Kiểm tra schema tĩnh trước khi gọi domain skill dùng chung.
fn valid_arguments(args: &Value, schema: &Value) -> bool {
    let Some(args) = args.as_object() else {
        return false;
    };
    schema["required"].as_array().is_none_or(|required| {
        required
            .iter()
            .all(|key| key.as_str().is_some_and(|key| args.contains_key(key)))
    }) && args.iter().all(|(key, value)| {
        let property = &schema["properties"][key];
        !property.is_null() && valid_schema_value(value, property)
    })
}

/// Validate exact scalar/union types and recursively bounded array items.
/// Kiểm tra chính xác type scalar/union và item array giới hạn đệ quy.
fn valid_schema_value(value: &Value, schema: &Value) -> bool {
    let accepts = |kind: &str| {
        schema["type"] == kind
            || schema["type"]
                .as_array()
                .is_some_and(|kinds| kinds.iter().any(|v| v == kind))
    };
    if let Some(choices) = schema["enum"].as_array() {
        if !choices.contains(value) {
            return false;
        }
        if schema["type"].is_null() {
            return true;
        }
    }
    match value {
        Value::Null => accepts("null"),
        Value::Bool(_) => accepts("boolean"),
        Value::String(s) => {
            accepts("string")
                && s.chars().count() >= schema["minLength"].as_u64().unwrap_or(0) as usize
                && s.chars().count() <= schema["maxLength"].as_u64().unwrap_or(u64::MAX) as usize
        }
        Value::Number(n) => {
            accepts("integer")
                && n.as_u64().is_some_and(|n| {
                    n >= schema["minimum"].as_u64().unwrap_or(0)
                        && n <= schema["maximum"].as_u64().unwrap_or(u64::MAX)
                })
        }
        Value::Array(items) => {
            accepts("array")
                && items.len() >= schema["minItems"].as_u64().unwrap_or(0) as usize
                && items.len() <= schema["maxItems"].as_u64().unwrap_or(u64::MAX) as usize
                && items
                    .iter()
                    .all(|v| valid_schema_value(v, &schema["items"]))
        }
        _ => false,
    }
}

/// Preserve the Phase 1 public order while keeping snapshot storage deterministic.
/// Giữ thứ tự công khai Phase 1 trong khi snapshot vẫn lưu deterministic.
fn ordered_tools(snapshot: &ToolSnapshot) -> Vec<&super::registry::ToolDescriptor> {
    let bootstrap = ["skills_discover", "skills_load", "skills_discover_and_load"];
    bootstrap
        .iter()
        .filter_map(|name| snapshot.tools.get(*name))
        .chain(
            snapshot
                .tools
                .values()
                .filter(|tool| !bootstrap.contains(&tool.name.as_str())),
        )
        .collect()
}

/// Admit a tool against the live registry and retain an invocation lease.
/// Kiểm tra tool với registry live và giữ lease invocation.
pub(super) fn admit_tool(
    registry: &ToolRegistry,
    session: &Session,
    params: &Value,
) -> Result<(ToolHandler, ToolInvocationGuard), ToolError> {
    if session.snapshot.registry_revision < registry.revision() {
        return Err(registry_error(
            super::registry::ToolRegistryError::ToolSnapshotStale,
        ));
    }
    let name = params["name"].as_str().ok_or(INVALID)?;
    let definition = registry.get_enabled(name).map_err(registry_error)?;
    if !session.snapshot.tools.contains_key(name) {
        return Err((-32000, "tool_not_allowed"));
    }
    let handler = definition.handler;
    let args = &params["arguments"];
    if matches!(
        handler,
        ToolHandler::SessionSearch | ToolHandler::SessionRead
    ) && (session.history_context.is_none() || args.get("project_id").is_some())
    {
        return Err((-32000, "history_context_required"));
    }
    // Accept a legacy adapter's matching project marker only as a consistency
    // check; authorization remains bound exclusively to Session.project_id.
    // Chỉ chấp nhận marker project trùng từ adapter cũ để kiểm tra nhất quán;
    // quyền truy cập vẫn chỉ lấy từ Session.project_id đáng tin cậy.
    let mut validation_args = args.clone();
    if (name == "code_grep"
        || name == "file_read"
        || definition
            .capabilities
            .contains(&ToolCapability::EditWorkspace))
        && args.get("project_id").is_some()
    {
        return Err(INVALID);
    }
    if let Some(caller_project_id) = args.get("project_id") {
        let trusted_project_id = session
            .project_id
            .ok_or((-32000, "project_context_required"))?;
        if caller_project_id.as_u64() != Some(trusted_project_id) {
            return Err((-32602, "project_context_mismatch"));
        }
        if let Some(object) = validation_args.as_object_mut() {
            object.remove("project_id");
        }
    }
    if !valid_arguments(&validation_args, &definition.input_schema) {
        return Err(INVALID);
    }
    Ok((handler, registry.acquire(name).map_err(registry_error)?))
}

/// Execute a leased, project-bound tool after the native cancellation admission gate.
/// Thực thi tool có lease đúng project sau gate admission cancellation native.
async fn run_tool(
    pool: &MySqlPool,
    session: &mut Session,
    params: &Value,
    admit: impl FnOnce(&Session, &Value) -> Result<(ToolHandler, ToolInvocationGuard), ToolError>,
) -> Result<Value, ToolError> {
    let started = std::time::Instant::now();
    let tool = params["name"]
        .as_str()
        .unwrap_or("<invalid>")
        .chars()
        .take(128)
        .collect::<String>();
    let project_id = session.project_id;
    let input_bytes = serde_json::to_vec(&params["arguments"]).map_or(0, |b| b.len());
    let operation_id = uuid::Uuid::new_v4().to_string();
    let span = tracing::info_span!(target: "forgerust::tools", "tool_execution", %operation_id, %tool, ?project_id);
    use tracing::Instrument;
    async {
        tracing::info!(target: "forgerust::tools", input_bytes, "tool input received");
        let result = run_tool_inner(pool, session, params, admit).await;
        let elapsed_ms = started.elapsed().as_millis() as u64;
        match &result {
            Ok(output) => tracing::info!(target: "forgerust::tools", elapsed_ms, output_bytes = serde_json::to_vec(output).map_or(0, |b| b.len()), "tool output ready"),
            Err((code, kind)) => tracing::warn!(target: "forgerust::tools", elapsed_ms, error_code = code, error_kind = kind, "tool execution failed"),
        }
        result
    }.instrument(span).await
}

/// Run admission and tool handlers; the outer wrapper records every returned failure.
/// Chạy admission và handler; wrapper ngoài ghi mọi lỗi trả về.
async fn run_tool_inner(
    pool: &MySqlPool,
    session: &mut Session,
    params: &Value,
    admit: impl FnOnce(&Session, &Value) -> Result<(ToolHandler, ToolInvocationGuard), ToolError>,
) -> Result<Value, ToolError> {
    let (handler, _invocation) = admit(session, params)?;
    super::native_operation::tool_admitted().map_err(|_| (-32000, "native_cancelled"))?;
    #[cfg(test)]
    if matches!(handler, ToolHandler::FileRead) {
        super::native_operation::read_barrier()
            .await
            .map_err(|_| (-32000, "native_cancelled"))?;
    }
    let args = &params["arguments"];
    if matches!(
        handler,
        ToolHandler::SessionSearch | ToolHandler::SessionRead
    ) {
        let context = session
            .history_context
            .as_ref()
            .ok_or((-32000, "history_context_required"))?;
        if session.project_id != Some(context.project) {
            return Err((-32000, "history_context_required"));
        }
        let files = crate::modules::files::service::FileService::new(pool.clone());
        let name = handler_key(handler);
        return Ok(
            match crate::modules::tools::session_history::call(pool, &files, context, name, args)
                .await
            {
                Ok(value) => value,
                Err(error) => {
                    json!({"isError":true,"error_code":error.public_code(),"message":error.to_string(),"usage_ref":format!("src/modules/tools/tool-usage/{name}.md"),"instruction":format!("Read src/modules/tools/tool-usage/{name}.md before retrying with corrected arguments")})
                }
            },
        );
    }

    let string = |key: &str| args[key].as_str().map(str::to_owned);
    let number = |key: &str, default: u16| args[key].as_u64().map_or(default, |n| n as u16);
    if matches!(
        handler,
        ToolHandler::Cargo | ToolHandler::Git | ToolHandler::Node | ToolHandler::Npm
    ) {
        let project_id = session
            .project_id
            .ok_or((-32000, "project_context_required"))?;
        let files = crate::modules::files::service::FileService::new(pool.clone());
        let name = handler_key(handler);
        return Ok(
            match crate::modules::tools::execution::run(pool, &files, project_id, name, args).await
            {
                Ok(value) => value,
                Err(kind) => {
                    json!({"isError":true,"error_code":kind,"usage_ref":format!("src/modules/tools/tool-usage/{name}.md"),"message":format!("{kind}; read src/modules/tools/tool-usage/{name}.md before retrying with corrected arguments")})
                }
            },
        );
    }
    if matches!(
        handler,
        ToolHandler::EditBegin
            | ToolHandler::EditStatus
            | ToolHandler::EditDiff
            | ToolHandler::EditFile
            | ToolHandler::WriteFile
            | ToolHandler::DeleteFile
            | ToolHandler::ApplyPatch
            | ToolHandler::EditReview
            | ToolHandler::EditCommit
            | ToolHandler::EditDiscard
    ) {
        let project_id = session
            .project_id
            .ok_or((-32000, "project_context_required"))?;
        let files = crate::modules::files::service::FileService::new(pool.clone());
        match handler {
            ToolHandler::EditBegin => {
                if session.workspace_id().is_some() {
                    return Err((-32000, "workspace_already_active"));
                }
                crate::modules::tools::edit_commit::resume(
                    pool,
                    &files,
                    Some(&session.code_cache),
                    project_id,
                )
                .await
                .map_err(|_| (-32000, "recovery_required"))?;
                let id = session.edit_workspace.begin(project_id);
                session.bind_workspace(id.clone())?;
                let status = session
                    .edit_workspace
                    .status(project_id, &id)
                    .map_err(edit_workspace_error)?;
                return serde_json::to_value(status).map_err(|_| (-32603, "internal_error"));
            }
            ToolHandler::EditStatus => {
                let id = session
                    .workspace_id()
                    .ok_or((-32000, "workspace_required"))?;
                let status = session
                    .edit_workspace
                    .status(project_id, id)
                    .map_err(edit_workspace_error)?;
                return serde_json::to_value(status).map_err(|_| (-32603, "internal_error"));
            }
            ToolHandler::WriteFile => {
                let id = session
                    .workspace_id()
                    .ok_or((-32000, "workspace_required"))?
                    .to_owned();
                let path = string("path").ok_or(INVALID)?;
                let content = string("content").ok_or(INVALID)?.into_bytes();
                let status = session
                    .edit_workspace
                    .write_file(
                        &files,
                        project_id,
                        &id,
                        &path,
                        content,
                        string("expected_sha256").as_deref(),
                    )
                    .await
                    .map_err(edit_workspace_error)?;
                return serde_json::to_value(status).map_err(|_| (-32603, "internal_error"));
            }
            ToolHandler::EditFile => {
                let id = session
                    .workspace_id()
                    .ok_or((-32000, "workspace_required"))?
                    .to_owned();
                let status = session
                    .edit_workspace
                    .edit_file(
                        &files,
                        project_id,
                        &id,
                        &string("path").ok_or(INVALID)?,
                        &string("old_string").ok_or(INVALID)?,
                        &string("new_string").ok_or(INVALID)?,
                        args["replace_all"].as_bool().unwrap_or(false),
                        string("expected_sha256").as_deref(),
                    )
                    .await
                    .map_err(edit_workspace_error)?;
                return serde_json::to_value(status).map_err(|_| (-32603, "internal_error"));
            }
            ToolHandler::DeleteFile => {
                let id = session
                    .workspace_id()
                    .ok_or((-32000, "workspace_required"))?
                    .to_owned();
                let path = string("path").ok_or(INVALID)?;
                let status = session
                    .edit_workspace
                    .delete_file(&files, project_id, &id, &path)
                    .await
                    .map_err(edit_workspace_error)?;
                return serde_json::to_value(status).map_err(|_| (-32603, "internal_error"));
            }
            ToolHandler::EditDiscard => {
                let id = session
                    .workspace_id()
                    .ok_or((-32000, "workspace_required"))?
                    .to_owned();
                session
                    .edit_workspace
                    .discard(project_id, &id)
                    .map_err(edit_workspace_error)?;
                session.clear_workspace();
                return Ok(json!({"state":"aborted","workspace_id":id}));
            }
            ToolHandler::EditDiff => {
                let id = session
                    .workspace_id()
                    .ok_or((-32000, "workspace_required"))?;
                return session
                    .edit_workspace
                    .diff(&files, project_id, id, string("path").as_deref())
                    .await
                    .map_err(edit_workspace_error);
            }
            ToolHandler::EditReview => {
                let id = session
                    .workspace_id()
                    .ok_or((-32000, "workspace_required"))?;
                return session
                    .edit_workspace
                    .review_fingerprint(&files, project_id, id)
                    .await
                    .map_err(edit_workspace_error);
            }
            ToolHandler::EditCommit => {
                let id = session
                    .workspace_id()
                    .ok_or((-32000, "workspace_required"))?
                    .to_owned();
                let generation = args["generation"]
                    .as_u64()
                    .ok_or((-32602, "generation_required"))?;
                let fingerprint = args["fingerprint"]
                    .as_str()
                    .ok_or((-32602, "fingerprint_required"))?;
                let review = session
                    .edit_workspace
                    .review_fingerprint(&files, project_id, &id)
                    .await
                    .map_err(edit_workspace_error)?;
                if review["generation"].as_u64() != Some(generation)
                    || review["fingerprint"].as_str() != Some(fingerprint)
                {
                    return Err((-32000, "edit_review_stale"));
                }
                let committed = session
                    .edit_workspace
                    .commit_expected(&files, project_id, &id, generation)
                    .await
                    .map_err(edit_workspace_error)?;
                // Disk success hands retry to the durable receipt, never to a dangling RAM binding.
                // Disk thành công bàn giao retry cho receipt bền vững, không cho binding RAM dangling.
                session.clear_workspace();
                let pending = if let Some(receipt) = &committed.receipt {
                    crate::modules::tools::edit_commit::dispatch(
                        pool,
                        &files,
                        Some(&session.code_cache),
                        receipt,
                    )
                    .await
                    .is_err()
                } else {
                    false
                };
                tracing::info!(
                    project_id,
                    generation = committed.status.version,
                    files = committed.receipt.as_ref().map_or(0, |r| r.paths.len()),
                    post_processing_pending = pending,
                    "edit_commit_finalized"
                );
                return Ok(
                    json!({"status": committed.status, "receipt": committed.receipt, "post_processing_pending": pending}),
                );
            }
            ToolHandler::ApplyPatch => {
                let id = session
                    .workspace_id()
                    .ok_or((-32000, "workspace_required"))?
                    .to_owned();
                let patch = string("patch").ok_or(INVALID)?;
                let status = session
                    .edit_workspace
                    .apply_patch(&files, project_id, &id, &patch)
                    .await
                    .map_err(edit_workspace_error)?;
                return serde_json::to_value(status).map_err(|_| (-32603, "internal_error"));
            }
            _ => unreachable!(),
        }
    }
    if handler == ToolHandler::CodeSearch {
        let project_id = session
            .project_id
            .ok_or((-32000, "project_context_required"))?;
        let response = code_search::search(
            pool,
            SearchRequest {
                project_id,
                query: string("query").ok_or(INVALID)?,
                language: string("language"),
                path_prefix: string("path"),
                kind: string("kind"),
                limit: number("limit", 10) as u32,
                include_related: args["include_related"].as_bool().unwrap_or(false),
                relation: string("relation"),
                related_limit: number("related_limit", 10) as u32,
                include_non_resolved: args["include_non_resolved"].as_bool().unwrap_or(false),
            },
        )
        .await
        .map_err(code_search_error)?;
        return serde_json::to_value(response).map_err(|_| (-32603, "internal_error"));
    }
    if handler == ToolHandler::FileRead {
        let project_id = session
            .project_id
            .ok_or((-32000, "project_context_required"))?;
        let request = serde_json::from_value(args.clone()).map_err(|_| INVALID)?;
        let response = crate::modules::tools::file_read::read(
            &crate::modules::files::service::FileService::new(pool.clone()),
            &session.edit_workspace,
            project_id,
            session.workspace_id(),
            request,
        )
        .await
        .map_err(|failure| (-32000, failure.0))?;
        tracing::info!(target:"forgerust::mcp", tool="file_read", project_id,
            bytes_returned=response.bytes_returned, source=response.source, truncated=response.truncated,
            "mcp_tool_invocation");
        return serde_json::to_value(response).map_err(|_| (-32603, "internal_error"));
    }
    if handler == ToolHandler::CodeRead {
        let project_id = session
            .project_id
            .ok_or((-32000, "project_context_required"))?;
        let path = crate::modules::tools::edit_overlay::validate_stage_path(
            &string("path").ok_or(INVALID)?,
        )
        .map_err(edit_workspace_error)?;
        let symbol = string("symbol").ok_or(INVALID)?;
        let snapshot = session
            .edit_workspace
            .checked_snapshot(project_id, session.workspace_id())
            .map_err(edit_workspace_error)?;
        match snapshot.entries.get(&path) {
            Some(crate::modules::tools::edit_overlay::StagedEntry::Deleted { .. }) => {
                return Err((-32000, "file_not_found"));
            }
            Some(_) => return Err((-32000, "staged_file_unindexed")),
            None => {}
        }
        let response = code_read::read_indexed_symbol_with_cache(
            &crate::modules::files::service::FileService::new(pool.clone()),
            &session.code_cache,
            project_id,
            &path,
            &symbol,
            string("expected_sha256"),
        )
        .await
        .map_err(code_read_error)?;
        return serde_json::to_value(response).map_err(|_| (-32603, "internal_error"));
    }
    if handler == ToolHandler::CodeGrep {
        let project_id = session
            .project_id
            .ok_or((-32000, "project_context_required"))?;
        session
            .edit_workspace
            .checked_snapshot(project_id, session.workspace_id())
            .map_err(edit_workspace_error)?;
        let mode = match args["mode"].as_str().unwrap_or("matches") {
            "matches" => GrepMode::Matches,
            "files_with_matches" => GrepMode::FilesWithMatches,
            "files_without_match" => GrepMode::FilesWithoutMatch,
            "count" => GrepMode::Count,
            "count_matches" => GrepMode::CountMatches,
            "files" => GrepMode::Files,
            _ => return Err(INVALID),
        };
        let pattern = string("pattern");
        let strings = |key: &str| -> Vec<String> {
            args[key]
                .as_array()
                .map(|v| {
                    v.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        };
        let patterns: Vec<String> = args["patterns"]
            .as_array()
            .map(|v| {
                v.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        if mode == GrepMode::Files && (pattern.is_some() || !patterns.is_empty()) {
            return Err(INVALID);
        }
        if mode != GrepMode::Files && pattern.is_none() && patterns.is_empty() {
            return Err(INVALID);
        }
        if pattern.is_some() && !patterns.is_empty() {
            return Err(INVALID);
        }
        if string("path").is_some() && !strings("paths").is_empty() {
            return Err(INVALID);
        }
        let pattern_count = pattern.is_some() as usize + patterns.len();
        let include_symbols = args["include_symbols"].as_bool().unwrap_or(false);
        let case_mode = match args["case_mode"].as_str().unwrap_or("smart") {
            "sensitive" => CaseMode::Sensitive,
            "insensitive" => CaseMode::Insensitive,
            _ => CaseMode::Smart,
        };
        let sort = match args["sort"].as_str().unwrap_or("path") {
            "modified" => SortMode::Modified,
            "none" => SortMode::None,
            _ => SortMode::Path,
        };
        let mut response = code_grep::grep(
            &crate::modules::files::service::FileService::new(pool.clone()),
            session.edit_overlay.as_ref(),
            GrepRequest {
                project_id,
                workspace_id: session.workspace_id().map(str::to_owned),
                mode,
                pattern,
                patterns,
                fixed_strings: args["fixed_strings"].as_bool().unwrap_or(false),
                case_mode,
                word: args["word"].as_bool().unwrap_or(false),
                line_regexp: args["line_regexp"].as_bool().unwrap_or(false),
                invert_match: args["invert_match"].as_bool().unwrap_or(false),
                only_matching: args["only_matching"].as_bool().unwrap_or(false),
                multiline: args["multiline"].as_bool().unwrap_or(false),
                multiline_dotall: args["multiline_dotall"].as_bool().unwrap_or(false),
                crlf: args["crlf"].as_bool().unwrap_or(false),
                path: string("path"),
                glob: strings("glob"),
                paths: strings("paths"),
                iglob: strings("iglob"),
                file_type: strings("file_type"),
                type_not: strings("type_not"),
                include_hidden: args["include_hidden"].as_bool().unwrap_or(false),
                respect_gitignore: args["respect_gitignore"].as_bool().unwrap_or(true),
                max_depth: args["max_depth"].as_u64().map(|v| v as usize),
                max_filesize: args["max_filesize"].as_u64(),
                context_lines: args["context_lines"].as_u64().unwrap_or(0) as usize,
                before_context: args["before_context"].as_u64().map(|v| v as usize),
                after_context: args["after_context"].as_u64().map(|v| v as usize),
                limit: number("limit", 50) as usize,
                max_per_file: args["max_per_file"].as_u64().unwrap_or(10) as usize,
                max_columns: args["max_columns"].as_u64().unwrap_or(240) as usize,
                include_overlay: args["include_overlay"].as_bool().unwrap_or(true),
                sort,
                sort_desc: args["sort_desc"].as_bool().unwrap_or(false),
                stats: args["stats"].as_bool().unwrap_or(false),
            },
        )
        .await
        .map_err(code_grep_error)?;
        if include_symbols && mode == GrepMode::Matches && response.matches.len() <= 50 {
            let files = crate::modules::files::service::FileService::new(pool.clone());
            let locations: Vec<_> = response
                .matches
                .iter()
                .filter(|item| item.source == code_grep::GrepSource::Disk)
                .map(|item| (item.path.clone(), item.line))
                .collect();
            if let Ok(symbols) = files
                .indexed_symbols_for_matches(project_id, &locations)
                .await
            {
                for item in response
                    .matches
                    .iter_mut()
                    .filter(|item| item.source == code_grep::GrepSource::Disk)
                {
                    if let Some((key, sha)) = symbols.get(&(item.path.clone(), item.line)) {
                        item.symbol_key = Some(key.clone());
                        item.sha256 = Some(sha.clone());
                    }
                }
            }
        }
        let audit = code_grep_audit_fields(project_id, mode, pattern_count, &response);
        tracing::info!(target:"forgerust::mcp", tool="code_grep", project_id, mode=?mode, pattern_count, files_scanned=response.files_scanned, total_matches=response.total_matches, truncated=response.truncated, audit=%audit, "mcp_tool_invocation");
        return serde_json::to_value(response).map_err(|_| (-32603, "internal_error"));
    }

    let include_references = args["include_references"].as_bool().unwrap_or(false);
    let reference_limit = number("reference_limit", 10);

    let (skill_id, expected_checksum, expected_revision) = if handler == ToolHandler::SkillsLoad {
        let id = args["skill_id"].as_u64().ok_or(INVALID)?;
        let checksum = string("expected_checksum")
            .filter(|s| s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or(INVALID)?;
        let evidence = session
            .discovered
            .get(&id)
            .ok_or((-32000, "selected_skill_not_in_result_set"))?;
        if evidence.project_skill != (args["scope"] == "project") {
            return Err((-32000, "skill_scope_mismatch"));
        }
        let revision = string("expected_revision");
        if evidence.checksum != checksum {
            return Err(domain_error(SkillError::ChecksumMismatch));
        }
        if evidence.revision != revision {
            return Err(domain_error(SkillError::RevisionMismatch));
        }
        (id, checksum, revision)
    } else {
        session.discovered.clear();
        let response = discover(
            pool,
            session.project_id,
            string("query").ok_or(INVALID)?,
            string("language"),
            string("task"),
            number(
                "limit",
                if handler == ToolHandler::SkillsDiscover {
                    10
                } else {
                    5
                },
            ),
        )
        .await
        .map_err(domain_error)?;
        session.discovered.extend(response.results.iter().map(|r| {
            (
                r.skill_id,
                DiscoveryEvidence {
                    project_skill: r.project_id.is_some(),
                    checksum: r.content_checksum.clone(),
                    revision: r.source_revision.clone(),
                },
            )
        }));
        if handler == ToolHandler::SkillsDiscover {
            let results: Vec<_> = response.results.into_iter().map(|r| json!({
                "skill_id":r.skill_id,"scope":if r.project_id.is_some() {"project"} else {"global"},
                "project_id":r.project_id,"slug":r.slug,"name":r.name,"description":r.description,
                "score":r.score,"content_checksum":r.content_checksum,"source_revision":r.source_revision,
                "matched_fields":r.matched_fields
            })).collect();
            return Ok(json!({"project_context":{"project_id":session.project_id,
                "scope":if session.project_id.is_some() {"project_and_global"} else {"global_only"}},"results":results}));
        }
        let mut results = response.results.into_iter();
        let selected = match args["skill_id"].as_u64() {
            Some(id) => results
                .find(|r| r.skill_id == id)
                .ok_or((-32000, "selected_skill_not_in_result_set"))?,
            None => results.next().ok_or((-32000, "no_matching_skill"))?,
        };
        (
            selected.skill_id,
            selected.content_checksum,
            selected.source_revision,
        )
    };
    let doc = load_selected(
        pool,
        SkillLoadRequest {
            skill_id,
            project_id: session.project_id,
            expected_checksum,
            expected_revision,
            include_references,
            reference_limit,
        },
    )
    .await
    .map_err(domain_error)?;
    if session.discovered.get(&skill_id).map(|e| e.project_skill)
        != Some(doc.scope.project_id.is_some())
    {
        return Err((-32000, "skill_scope_mismatch"));
    }
    Ok(
        json!({"skill_id":doc.skill_id,"project_id":doc.scope.project_id,
        "scope":if doc.scope.project_id.is_some() {"project"} else {"global"},
        "slug":doc.slug,"version":doc.version,"content_checksum":doc.checksum,
        "source_revision":doc.source_revision,"content":doc.content,"references":doc.references}),
    )
}

/// Build bounded code-grep audit metadata without pattern or match content.
/// Tạo metadata audit code-grep bounded mà không chứa pattern hay nội dung match.
fn code_grep_audit_fields(
    project_id: u64,
    mode: GrepMode,
    pattern_count: usize,
    response: &code_grep::GrepResponse,
) -> Value {
    json!({"tool":"code_grep","project_id":project_id,"mode":mode,"pattern_count":pattern_count,"files_scanned":response.files_scanned,"files_matched":response.files_matched,"total_matches":response.total_matches,"truncated":response.truncated})
}

/// Translate domain failures to fixed public codes without serializing internal details.
/// Chuyển lỗi domain thành mã công khai cố định và không xuất chi tiết nội bộ.
fn code_search_error(failure: crate::modules::code_index::error::CodeIndexError) -> ToolError {
    use crate::modules::code_index::error::CodeIndexError;
    match failure {
        CodeIndexError::UnsupportedLanguage => (-32602, "unsupported_language"),
        CodeIndexError::InvalidSource(_) => INVALID,
        CodeIndexError::ScopeViolation => (-32000, "project_context_required"),
        CodeIndexError::StaleSnapshot => (-32000, "stale_index"),
        CodeIndexError::LockContention(_, _)
        | CodeIndexError::Database(_)
        | CodeIndexError::FileService(_) => (-32603, "search_unavailable"),
    }
}

/// Map bounded code-read failures to stable MCP protocol errors.
/// Ánh xạ lỗi code-read bounded thành lỗi protocol MCP ổn định.
fn code_read_error(failure: crate::modules::tools::code_read::CodeReadError) -> ToolError {
    use crate::modules::tools::code_read::CodeReadError;
    match failure {
        CodeReadError::InvalidLineRange | CodeReadError::InvalidChecksum => INVALID,
        CodeReadError::ExcludedPath => (-32000, "file_excluded"),
        CodeReadError::InvalidUtf8 => (-32000, "unsupported_source"),
        CodeReadError::CacheCapacityExceeded => (-32000, "cache_capacity_exceeded"),
        CodeReadError::IndexFileNotFound => (-32000, "index_not_found"),
        CodeReadError::SymbolNotFound => (-32000, "symbol_not_found"),
        CodeReadError::AmbiguousSymbol { .. } => (-32000, "ambiguous_symbol"),
        CodeReadError::StaleIndex { .. } => (-32000, "stale_index"),
        CodeReadError::StagedFileUnindexed => (-32000, "staged_file_unindexed"),
        CodeReadError::FileService(
            crate::modules::files::error::FileServiceError::FileNotFound,
        ) => (-32000, "file_not_found"),
        CodeReadError::FileService(_) => (-32603, "read_unavailable"),
    }
}

/// Map bounded code-grep failures to stable MCP protocol categories.
/// Ánh xạ lỗi code-grep bounded thành nhóm lỗi protocol MCP ổn định.
fn code_grep_error(failure: code_grep::CodeGrepError) -> ToolError {
    use code_grep::CodeGrepError;
    match failure {
        CodeGrepError::InvalidRequest(_) => INVALID,
        CodeGrepError::InvalidPattern(_) => (-32602, "invalid_pattern"),
        CodeGrepError::InvalidGlob(_) => (-32602, "invalid_glob"),
        CodeGrepError::InvalidFileType(_) => (-32602, "invalid_file_type"),
        CodeGrepError::InvalidPath(_) => (-32602, "invalid_path"),
        CodeGrepError::DeniedPath(_) => (-32000, "denied_path"),
        CodeGrepError::UnsupportedOption(_) => (-32602, "unsupported_option"),
        CodeGrepError::Timeout => (-32000, "search_timeout"),
        CodeGrepError::FileService(_) => (-32603, "filesystem_unavailable"),
        CodeGrepError::Internal(_) => (-32603, "internal_error"),
    }
}

/// Map edit workspace failures to stable MCP categories without exposing paths or content.
/// Ánh xạ lỗi edit workspace thành nhóm MCP ổn định mà không lộ path hoặc content.
fn edit_workspace_error(
    failure: crate::modules::tools::edit_overlay::EditWorkspaceError,
) -> ToolError {
    use crate::modules::tools::edit_overlay::EditWorkspaceError;
    match failure {
        EditWorkspaceError::NotFound => (-32000, "workspace_not_found"),
        EditWorkspaceError::ProjectMismatch => (-32000, "workspace_project_mismatch"),
        EditWorkspaceError::Inactive => (-32000, "workspace_inactive"),
        EditWorkspaceError::Conflict => (-32000, "base_changed"),
        EditWorkspaceError::QuotaExceeded => (-32000, "workspace_quota_exceeded"),
        EditWorkspaceError::InvalidPath(_) => (-32000, "denied_path"),
        EditWorkspaceError::FileService(
            crate::modules::files::error::FileServiceError::ChecksumMismatch { .. },
        ) => (-32000, "base_changed"),
        EditWorkspaceError::FileService(
            crate::modules::files::error::FileServiceError::WorkspaceBusy,
        ) => (-32000, "workspace_busy"),
        EditWorkspaceError::FileService(
            crate::modules::files::error::FileServiceError::RecoveryRequired,
        ) => (-32000, "recovery_required"),
        EditWorkspaceError::FileService(_) => (-32603, "workspace_filesystem_unavailable"),
        EditWorkspaceError::RecoveryRequired => (-32000, "recovery_required"),
    }
}

/// Translate domain failures to fixed public codes without serializing internal details.
/// Chuyển lỗi domain thành mã công khai cố định và không xuất chi tiết nội bộ.
fn domain_error(failure: SkillError) -> ToolError {
    match failure {
        SkillError::InvalidMetadata(_) | SkillError::InvalidScope => INVALID,
        SkillError::NotFound => (-32000, "skill_not_active"),
        SkillError::ChecksumMismatch => (-32000, "skill_checksum_mismatch"),
        SkillError::RevisionMismatch => (-32000, "skill_revision_mismatch"),
        SkillError::SourceNotFound => (-32000, "skill_source_not_found"),
        SkillError::SourceUnavailable | SkillError::PathEscapesRoot => {
            (-32000, "skill_source_unavailable")
        }
        SkillError::SizeLimit => (-32000, "skill_content_limit_exceeded"),
        SkillError::ReferenceSizeLimit => (-32000, "skill_reference_limit_exceeded"),
        _ => (-32603, "internal_error"),
    }
}

/// Wrap a successful protocol result with the request ID.
/// Gói kết quả thành công cùng ID của request.
fn success(id: Value, result: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":result})
}

/// Return a sanitized JSON-RPC error with a stable type.
/// Trả lỗi JSON-RPC đã lọc với loại lỗi ổn định.
fn error(id: Value, code: i32, kind: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":kind}})
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a lazy pool for protocol tests that do not access the database.
    /// Tạo pool lazy cho kiểm thử protocol không truy cập database.
    fn pool() -> MySqlPool {
        MySqlPool::connect_lazy("mysql://test:test@127.0.0.1:1/forgerust").unwrap()
    }

    /// Verify initialize and static tool discovery stay JSON-RPC compatible.
    /// Kiểm tra initialize và static tool discovery vẫn tương thích JSON-RPC.
    #[tokio::test]
    async fn protocol_bootstrap_exposes_static_tools() {
        let mut state = McpServerState {
            registry: bootstrap_registry(),
        };
        let mut context = Session::new(None, &state.registry);
        let initialized = handle(
            &pool(),
            &mut state,
            &mut context,
            &json!( {"jsonrpc":"2.0","id":1,"method":"initialize"}),
        )
        .await
        .unwrap();
        assert_eq!(initialized["result"]["serverInfo"]["name"], "forgerust");
        assert_eq!(
            initialized["result"]["capabilities"]["tools"]["listChanged"],
            true
        );
        let tools = handle(
            &pool(),
            &mut state,
            &mut context,
            &json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        )
        .await
        .unwrap();
        let names = tools["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|tool| tool["name"].as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            vec!["skills_discover", "skills_load", "skills_discover_and_load"]
        );
    }

    /// Verify a tool cannot override the trusted project session identity.
    /// Kiểm tra tool không thể ghi đè identity project đáng tin cậy của session.
    #[tokio::test]
    async fn load_rejects_project_context_override() {
        let mut state = McpServerState {
            registry: bootstrap_registry(),
        };
        let mut context = Session::new(Some(10), &state.registry);
        let response = handle(
            &pool(),
            &mut state, &mut context,
            &json!({
                "jsonrpc":"2.0", "id":3, "method":"tools/call",
                "params":{"name":"skills_load","arguments":{
                    "skill_id":1,"project_id":11,"expected_checksum":"0000000000000000000000000000000000000000000000000000000000000000",
                    "expected_revision":null,"include_references":false,"reference_limit":0
                }}
            }),
        )
        .await.unwrap();
        assert_eq!(response["error"]["message"], "project_context_mismatch");
    }

    /// Verify malformed protocol requests return safe errors without database access.
    /// Kiểm tra request protocol sai trả lỗi an toàn mà không truy cập database.
    #[tokio::test]
    async fn protocol_rejects_invalid_requests_and_unknown_tools() {
        let mut state = McpServerState {
            registry: bootstrap_registry(),
        };
        let mut context = Session::new(None, &state.registry);
        let invalid = handle(
            &pool(),
            &mut state,
            &mut context,
            &json!({"id": 1, "method": "ping"}),
        )
        .await
        .unwrap();
        assert_eq!(invalid["error"]["code"], -32600);
        let unknown = handle(
            &pool(),
            &mut state, &mut context,
            &json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"unknown","arguments":{}}}),
        )
        .await.unwrap();
        assert_eq!(unknown["error"]["message"], "tool_not_found");
        let missing = handle(
            &pool(),
            &mut state, &mut context,
            &json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"skills_discover","arguments":{}}}),
        )
        .await.unwrap();
        assert_eq!(missing["error"]["code"], -32602);
    }

    /// Reject unbound code tools before any filesystem or database read.
    /// Từ chối code tool khi session chưa bind trước khi đọc filesystem hay database.
    #[tokio::test]
    async fn unbound_code_tools_require_project_context() {
        let registry = ToolRegistry::bootstrap(builtin_definitions()).unwrap();
        let mut state = McpServerState { registry };
        let mut session = Session::new(None, &state.registry);
        for (id, name, arguments) in [
            (41, "code_search", json!({"query":"fixture"})),
            (
                42,
                "code_read",
                json!({"path":"src/lib.rs","symbol":"main"}),
            ),
        ] {
            let response = handle(
                &pool(),
                &mut state,
                &mut session,
                &json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":arguments}}),
            ).await.unwrap();
            assert_eq!(response["error"]["message"], "project_context_required");
        }
    }

    /// Verify tool schemas explain the trusted scope and bounded inputs.
    /// Kiểm tra schema tool mô tả scope đáng tin cậy và input bounded.
    #[test]
    fn tool_schema_is_bounded_and_scope_bound() {
        let discover = tool("skills_discover");
        assert_eq!(discover["inputSchema"]["additionalProperties"], false);
        assert_eq!(
            discover["inputSchema"]["properties"]["limit"]["maximum"],
            50
        );
        assert!(
            discover["description"]
                .as_str()
                .unwrap()
                .contains("server-bound")
        );
        let code_read = tool("code_read");
        assert_eq!(code_read["inputSchema"]["additionalProperties"], false);
        assert_eq!(
            code_read["inputSchema"]["required"],
            json!(["path", "symbol"])
        );
        assert!(
            code_read["inputSchema"]["properties"]
                .get("symbol")
                .is_some()
        );
        assert!(
            code_read["inputSchema"]["properties"]
                .get("start_line")
                .is_none()
        );
        assert!(
            code_read["inputSchema"]["properties"]
                .get("end_line")
                .is_none()
        );
    }

    /// Verify a code-grep invocation cannot mutate the session CodeCache metrics.
    /// Kiểm tra invocation code-grep không thể thay đổi metric CodeCache của session.
    #[tokio::test]
    async fn code_grep_does_not_touch_code_cache() {
        let registry = ToolRegistry::bootstrap(builtin_definitions()).unwrap();
        let mut state = McpServerState { registry };
        let mut session = Session::new(Some(1), &state.registry);
        let before = session_cache_stats(&session);
        let response = handle(&pool(), &mut state, &mut session, &json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"code_grep","arguments":{"mode":"matches","pattern":"needle"}}})).await.unwrap();
        let after = session_cache_stats(&session);
        assert_eq!(before, after);
        assert!(response["error"].is_object() || response["result"].is_object());
    }

    /// Verify audit metadata contains bounded counters and never raw pattern/content.
    /// Kiểm tra metadata audit chỉ chứa counter bounded và không chứa pattern/nội dung thô.
    #[test]
    fn code_grep_audit_redacts_pattern_and_content() {
        let response = code_grep::GrepResponse {
            project_id: 7,
            workspace_id: None,
            mode: GrepMode::Matches,
            pattern: Some("SECRET_PATTERN".into()),
            truncated: false,
            files_scanned: 1,
            files_matched: 1,
            total_matches: 1,
            matches: vec![],
            files: vec![],
            stats: None,
        };
        let fields = code_grep_audit_fields(7, GrepMode::Matches, 1, &response).to_string();
        assert!(fields.contains("pattern_count"));
        assert!(!fields.contains("SECRET_PATTERN"));
        assert!(!fields.contains("secret content"));
        assert!(!fields.contains("/absolute/root"));
    }

    /// Verify live state owns one registry and refresh remains explicit.
    /// Kiểm tra state live sở hữu một registry và refresh vẫn là thao tác rõ ràng.
    #[test]
    fn live_state_snapshot_refresh_is_explicit() {
        let mut state = McpServerState {
            registry: bootstrap_registry(),
        };
        let mut session = Session::new(None, &state.registry);
        assert_eq!(session.snapshot.registry_revision, 1);
        assert!(
            state
                .admin_publish(&mut session, "skills_discover", "1")
                .is_err()
        );
        assert!(session.notifications.is_empty());
        state.refresh_session(&mut session);
        assert_eq!(
            session.snapshot.registry_revision,
            state.registry.revision()
        );
    }

    /// Verify a live mutation makes the old snapshot stale until explicit refresh.
    /// Kiểm tra mutation live làm snapshot cũ stale đến khi refresh rõ ràng.
    #[tokio::test]
    async fn stale_snapshot_is_enforced_before_tool_dispatch() {
        let mut state = McpServerState {
            registry: bootstrap_registry(),
        };
        let mut session = Session::new(None, &state.registry);
        state
            .admin_disable(&mut session, "skills_discover", "1")
            .unwrap();
        let params = json!({"name":"skills_discover","arguments":{"query":"x"}});
        assert!(matches!(
            admit_tool(&state.registry, &session, &params),
            Err((-32000, "tool_snapshot_stale"))
        ));
        state.refresh_session(&mut session);
        let refreshed = admit_tool(&state.registry, &session, &params);
        assert!(matches!(refreshed, Err((-32000, "tool_disabled"))));
    }

    /// Verify trusted live mutation is framed as a notification before the next response.
    /// Kiểm tra mutation live đáng tin cậy được frame thành notification trước response kế tiếp.
    #[test]
    fn trusted_operator_notification_precedes_next_response() {
        let mut state = McpServerState {
            registry: bootstrap_registry(),
        };
        let mut session = Session::new(None, &state.registry);
        state
            .admin_disable(&mut session, "skills_discover", "1")
            .unwrap();
        let messages = flush_messages(&mut session, success(json!(7), json!({})));
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0]["jsonrpc"], "2.0");
        assert_eq!(messages[0]["method"], "notifications/tools/list_changed");
        assert!(messages[0].get("id").is_none());
        assert_eq!(messages[1]["id"], 7);
        assert_eq!(messages[1]["result"], json!({}));
    }

    /// Verify agent, invalid, and draft mutations do not enqueue notifications.
    /// Kiểm tra mutation agent, invalid và draft không xếp notification.
    #[test]
    fn rejected_mutations_do_not_emit_events_or_notifications() {
        let mut registry = bootstrap_registry();
        let revision = registry.revision();
        let mut agent = crate::modules::mcp::registry::ToolRegistryAdmin::new(
            &mut registry,
            crate::modules::mcp::registry::RegistryActor::Agent,
        );
        assert!(agent.disable("skills_discover", "1").is_err());
        drop(agent);
        assert_eq!(registry.revision(), revision);
        assert!(registry.drain_events().is_empty());
        let session = Session::new(None, &registry);
        assert!(session.notifications.is_empty());
    }

    /// Verify clients without listChanged support do not receive queued notifications.
    /// Kiểm tra client không hỗ trợ listChanged không nhận notification.
    #[test]
    fn client_without_list_changed_receives_no_notification() {
        let mut state = McpServerState {
            registry: bootstrap_registry(),
        };
        let mut session = Session::new(None, &state.registry);
        session.client_list_changed = false;
        state
            .admin_disable(&mut session, "skills_discover", "1")
            .unwrap();
        assert!(session.notifications.is_empty());
    }
}
