//! Authenticated MCP HTTP sessions, live registry notifications, and transport limits.
//! Phiên MCP HTTP đã xác thực, thông báo registry live và giới hạn transport.

use std::{
    collections::HashMap,
    convert::Infallible,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, FromRequestParts, Path, Query, Request, State},
    http::{HeaderMap, StatusCode, request::Parts},
    middleware::{self, Next},
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
    routing::{delete, get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::{
    sync::{Mutex as AsyncMutex, Semaphore, broadcast, watch},
    time::Instant,
};
use uuid::Uuid;

use crate::{
    app_state::AppState,
    modules::auth::middleware::{AuthenticatedUser, authenticate_with_app_state},
    shared::error::AppError,
};

use super::{
    error::McpAdminError,
    persistence,
    policy::{self, Rule},
    registry::{RegistryActor, RegistryChange, ToolRegistry, ToolRegistryAdmin, ToolRegistryError},
    server::{self, Session},
};

const MAX_SESSIONS: usize = 256;
const SESSION_IDLE: Duration = Duration::from_secs(30 * 60);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_BODY_BYTES: usize = 1024 * 1024;
const EVENT_QUEUE: usize = 64;
const MAX_IN_FLIGHT: usize = 8;

/// Own the bounded session directory and live registry for one HTTP server.
/// Sở hữu danh bạ phiên có giới hạn và registry live của một HTTP server.
#[derive(Clone)]
pub struct HttpMcpState {
    control: Arc<Mutex<Control>>,
    timeout: Duration,
    idle: Duration,
    draining: Arc<AtomicBool>,
    reconciliation: Arc<AsyncMutex<()>>,
    metrics:
        Arc<Mutex<std::collections::BTreeMap<(&'static str, &'static str, &'static str), u64>>>,
}

struct Control {
    sessions: HashMap<String, Arc<HttpSession>>,
    registry: ToolRegistry,
    rules: Option<Vec<Rule>>,
}

struct HttpSession {
    user_id: u64,
    project_id: Option<u64>,
    protocol: AsyncMutex<Session>,
    snapshot_revision: AtomicU64,
    activity: watch::Sender<Option<Instant>>,
    events: broadcast::Sender<Value>,
    requests: Semaphore,
    streams: Arc<Semaphore>,
}

/// Lifecycle actions available to trusted in-process operators only.
/// Các thao tác vòng đời chỉ dành cho operator tin cậy trong tiến trình.
#[derive(Clone, Copy)]
pub enum HttpRegistryAction {
    Publish,
    Enable,
    BeginDrain,
    Disable,
    Remove,
}

impl Default for HttpMcpState {
    /// Create an independent live registry and empty bounded session directory.
    /// Tạo registry live độc lập và danh bạ phiên rỗng có giới hạn.
    fn default() -> Self {
        Self {
            control: Arc::new(Mutex::new(Control {
                sessions: HashMap::new(),
                registry: server::bootstrap_registry(),
                rules: None,
            })),
            timeout: REQUEST_TIMEOUT,
            idle: SESSION_IDLE,
            draining: Arc::new(AtomicBool::new(false)),
            reconciliation: Arc::new(AsyncMutex::new(())),
            metrics: Arc::default(),
        }
    }
}

impl HttpMcpState {
    /// Restore the persistent registry before admitting production traffic.
    /// Khôi phục registry bền vững trước khi nhận traffic production.
    pub async fn initialize_persistent(&self, db: &sqlx::MySqlPool) -> Result<(), McpAdminError> {
        let _reconciliation = self.reconciliation.lock().await;
        self.verify_audit(db).await?;
        let (revision, definitions, rules) = persistence::initialize(db).await?;
        self.install(revision, definitions, rules)
    }

    /// Validate and reconcile durable state, never falling back to a stale projection.
    /// Kiểm tra và reconcile state bền vững, không dùng projection đã cũ.
    pub async fn sync_persistent(&self, db: &sqlx::MySqlPool) -> Result<(), McpAdminError> {
        let _reconciliation = self.reconciliation.lock().await;
        let result = async {
            let (revision, definitions, rules) = persistence::projection(db).await?;
            self.install(revision, definitions, rules)
        }
        .await;
        self.record(
            "mcp_registry_reconciliation_total",
            "projection",
            if result.is_ok() { "success" } else { "failure" },
        );
        result
    }

    /// Recheck the persistence dependencies for a production-bound router.
    /// Kiểm tra lại các phụ thuộc persistence của router production.
    pub async fn check_persistent(&self, db: &sqlx::MySqlPool) -> Result<(), McpAdminError> {
        let loaded = self.control().rules.is_some();
        if loaded {
            self.verify_audit(db).await?;
            self.sync_persistent(db).await?;
        }
        Ok(())
    }

    /// Check audit integrity under a deadline and count failures without raw metadata.
    /// Kiểm tra integrity audit trong thời hạn và đếm lỗi mà không dùng metadata thô.
    pub(super) async fn verify_audit(&self, db: &sqlx::MySqlPool) -> Result<u64, McpAdminError> {
        let result = tokio::time::timeout(self.timeout, super::integrity::verify(db))
            .await
            .unwrap_or(Err(McpAdminError::Unavailable));
        if result.is_err() {
            self.record("mcp_audit_integrity_failures_total", "audit", "failure");
        }
        result
    }

    /// Install a monotonically newer projection and notify only sessions with changed visibility.
    /// Cài projection mới hơn và chỉ báo phiên có danh sách hiển thị thay đổi.
    fn install(
        &self,
        revision: u64,
        definitions: Vec<super::registry::ToolDefinition>,
        rules: Vec<Rule>,
    ) -> Result<(), McpAdminError> {
        let deliveries = {
            let mut control = self.control();
            if control.rules.is_some() && revision < control.registry.revision() {
                return Err(McpAdminError::Unavailable);
            }
            let registry = control
                .registry
                .project(revision, definitions)
                .map_err(|_| McpAdminError::Unavailable)?;
            let next = Control {
                sessions: HashMap::new(),
                registry,
                rules: Some(rules),
            };
            let sessions = control
                .sessions
                .values()
                .filter(|session| {
                    let rev = session.snapshot_revision.load(Ordering::Acquire);
                    rev != 0
                        && session.is_live()
                        && control.visible(session.project_id) != next.visible(session.project_id)
                })
                .cloned()
                .collect::<Vec<_>>();
            control.registry = next.registry;
            control.rules = next.rules;
            sessions
        };
        for session in deliveries {
            let _ = session
                .events
                .send(json!({"jsonrpc":"2.0","method":"notifications/tools/list_changed"}));
        }
        Ok(())
    }

    /// Return validated tool lifecycle metadata without exposing schemas.
    /// Trả metadata vòng đời đã kiểm tra mà không lộ schema.
    pub(super) fn admin_snapshot(&self) -> (u64, Vec<Value>) {
        let control = self.control();
        (control.registry.revision(), control.registry.definitions().map(|tool| json!({
            "name":tool.name,"version":tool.version,"status":persistence::status_code(tool.status),"capabilities":tool.capabilities
        })).collect())
    }

    /// Count an operation with labels drawn exclusively from code.
    /// Đếm thao tác bằng nhãn chỉ lấy từ mã nguồn.
    pub(super) fn record(&self, metric: &'static str, scope: &'static str, outcome: &'static str) {
        let mut counters = self.metrics.lock().unwrap_or_else(|e| e.into_inner());
        let count = counters.entry((metric, scope, outcome)).or_default();
        *count = count.saturating_add(1);
    }

    /// Collect fixed-label counters and gauges without exposing session identities.
    /// Thu thập bộ đếm và gauge với nhãn cố định, không lộ danh tính phiên.
    pub(super) fn operational_snapshot(&self) -> Value {
        let control = self.control();
        let sessions = control.sessions.values().filter(|s| s.is_live());
        let counters = self.metrics.lock().unwrap_or_else(|e| e.into_inner());
        json!({
            "mcp_registry_revision":control.registry.revision(),
            "mcp_active_sessions":sessions.clone().count(),
            "mcp_inflight_calls":sessions.map(|s| MAX_IN_FLIGHT - s.requests.available_permits()).sum::<usize>(),
            "counters":counters.iter().map(|((metric,scope,outcome),count)| json!({
                "metric":metric,"scope":scope,"outcome":outcome,"count":count
            })).collect::<Vec<_>>()
        })
    }

    /// Shorten the deadline for this router without raising the production bound.
    /// Rút ngắn deadline của router mà không tăng giới hạn production.
    pub fn with_request_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout.min(REQUEST_TIMEOUT);
        self
    }

    /// Shorten the idle lifetime for this server without raising the production bound.
    /// Rút ngắn thời gian rảnh của server mà không tăng giới hạn production.
    pub fn with_session_idle(mut self, idle: Duration) -> Self {
        self.idle = idle.min(SESSION_IDLE);
        self
    }

    /// Mark this HTTP transport as draining so new sessions and requests fail closed.
    /// Đánh dấu transport HTTP đang drain để session và request mới bị từ chối an toàn.
    pub fn begin_draining(&self) {
        self.draining.store(true, Ordering::Release);
    }

    /// Report whether this HTTP transport is accepting new work.
    /// Báo transport HTTP còn nhận công việc mới hay không.
    pub fn is_draining(&self) -> bool {
        self.draining.load(Ordering::Acquire)
    }

    /// Lock only synchronous registry and directory operations.
    /// Chỉ khóa các thao tác đồng bộ trên registry và danh bạ.
    fn control(&self) -> MutexGuard<'_, Control> {
        self.control
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    /// Apply a trusted registry action and notify initialized sessions whose visible list changed.
    /// Áp dụng thao tác tin cậy và báo cho các phiên đã khởi tạo có danh sách tool thay đổi.
    pub fn mutate_registry(
        &self,
        actor: RegistryActor,
        action: HttpRegistryAction,
        name: &str,
        version: &str,
    ) -> Result<RegistryChange, ToolRegistryError> {
        let (change, deliveries) = {
            let mut control = self.control();
            if control.rules.is_some() {
                return Err(ToolRegistryError::ToolNotAllowed);
            }
            let policy = server::skill_policy();
            let before = control.registry.snapshot(&policy);
            let mut admin = ToolRegistryAdmin::new(&mut control.registry, actor);
            let change = match action {
                HttpRegistryAction::Publish => admin.publish(name, version),
                HttpRegistryAction::Enable => admin.enable(name, version),
                HttpRegistryAction::BeginDrain => admin.begin_drain(name, version),
                HttpRegistryAction::Disable => admin.disable(name, version),
                HttpRegistryAction::Remove => admin.remove(name, version),
            }?;
            let after = control.registry.snapshot(&policy);
            let events = control.registry.drain_events();
            let mut deliveries = Vec::new();
            for event in events {
                // All HTTP sessions currently share the same read-only capability policy.
                if before.tools.get(&event.name) == after.tools.get(&event.name) {
                    continue;
                }
                if let Some(notification) = event.notification() {
                    deliveries.extend(control.sessions.values().filter_map(|session| {
                        let revision = session.snapshot_revision.load(Ordering::Acquire);
                        (revision != 0 && revision < event.new_revision && session.is_live()).then(
                            || {
                                (
                                    Arc::clone(session),
                                    event.new_revision,
                                    notification.clone(),
                                )
                            },
                        )
                    }));
                }
            }
            (change, deliveries)
        };
        for (session, revision, notification) in deliveries {
            if session.is_live() && session.snapshot_revision.load(Ordering::Acquire) < revision {
                let _ = session.events.send(notification);
            }
        }
        Ok(change)
    }

    /// Find an authorized session and update its idle deadline.
    /// Tìm phiên được phép truy cập và cập nhật deadline khi rảnh.
    fn access(&self, id: &str, principal: &McpAuthenticator) -> Result<Arc<HttpSession>, Response> {
        let mut control = self.control();
        let session = Arc::clone(
            control
                .sessions
                .get(id)
                .ok_or_else(|| transport_error(StatusCode::NOT_FOUND, "session_not_found"))?,
        );
        principal.authorize(&session)?;
        if !session.is_live() {
            control.sessions.remove(id);
            session.activity.send_replace(None);
            return Err(transport_error(StatusCode::NOT_FOUND, "session_expired"));
        }
        session
            .activity
            .send_replace(Some(Instant::now() + self.idle));
        Ok(session)
    }
}

impl Control {
    /// Apply durable grants while excluding stdio-only code search on every HTTP scope.
    /// Áp dụng quyền bền vững và loại code search chỉ dành cho stdio khỏi mọi scope HTTP.
    fn visible(
        &self,
        project: Option<u64>,
    ) -> std::collections::BTreeMap<String, super::registry::ToolDescriptor> {
        let mut tools = self.registry.snapshot(&server::skill_policy()).tools;
        tools.retain(|_, tool| {
            tool.name != "file_read"
                && !tool
                    .capabilities
                    .contains(&super::registry::ToolCapability::CodeSearch)
                && !tool
                    .capabilities
                    .contains(&super::registry::ToolCapability::CodeGrep)
        });
        if let Some(rules) = &self.rules {
            let allowed = policy::allowed(self.registry.definitions(), rules, project);
            tools.retain(|name, _| allowed.contains(name));
        }
        tools
    }
}

impl HttpSession {
    /// Check whether a session is still open and within its idle deadline.
    /// Kiểm tra phiên còn mở và chưa vượt deadline khi rảnh.
    fn is_live(&self) -> bool {
        self.activity
            .borrow()
            .is_some_and(|deadline| deadline > Instant::now())
    }
}

/// Adapt the existing JWT and database authentication middleware to MCP ownership checks.
/// Dùng middleware JWT và database hiện có để kiểm tra chủ phiên MCP.
struct McpAuthenticator(AuthenticatedUser);

impl<S: Sync> FromRequestParts<S> for McpAuthenticator {
    type Rejection = StatusCode;

    /// Accept only the principal installed by production authentication.
    /// Chỉ chấp nhận principal được middleware xác thực production gắn vào.
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, StatusCode> {
        parts
            .extensions
            .get::<AuthenticatedUser>()
            .cloned()
            .map(Self)
            .ok_or(StatusCode::UNAUTHORIZED)
    }
}

impl McpAuthenticator {
    /// Enforce current DB-backed Admin permission for any project-bound operation.
    /// Bắt buộc quyền Admin hiện tại từ database cho thao tác gắn project.
    fn authorize_project(&self, project_id: Option<u64>) -> Result<(), Response> {
        if project_id.is_some()
            && !self
                .0
                .roles
                .iter()
                .any(|role| role.eq_ignore_ascii_case("admin"))
        {
            return Err(transport_error(StatusCode::FORBIDDEN, "project_forbidden"));
        }
        Ok(())
    }

    /// Check both session ownership and the current project permission.
    /// Kiểm tra cả chủ phiên và quyền project hiện tại.
    fn authorize(&self, session: &HttpSession) -> Result<(), Response> {
        if self.0.id != session.user_id {
            return Err(transport_error(StatusCode::FORBIDDEN, "session_forbidden"));
        }
        self.authorize_project(session.project_id)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateSessionRequest {
    project_id: Option<u64>,
}

#[derive(Deserialize)]
struct EventQuery {
    last_event_id: Option<String>,
}

/// Build bounded routes with the production authentication layer inside the deadline.
/// Tạo route có giới hạn với lớp xác thực production nằm trong deadline.
pub fn routes(state: AppState) -> Router<AppState> {
    Router::new()
        .route("/api/mcp/sessions", post(create_session))
        .route("/api/mcp/sessions/{session_id}/messages", post(message))
        .route("/api/mcp/sessions/{session_id}/events", get(events))
        .route("/api/mcp/sessions/{session_id}", delete(close_session))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            authenticate_with_app_state,
        ))
        .layer(middleware::from_fn_with_state(state.clone(), bound_request))
}

/// Reject oversized HTTP metadata and bound processing through response headers.
/// Từ chối metadata quá lớn và giới hạn thời gian xử lý đến khi có header phản hồi.
pub(super) async fn bound_request(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    if state.mcp_http.is_draining()
        && request.uri().path().starts_with("/api/mcp/")
        && !request.uri().path().ends_with("/events")
    {
        return transport_error(StatusCode::SERVICE_UNAVAILABLE, "server_draining");
    }
    let metadata = request
        .uri()
        .path_and_query()
        .map_or(0, |value| value.as_str().len())
        + request
            .headers()
            .iter()
            .map(|(name, value)| name.as_str().len() + value.len() + 4)
            .sum::<usize>();
    if metadata > MAX_HEADER_BYTES {
        return transport_error(
            StatusCode::REQUEST_HEADER_FIELDS_TOO_LARGE,
            "headers_too_large",
        );
    }
    // SSE is intentionally long-lived; finite timeout applies to request/response endpoints only.
    if request.uri().path().ends_with("/events") {
        return next.run(request).await;
    }
    match tokio::time::timeout(state.mcp_http.timeout, next.run(request)).await {
        Ok(response) => response,
        Err(_) => transport_error(StatusCode::GATEWAY_TIMEOUT, "request_timeout"),
    }
}

/// Return a stable transport error without including credentials or request data.
/// Trả lỗi transport ổn định, không đính kèm credential hoặc dữ liệu request.
fn transport_error(status: StatusCode, code: &str) -> Response {
    (status, Json(json!({"error": code}))).into_response()
}

/// Create an authenticated session with a fixed project and fresh protocol evidence.
/// Tạo phiên đã xác thực với project cố định và bằng chứng giao thức mới.
async fn create_session(
    State(state): State<AppState>,
    principal: McpAuthenticator,
    Json(request): Json<CreateSessionRequest>,
) -> Result<Response, Response> {
    principal.authorize_project(request.project_id)?;
    state
        .mcp_http
        .check_persistent(&state.db)
        .await
        .map_err(IntoResponse::into_response)?;
    if let Some(project_id) = request.project_id {
        state
            .projects
            .find_by_id(project_id)
            .await
            .map_err(|error| match error {
                AppError::NotFound => transport_error(StatusCode::NOT_FOUND, "project_not_found"),
                error => error.into_response(),
            })?;
    }
    let mut control = state.mcp_http.control();
    control.sessions.retain(|_, session| session.is_live());
    if control.sessions.len() >= MAX_SESSIONS {
        return Err(transport_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "session_limit",
        ));
    }
    let id = Uuid::new_v4().to_string();
    let protocol = Session::new(request.project_id, &control.registry);
    let session = Arc::new(HttpSession {
        user_id: principal.0.id,
        project_id: request.project_id,
        protocol: AsyncMutex::new(protocol),
        snapshot_revision: AtomicU64::new(0),
        activity: watch::channel(Some(Instant::now() + state.mcp_http.idle)).0,
        events: broadcast::channel(EVENT_QUEUE).0,
        requests: Semaphore::new(MAX_IN_FLIGHT),
        streams: Arc::new(Semaphore::new(1)),
    });
    control.sessions.insert(id.clone(), session);
    Ok((StatusCode::CREATED, Json(json!({
        "session": {"session_id":id,"user_id":principal.0.id,"project_id":request.project_id,"initialized":false},
        "scope": if request.project_id.is_some() {"project_and_global"} else {"global_only"}
    }))).into_response())
}

