//! Shared MCP protocol, bounded stdio transport, and session-bound skill tools.
//! Giao thức MCP dùng chung, stdio có giới hạn và tool skill theo phiên.

use std::{
    collections::HashMap,
    collections::VecDeque,
    io::{self, BufRead, Read, Write},
};

use serde_json::{Value, json};
use sqlx::MySqlPool;

use super::registry::{
    ToolCapability, ToolDefinition, ToolHandler, ToolInvocationGuard, ToolPolicy, ToolRegistry,
    ToolSnapshot, ToolStatus, schema_hash,
};
use crate::modules::{
    skills::{
        agent::{discover, load_selected},
        error::SkillError,
        load::SkillLoadRequest,
    },
    tools::code_search::{self, SearchRequest},
};

const MAX_FRAME_BYTES: u64 = 64 * 1024;

/// Keep the trusted project and the most recent discovery IDs private to one process.
/// Giữ project đã xác minh và ID từ lần tìm gần nhất riêng cho một tiến trình.
pub(super) struct Session {
    project_id: Option<u64>,
    discovered: HashMap<u64, DiscoveryEvidence>,
    pub(super) snapshot: ToolSnapshot,
    notifications: VecDeque<Value>,
    client_list_changed: bool,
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
        let snapshot = registry.snapshot(&skill_policy());
        Self {
            project_id,
            discovered: HashMap::new(),
            snapshot,
            notifications: VecDeque::new(),
            client_list_changed: true,
        }
    }

    /// Return the immutable project binding for live policy evaluation.
    /// Trả project binding bất biến để đánh giá policy hiện hành.
    pub(super) fn project_id(&self) -> Option<u64> {
        self.project_id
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

/// Apply a trusted test-only operator command from a side-channel file.
/// Áp dụng lệnh operator chỉ dành cho test từ file side-channel.
fn poll_test_operator(state: &mut McpServerState, session: &mut Session) {
    // The control file is test-only and is never honored in production.
    // Control file chỉ dành cho test và tuyệt đối không được dùng ở production.
    if std::env::var("APP_ENV").ok().as_deref() == Some("production") {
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
    ToolRegistry::bootstrap(
        builtin_definitions()
            .into_iter()
            .filter(|tool| tool.name != "code_search"),
    )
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
        "tools/list" => success(id, json!({"tools": ordered_tools(&session.snapshot)})),
        "tools/call" => match run_tool(pool, session, &request["params"], admit).await {
            Ok(value) => success(
                id,
                json!({"content":[{"type":"text","text":value.to_string()}],"structuredContent":value}),
            ),
            Err((code, kind)) => error(id, code, kind),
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
            "Search the bound project's indexed code without allowing a caller-supplied project context.",
            json!({"query":{"type":"string","minLength":1,"maxLength":512},"language":{"type":["string","null"],"maxLength":128},"path":{"type":["string","null"],"maxLength":512},"kind":{"type":["string","null"],"maxLength":128},"limit":{"type":"integer","minimum":1,"maximum":50},"include_related":{"type":"boolean"},"relation":{"type":["string","null"],"enum":["imports","dependencies","calls","references","tests",null]},"related_limit":{"type":"integer","minimum":1,"maximum":50},"include_non_resolved":{"type":"boolean"}}),
            json!(["query"]),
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
    schema["required"].as_array().is_some_and(|required| {
        required
            .iter()
            .all(|key| key.as_str().is_some_and(|key| args.contains_key(key)))
    }) && args.iter().all(|(key, value)| {
        let property = &schema["properties"][key];
        if let Some(choices) = property["enum"].as_array() {
            return choices.contains(value);
        }
        match value {
            Value::String(value) => {
                (property["type"] == "string" || property["type"].is_array())
                    && value.chars().count() >= property["minLength"].as_u64().unwrap_or(0) as usize
                    && value.chars().count()
                        <= property["maxLength"].as_u64().unwrap_or(128) as usize
            }
            Value::Number(value) => {
                property["type"] == "integer"
                    && value.as_u64().is_some_and(|n| {
                        n >= property["minimum"].as_u64().unwrap_or(0)
                            && n <= property["maximum"].as_u64().unwrap_or(u64::MAX)
                    })
            }
            Value::Bool(_) => property["type"] == "boolean",
            Value::Null => property["type"]
                .as_array()
                .is_some_and(|types| types.iter().any(|t| t == "null")),
            _ => false,
        }
    })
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
    if args.get("project_id").is_some() {
        return Err((-32602, "project_context_mismatch"));
    }
    if !valid_arguments(args, &definition.input_schema) {
        return Err(INVALID);
    }
    Ok((handler, registry.acquire(name).map_err(registry_error)?))
}

/// Execute a leased tool against the session project and discovery evidence.
/// Thực thi tool có lease theo project và bằng chứng tìm kiếm của phiên.
async fn run_tool(
    pool: &MySqlPool,
    session: &mut Session,
    params: &Value,
    admit: impl FnOnce(&Session, &Value) -> Result<(ToolHandler, ToolInvocationGuard), ToolError>,
) -> Result<Value, ToolError> {
    let (handler, _invocation) = admit(session, params)?;
    let args = &params["arguments"];
    let string = |key: &str| args[key].as_str().map(str::to_owned);
    let number = |key: &str, default: u16| args[key].as_u64().map_or(default, |n| n as u16);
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