/// Dispatch JSON-RPC through the shared handler while retaining per-session evidence.
/// Điều phối JSON-RPC qua handler chung và giữ bằng chứng riêng của phiên.
async fn message(
    State(state): State<AppState>,
    Path(id): Path<String>,
    principal: McpAuthenticator,
    Json(request): Json<Value>,
) -> Result<Response, Response> {
    let session = state.mcp_http.access(&id, &principal)?;
    state
        .mcp_http
        .check_persistent(&state.db)
        .await
        .map_err(IntoResponse::into_response)?;
    let _permit = session
        .requests
        .try_acquire()
        .map_err(|_| transport_error(StatusCode::TOO_MANY_REQUESTS, "in_flight_limit"))?;
    let mut activity = session.activity.subscribe();
    let mut protocol = session.protocol.lock().await;
    if !session.is_live() {
        return Err(transport_error(StatusCode::NOT_FOUND, "session_not_found"));
    }
    let method = request["method"].as_str();
    if matches!(method, Some("tools/list" | "tools/call"))
        && session.snapshot_revision.load(Ordering::Acquire) == 0
    {
        return Err(transport_error(
            StatusCode::CONFLICT,
            "session_not_initialized",
        ));
    }
    if method == Some("tools/call") && state.mcp_http.control().rules.is_some() {
        let result =
            super::operations::charge(&state.db, principal.0.id, super::operations::Budget::Tool)
                .await;
        if matches!(result, Err(McpAdminError::RateLimit(_))) {
            state
                .mcp_http
                .record("mcp_rate_limit_rejections_total", "tool", "rejected");
        } else if result.is_err() {
            state
                .mcp_http
                .record("mcp_rate_limit_backend_errors_total", "tool", "failure");
        }
        result.map_err(IntoResponse::into_response)?;
    }
    let response = tokio::select! {
        biased;
        _ = activity.wait_for(Option::is_none) => {
            return Err(transport_error(StatusCode::NOT_FOUND, "session_not_found"));
        }
        response = server::handle_request(&state.db, &mut protocol, &request, |session, params| {
            let control = state.mcp_http.control();
            let admission = server::admit_tool(&control.registry, session, params)?;
            if !params["name"].as_str().is_some_and(|name| control.visible(session.project_id()).contains_key(name)) {
                return Err((-32000, "tool_not_allowed"));
            }
            Ok(admission)
        }) => response,
    };
    let Some(mut response) = response else {
        return Ok(StatusCode::ACCEPTED.into_response());
    };
    if response.get("result").is_some() {
        match method {
            Some("initialize") => {
                let control = state.mcp_http.control();
                if !session.is_live() {
                    return Err(transport_error(StatusCode::NOT_FOUND, "session_not_found"));
                }
                protocol.refresh_snapshot(&control.registry);
                protocol.snapshot.tools = control.visible(session.project_id);
                session
                    .snapshot_revision
                    .store(protocol.snapshot.registry_revision, Ordering::Release);
                response["result"]["session_id"] = json!(id);
                response["result"]["snapshot_revision"] =
                    json!(protocol.snapshot.registry_revision);
            }
            Some("tools/list") => {
                response["result"]["snapshot_revision"] =
                    json!(protocol.snapshot.registry_revision);
            }
            _ => {}
        }
    }
    let status = if response["error"]["message"] == "tool_snapshot_stale" {
        StatusCode::CONFLICT
    } else {
        StatusCode::OK
    };
    Ok((status, Json(response)).into_response())
}

/// Format one safe no-replay refresh notice for reconnect or a lagged receiver.
/// Tạo thông báo refresh không replay khi kết nối lại hoặc receiver bị trễ.
fn refresh_event() -> Value {
    json!({"jsonrpc":"2.0","method":"notifications/tools/list_changed","data":"refresh_required"})
}

/// Open one owned SSE stream; slow readers skip old events and must refresh.
/// Mở một luồng SSE của chủ phiên; bên đọc chậm bỏ event cũ và phải refresh.
async fn events(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<EventQuery>,
    principal: McpAuthenticator,
    headers: HeaderMap,
) -> Result<Response, Response> {
    let session = state.mcp_http.access(&id, &principal)?;
    state
        .mcp_http
        .check_persistent(&state.db)
        .await
        .map_err(IntoResponse::into_response)?;
    let stream_slot = Arc::clone(&session.streams)
        .try_acquire_owned()
        .map_err(|_| transport_error(StatusCode::TOO_MANY_REQUESTS, "event_stream_limit"))?;
    let restart = query.last_event_id.is_some() || headers.contains_key("last-event-id");
    let events = session.events.subscribe();
    let activity = session.activity.subscribe();
    let stream = futures_util::stream::unfold(
        (events, activity, stream_slot, restart),
        |(mut events, mut activity, slot, restart)| async move {
            loop {
                let deadline = (*activity.borrow_and_update())?;
                if deadline <= Instant::now() {
                    return None;
                }
                let value = if restart {
                    refresh_event()
                } else {
                    tokio::select! {
                        biased;
                        _ = tokio::time::sleep_until(deadline) => continue,
                        changed = activity.changed() => {
                            changed.ok()?;
                            continue;
                        }
                        result = events.recv() => match result {
                            Ok(value) => value,
                            Err(broadcast::error::RecvError::Lagged(_)) => {
                                events = events.resubscribe();
                                refresh_event()
                            }
                            Err(broadcast::error::RecvError::Closed) => return None,
                        }
                    }
                };
                let event = Event::default().data(value.to_string());
                return Some((Ok::<_, Infallible>(event), (events, activity, slot, false)));
            }
        },
    );
    Ok(Sse::new(stream)
        .keep_alive(KeepAlive::default())
        .into_response())
}

/// Remove an owned session permanently and end its open SSE stream.
/// Xóa hẳn phiên của chủ sở hữu và đóng luồng SSE đang mở.
async fn close_session(
    State(state): State<AppState>,
    Path(id): Path<String>,
    principal: McpAuthenticator,
) -> Result<StatusCode, Response> {
    let session = state.mcp_http.access(&id, &principal)?;
    let mut control = state.mcp_http.control();
    control.sessions.remove(&id);
    session.activity.send_replace(None);
    Ok(StatusCode::NO_CONTENT)
}
