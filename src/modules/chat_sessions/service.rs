//! Owner-scoped session lifecycle with recoverable JSONL/database commits.
//! Lifecycle session theo owner và commit JSONL/database có phục hồi.

use super::{message_store as store, model::*, repository as repo, timeline};
use crate::{
    modules::{
        agent_profiles::{
            chat::{ChatMessage, ChatRequest},
            chat_transport::ChatTransport,
            repository::AgentProfileRepository,
        },
        files::{error::FileServiceError, service::FileService},
        mcp::chat_session::ChatMcp,
    },
    shared::error::AppError,
};
mod live;
mod session_lock;
mod timeline_store;
mod tool_turn;

use rand::RngCore;
use sqlx::{MySqlConnection, MySqlPool};
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::sync::{Mutex, Notify};

/// Session service shared by HTTP and CLI adapters.
/// Service session dùng chung cho adapter HTTP và CLI.
#[derive(Clone)]
pub struct ChatSessionService {
    pool: MySqlPool,
    files: FileService,
    live: live::LiveTurns,
    pub(super) event_signal: tokio::sync::watch::Sender<u64>,
    pub(super) stream_slots: Arc<tokio::sync::Semaphore>,
    startup_recovery: StartupRecovery,
    /// Persistent MCP session per chat ID, retaining its overlay workspace across turns.
    /// MCP session bền vững theo chat ID, giữ overlay qua nhiều lượt.
    mcp_sessions: Arc<Mutex<HashMap<String, Arc<Mutex<ChatMcp>>>>>,
    #[cfg(test)]
    test_endpoint: Option<std::net::SocketAddr>,
}

/// Gate normal requests until one startup recovery scan has finished.
/// Cổng chặn request thường tới khi lượt quét recovery startup hoàn tất.
#[derive(Clone)]
struct StartupRecovery {
    ready: Arc<AtomicBool>,
    notify: Arc<Notify>,
}

impl Default for StartupRecovery {
    fn default() -> Self {
        Self {
            ready: Arc::new(AtomicBool::new(true)),
            notify: Arc::new(Notify::new()),
        }
    }
}

impl StartupRecovery {
    /// Mark startup recovery as active before the HTTP listener accepts work.
    /// Đánh dấu recovery startup đang chạy trước khi listener nhận request.
    fn begin(&self) {
        self.ready.store(false, Ordering::Release);
    }

    /// Mark startup recovery complete even when its task exits through cancellation.
    /// Đánh dấu recovery hoàn tất kể cả khi task bị hủy giữa chừng.
    fn finish(&self) {
        self.ready.store(true, Ordering::Release);
        self.notify.notify_waiters();
    }

    /// Wait without missing a completion notification during the readiness transition.
    /// Chờ mà không bỏ lỡ notification trong lúc chuyển trạng thái sẵn sàng.
    async fn wait(&self) {
        loop {
            if self.ready.load(Ordering::Acquire) {
                return;
            }
            let notified = self.notify.notified();
            if self.ready.load(Ordering::Acquire) {
                return;
            }
            notified.await;
        }
    }

    /// Create a guard that releases request admission on every recovery exit path.
    /// Tạo guard mở admission trên mọi nhánh thoát của recovery.
    fn guard(&self) -> StartupRecoveryGuard {
        StartupRecoveryGuard(self.clone())
    }
}

struct StartupRecoveryGuard(StartupRecovery);

impl Drop for StartupRecoveryGuard {
    /// Release the startup gate when recovery finishes or is cancelled.
    /// Mở cổng startup khi recovery hoàn tất hoặc bị hủy.
    fn drop(&mut self) {
        self.0.finish();
    }
}

/// Generate six cryptographically random bytes encoded as twelve lowercase hex characters.
/// Sinh sáu byte ngẫu nhiên cryptographic encode thành mười hai ký tự hex thường.
pub fn new_id() -> Result<String, AppError> {
    let mut bytes = [0u8; 6];
    rand::rngs::OsRng
        .try_fill_bytes(&mut bytes)
        .map_err(|_| AppError::ServiceUnavailable)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Map SQL failures without leaking transcript, credentials or bound parameters.
/// Ánh xạ lỗi SQL không lộ transcript, credential hoặc parameter.
pub(super) fn db_error(error: sqlx::Error) -> AppError {
    tracing::error!(database_code = ?error.as_database_error().and_then(|e| e.code()), "Chat session database operation failed");
    #[cfg(test)]
    eprintln!("chat test SQL error category: {error:?}");
    AppError::InternalServerError("Chat session database operation failed".into())
}

impl ChatSessionService {
    /// Scan open sessions once after startup; exact owner/project locks prevent duplicate runners.
    /// Quét session mở một lần sau startup; khóa owner/project ngăn runner trùng.
    pub async fn resume_pending_sessions(&self) {
        let _recovery_guard = self.startup_recovery.guard();
        let mut after = String::new();
        loop {
            let rows: Result<Vec<(String, u64, u64)>, _> = sqlx::query_as("SELECT CAST(id AS CHAR(12)),owner_user_id,project_id FROM chat_sessions WHERE status='open' AND deleting=0 AND id>? AND (last_sequence>0 OR pending_sha256 IS NOT NULL OR timeline_pending_sha256 IS NOT NULL) ORDER BY id LIMIT 50")
                .bind(&after).fetch_all(&self.pool).await;
            let rows = match rows {
                Ok(rows) => rows,
                Err(_) => {
                    tracing::warn!("Chat continuation startup scan failed");
                    return;
                }
            };
            if rows.is_empty() {
                break;
            }
            for (id, owner, project) in rows {
                after = id.clone();
                let result = self
                    .with_lock_raw(&id, "startup_recovery", None, async |conn| {
                        let mut row = Self::row(conn, owner, project, &id).await?;
                        self.recover(conn, &mut row).await
                    })
                    .await;
                if let Err(error) = result {
                    tracing::warn!(target: "forgerust::chat", session_id=%id, project_id=project, error_code=%error.public_code(), "chat startup recovery failed");
                }
            }
        }
        self.backfill_history_startup().await;
    }

    /// Backfill one owner/project page under existing locks without replaying providers or tools.
    /// Backfill một trang owner/project dưới lock hiện hữu, không replay provider/tool.
    pub async fn rebuild_history_index(
        &self,
        owner: u64,
        project: u64,
        after: &str,
    ) -> Result<serde_json::Value, AppError> {
        self.ensure_project_active(project).await?;
        if !after.is_empty() {
            store::validate_id(after)?;
        }
        let ids: Vec<String> = sqlx::query_scalar("SELECT CAST(id AS CHAR(12)) FROM chat_sessions WHERE owner_user_id=? AND project_id=? AND deleting=0 AND id>? ORDER BY id LIMIT 21")
            .bind(owner).bind(project).bind(after).fetch_all(&self.pool).await.map_err(db_error)?;
        let more = ids.len() > 20;
        let mut indexed = 0;
        let mut failures = Vec::new();
        let mut last = after.to_owned();
        for id in ids.into_iter().take(20) {
            last = id.clone();
            let work = self
                .with_lock(&id, "history_rebuild", None, async |conn| {
                    let row = Self::row(conn, owner, project, &id).await?;
                    if row.pending_sha256.is_some() || row.deleting {
                        return Err(AppError::Conflict("History publication pending".into()));
                    }
                    let bytes = store::read(&self.files, project, &id)
                        .await
                        .map_err(store::file_error)?;
                    let sha = store::hash(&bytes);
                    if row.file_sha256.as_deref() != Some(&sha) {
                        return Err(AppError::Conflict("History checksum mismatch".into()));
                    }
                    let turns = store::decode(&bytes, row.last_sequence)?;
                    super::user_message_index::rebuild(conn, &row, &sha, &turns).await
                })
                .await;
            match work {
                Ok(()) => indexed += 1,
                Err(error) => failures
                    .push(serde_json::json!({"session_id":id,"error_code":error.public_code()})),
            }
        }
        Ok(
            serde_json::json!({"indexed":indexed,"failures":failures,"next_after":if more{Some(last)}else{None},"provider_calls":0}),
        )
    }

    /// Seed missing history projections after startup without resuming closed-session work.
    /// Bổ sung projection history thiếu khi startup, không resume work session đã đóng.
    async fn backfill_history_startup(&self) {
        let mut after = String::new();
        loop {
            let rows:Result<Vec<(String,u64,u64)>,_>=sqlx::query_as("SELECT CAST(s.id AS CHAR(12)),s.owner_user_id,s.project_id FROM chat_sessions s JOIN projects p ON p.id=s.project_id LEFT JOIN chat_user_message_index_state i ON i.session_id=s.id AND i.owner_user_id=s.owner_user_id AND i.project_id=s.project_id WHERE s.id>? AND s.deleting=0 AND s.pending_sha256 IS NULL AND p.is_active=1 AND (i.session_id IS NULL OR i.source_file_sha256<>s.file_sha256) ORDER BY s.id LIMIT 20")
                .bind(&after).fetch_all(&self.pool).await;
            let Ok(rows) = rows else {
                tracing::warn!("History index startup scan unavailable");
                return;
            };
            if rows.is_empty() {
                break;
            }
            for (id, owner, project) in rows {
                after = id.clone();
                let work = self
                    .with_lock_raw(&id, "history_backfill", None, async |conn| {
                        let row = Self::row(conn, owner, project, &id).await?;
                        if row.pending_sha256.is_some() || row.deleting {
                            return Err(AppError::Conflict("History publication pending".into()));
                        }
                        let bytes = store::read(&self.files, project, &id)
                            .await
                            .map_err(store::file_error)?;
                        let sha = store::hash(&bytes);
                        if row.file_sha256.as_deref() != Some(&sha) {
                            return Err(AppError::Conflict("History checksum mismatch".into()));
                        }
                        let turns = store::decode(&bytes, row.last_sequence)?;
                        super::user_message_index::publish(
                            conn,
                            &row,
                            &sha,
                            row.last_sequence,
                            &turns,
                        )
                        .await
                    })
                    .await;
                if let Err(error) = work {
                    tracing::warn!(session_id=%id,project_id=project,error_code=%error.public_code(),"History backfill requires reconciliation");
                }
            }
        }
    }

    /// Share the control-plane pool and confined FileService.
    /// Dùng chung pool control-plane và FileService giới hạn root.
    pub fn new(pool: MySqlPool, files: FileService) -> Self {
        Self {
            pool,
            files,
            live: Default::default(),
            event_signal: tokio::sync::watch::channel(0).0,
            stream_slots: Arc::new(tokio::sync::Semaphore::new(64)),
            startup_recovery: StartupRecovery::default(),
            mcp_sessions: Default::default(),
            #[cfg(test)]
            test_endpoint: None,
        }
    }

    /// Block normal chat admission while the one-shot startup recovery runs.
    /// Chặn admission chat thường khi recovery startup một lần đang chạy.
    pub(crate) fn begin_startup_recovery(&self) {
        self.startup_recovery.begin();
    }

    /// Load only the exact owner/project row and verify its generated file reference.
    /// Chỉ nạp row đúng owner/project và xác minh tham chiếu file được sinh.
    async fn row(
        conn: &mut MySqlConnection,
        owner: u64,
        project: u64,
        id: &str,
    ) -> Result<ChatSession, AppError> {
        let row = repo::find(conn, owner, project, id)
            .await
            .map_err(db_error)?
            .ok_or(AppError::NotFound)?;
        if row.message_file != store::path(id)? {
            return Err(AppError::Conflict("Invalid session file reference".into()));
        }
        Ok(row)
    }

    /// Reject missing or inactive projects before any transcript or provider operation.
    /// Từ chối project thiếu hoặc inactive trước mọi thao tác transcript/provider.
    async fn ensure_project_active(&self, project: u64) -> Result<(), AppError> {
        let active: Option<bool> = sqlx::query_scalar("SELECT is_active FROM projects WHERE id=?")
            .bind(project)
            .fetch_optional(&self.pool)
            .await
            .map_err(db_error)?;
        match active {
            Some(true) => Ok(()),
            Some(false) => Err(AppError::Conflict("Project is inactive".into())),
            None => Err(AppError::NotFound),
        }
    }

    /// Create an empty, owner-bound transcript with bounded collision retries.
    /// Tạo transcript rỗng gắn owner, thử lại collision có giới hạn.
    pub async fn create(&self, input: CreateChatSession) -> Result<SessionInfo, AppError> {
        if input.owner_user_id == 0
            || input.project_id == 0
            || input.profile_id == 0
            || input
                .title
                .as_ref()
                .is_some_and(|s| s.trim().is_empty() || s.chars().count() > 160)
        {
            return Err(AppError::BadRequest("Invalid session metadata".into()));
        }
        self.ensure_project_active(input.project_id).await?;
        // Admin routes authorize project access; FileService resolves only this registered root.
        // Route Admin cấp quyền project; FileService chỉ resolve root đã đăng ký này.
        self.files
            .directory_path(input.project_id, "")
            .await
            .map_err(store::file_error)?;
        let profile = AgentProfileRepository::find_by_id(&self.pool, input.profile_id)
            .await
            .map_err(db_error)?
            .ok_or(AppError::NotFound)?;
        if !profile.enabled {
            return Err(AppError::Conflict("Agent profile is disabled".into()));
        }
        ChatTransport::from_profile(&profile)?;
        for _ in 0..8 {
            let id = new_id()?;
            let created = self
                .with_lock(&id, "create", None, async |conn| {
                    self.ensure_project_active(input.project_id).await?;
                    match repo::insert(conn, &input, &id, &store::path(&id)?, profile.version).await
                    {
                        Err(sqlx::Error::Database(error)) if error.is_unique_violation() => {
                            return Ok(None);
                        }
                        Err(error) => return Err(db_error(error)),
                        Ok(()) => {}
                    }
                    let mut row =
                        Self::row(conn, input.owner_user_id, input.project_id, &id).await?;
                    self.recover(conn, &mut row).await?;
                    Ok(Some(row.into()))
                })
                .await?;
            if let Some(session) = created {
                return Ok(session);
            }
        }
        Err(AppError::Conflict(
            "Could not allocate a unique session ID".into(),
        ))
    }

    /// List one bounded page for the authenticated owner and exact project.
    /// Liệt kê một trang bounded của owner xác thực và project chính xác.
    pub async fn list(
        &self,
        owner: u64,
        project: u64,
        page: u64,
    ) -> Result<Vec<SessionInfo>, AppError> {
        if project == 0 || owner == 0 {
            return Err(AppError::BadRequest("project_id is required".into()));
        }
        Ok(repo::list(
            &self.pool,
            owner,
            project,
            page.max(1).saturating_sub(1).saturating_mul(50),
        )
        .await
        .map_err(db_error)?
        .into_iter()
        .map(Into::into)
        .collect())
    }

    /// Reconcile only an exact old/new checksum from durable commit intent.
    /// Chỉ đối soát checksum cũ/mới chính xác từ intent commit bền vững.
    async fn recover(
        &self,
        conn: &mut MySqlConnection,
        row: &mut ChatSession,
    ) -> Result<Vec<ChatTurn>, AppError> {
        if row.deleting {
            return Err(AppError::Conflict("Session deletion is in progress".into()));
        }
        let bytes = match store::read(&self.files, row.project_id, &row.id).await {
            Ok(bytes) => bytes,
            Err(FileServiceError::FileNotFound)
                if row.file_sha256.is_none() && row.last_sequence == 0 =>
            {
                store::write(&self.files, row.project_id, &row.id, b"", None).await?;
                Vec::new()
            }
            Err(error) => return Err(store::file_error(error)),
        };
        let actual = store::hash(&bytes);
        if let Some(pending) = &row.pending_sha256 {
            if actual == *pending {
                let seq = row
                    .pending_sequence
                    .ok_or_else(|| AppError::Conflict("Invalid session commit intent".into()))?;
                let recovered = store::decode(&bytes, seq)?;
                super::user_message_index::publish(conn, row, &actual, seq, &recovered).await?;
                row.file_sha256 = Some(actual.clone());
                row.last_sequence = seq;
            } else if row.file_sha256.as_deref() == Some(actual.as_str()) {
                repo::clear_intent(conn, row).await.map_err(db_error)?;
            } else {
                return Err(AppError::Conflict("Session file checksum mismatch".into()));
            }
            row.pending_sha256 = None;
            row.pending_sequence = None;
        }
        if row.file_sha256.is_none() && row.last_sequence == 0 && bytes.is_empty() {
            repo::finish(conn, row, &actual, 0)
                .await
                .map_err(db_error)?;
            row.file_sha256 = Some(actual.clone());
        }
        if row.file_sha256.as_deref() != Some(actual.as_str()) {
            return Err(AppError::Conflict("Session file checksum mismatch".into()));
        }
        let mut turns = store::decode(&bytes, row.last_sequence)?;
        super::user_message_index::publish(conn, row, &actual, row.last_sequence, &turns).await?;
        if let Ok(Some(checkpoint)) =
            super::checkpoint::load(conn, row.owner_user_id, row.project_id, &row.id).await
        {
            if !super::checkpoint::validate(&checkpoint, &turns) {
                tracing::warn!(
                    target = "forgerust::chat::context",
                    session_id = %row.id,
                    project_id = row.project_id,
                    "stale context checkpoint ignored"
                );
            }
        }
        // With the advisory lock held, a pending turn belongs to a prior interrupted operation.
        // Khi đang giữ khóa advisory, lượt pending thuộc operation trước đã gián đoạn.
        if let Some(last) = turns.last_mut().filter(|t| t.status == "pending") {
            let request = last.request_id.clone();
            last.status = "failed".into();
            last.error_code = Some("UNCONFIRMED".into());
            let saved = super::continuation::latest(&self.files, conn, row).await;
            if let Ok(Some(saved)) = saved {
                if saved.request_id == request {
                    last.usage = saved.usage.clone();
                    if let Some(usage) = last.usage.as_mut() {
                        usage.incomplete = true;
                    }
                }
                if let Ok(profile) =
                    AgentProfileRepository::find_by_id(&self.pool, row.profile_id).await
                {
                    if let Some(profile) = profile {
                        if row.status == "open"
                            && profile.enabled
                            && row.profile_version == Some(profile.version)
                            && super::continuation::resumable(
                                &saved,
                                &request,
                                &profile.provider,
                                row.profile_version,
                            )
                        {
                            // Admission is rechecked even for final-text recovery.
                            // Kiểm tra lại quyền kể cả khi chỉ khôi phục final text.
                            let admitted = self.tool_admission(row).await;
                            if admitted.is_ok() {
                                tracing::info!(target: "forgerust::chat", session_id=%row.id, request_id=%request, round=saved.round, "chat continuation resume started");
                                let result = if let Some(text) =
                                    saved.final_text.clone().filter(|s| !s.trim().is_empty())
                                {
                                    Ok((text, saved.usage.clone().unwrap_or_default()))
                                } else {
                                    let transport = ChatTransport::from_profile(&profile)?;
                                    #[cfg(test)]
                                    let transport = match self.test_endpoint {
                                        Some(address) => transport.test_endpoint(address),
                                        None => transport,
                                    };
                                    let events = self
                                        .load_timeline(conn, row)
                                        .await?
                                        .into_iter()
                                        .filter(|e| e.request_id.as_deref() == Some(&request))
                                        .collect();
                                    let (_live, mut cancel) =
                                        self.begin_live(row, &request, events)?;
                                    Box::pin(self.tool_turn(
                                        conn,
                                        row,
                                        &profile,
                                        &transport,
                                        &[],
                                        &request,
                                        &mut cancel,
                                        Some(saved),
                                    ))
                                    .await
                                };
                                if let Ok((text, usage)) = result {
                                    last.usage = Some(usage.clone());
                                    last.agent = Some(ChatTurnAgent {
                                        content: text,
                                        profile_id: profile.id,
                                        provider: profile.provider,
                                        model: profile.model,
                                        created_at: chrono::Utc::now().to_rfc3339(),
                                        usage: Some(usage),
                                    });
                                    last.status = "completed".into();
                                    last.error_code = None;
                                    tracing::info!(target: "forgerust::chat", session_id=%row.id, request_id=%request, "chat continuation resume completed");
                                } else {
                                    tracing::warn!(target: "forgerust::chat", session_id=%row.id, request_id=%request, "chat continuation resume unconfirmed");
                                }
                            }
                        }
                    }
                }
            }
            self.persist(conn, row, &turns).await?;
        }
        self.sync_timeline(conn, row, &turns).await?;
        Ok(turns)
    }

    /// Write intent, atomically replace JSONL, then publish checksum and sequence.
    /// Ghi intent, thay JSONL atomic, rồi publish checksum và sequence.
    async fn persist(
        &self,
        conn: &mut MySqlConnection,
        row: &mut ChatSession,
        turns: &[ChatTurn],
    ) -> Result<(), AppError> {
        let bytes = store::encode(turns)?;
        let checksum = store::hash(&bytes);
        let seq = turns.len() as u64;
        repo::intent(conn, row, &checksum, seq)
            .await
            .map_err(db_error)?;
        store::write(
            &self.files,
            row.project_id,
            &row.id,
            &bytes,
            row.file_sha256.as_deref(),
        )
        .await?;
        super::user_message_index::publish(conn, row, &checksum, seq, turns).await?;
        row.file_sha256 = Some(checksum);
        row.last_sequence = seq;
        self.sync_timeline(conn, row, turns).await?;
        if let Some(checkpoint) = super::checkpoint::build(turns, seq) {
            if let Err(error) = super::checkpoint::save(
                conn,
                row.owner_user_id,
                row.project_id,
                &row.id,
                &checkpoint,
            )
            .await
            {
                // The canonical transcript remains authoritative when an optimization checkpoint fails.
                // Transcript canonical vẫn là nguồn đúng khi checkpoint tối ưu hóa bị lỗi.
                tracing::warn!(
                    target = "forgerust::chat::context",
                    session_id = %row.id,
                    project_id = row.project_id,
                    error_code = %error.public_code(),
                    "context checkpoint publish deferred"
                );
            }
        }
        Ok(())
    }

    /// Restore metadata and transcript after reconnect or process restart.
    /// Khôi phục metadata và transcript sau reconnect hoặc restart process.
    pub async fn history(
        &self,
        owner: u64,
        project: u64,
        id: &str,
    ) -> Result<SessionHistory, AppError> {
        let result = self
            .with_lock(id, "history", None, async |conn| {
                let mut row = Self::row(conn, owner, project, id).await?;
                let turns = self.recover(conn, &mut row).await?;
                Ok(SessionHistory {
                    session: row.into(),
                    turns,
                    timeline_available: true,
                })
            })
            .await;
        match result {
            Err(AppError::Conflict(message)) if message.starts_with("Session is busy") => {
                tracing::info!(target: "forgerust::chat", session_id=%id, project_id=project,
                    "returning read-only history snapshot while session is busy");
                self.history_snapshot(owner, project, id).await
            }
            result => result,
        }
    }

    /// Read a checksum-pinned transcript without recovery or mutation while another turn owns the lock.
    /// Đọc transcript ghim checksum không recovery hay mutation khi lượt khác đang giữ lock.
    async fn history_snapshot(
        &self,
        owner: u64,
        project: u64,
        id: &str,
    ) -> Result<SessionHistory, AppError> {
        let mut conn = self.pool.acquire().await.map_err(db_error)?;
        let row = Self::row(&mut conn, owner, project, id).await?;
        if row.deleting {
            return Err(AppError::Conflict("Session is being deleted".into()));
        }
        let bytes = store::read(&self.files, project, id)
            .await
            .map_err(store::file_error)?;
        let actual = store::hash(&bytes);
        let sequence = if row
            .pending_sha256
            .as_deref()
            .zip(row.pending_sequence)
            .is_some_and(|(expected, sequence)| expected == actual && sequence > 0)
        {
            row.pending_sequence.unwrap_or(row.last_sequence)
        } else if row.file_sha256.as_deref() == Some(&actual) {
            row.last_sequence
        } else {
            return Err(AppError::Conflict(
                "Session file publication pending; retry history".into(),
            ));
        };
        let turns = store::decode(&bytes, sequence)?;
        Ok(SessionHistory {
            session: row.into(),
            turns,
            timeline_available: false,
        })
    }

    /// Dispatch one session-bound staged edit tool through the retained MCP workspace.
    /// Gọi tool staged edit đúng session qua workspace MCP được giữ lại.
    pub async fn edit_tool(
        &self,
        owner: u64,
        project: u64,
        id: &str,
        name: &str,
        arguments: serde_json::Value,
    ) -> Result<serde_json::Value, AppError> {
        store::validate_id(id)?;
        self.with_lock(id, "edit_tool", None, async |conn| {
            let row = Self::row(conn, owner, project, id).await?;
            if row.status != "open" {
                return Err(AppError::Conflict("Session is closed".into()));
            }
            Ok(())
        })
        .await?;
        let existing = self.mcp_sessions.lock().await.get(id).cloned();
        let mcp = match existing {
            Some(value) => value,
            None => {
                let created = std::sync::Arc::new(tokio::sync::Mutex::new(
                    crate::modules::mcp::chat_session::ChatMcp::create(&self.pool, project).await?,
                ));
                self.mcp_sessions
                    .lock()
                    .await
                    .insert(id.to_owned(), created.clone());
                created
            }
        };
        mcp.lock().await.call(&self.pool, name, arguments).await
    }

    /// Return the guarded review evidence for an active staged workspace.
    /// Trả evidence review có guard của workspace staged đang hoạt động.
    pub async fn edit_review(
        &self,
        owner: u64,
        project: u64,
        id: &str,
    ) -> Result<serde_json::Value, AppError> {
        store::validate_id(id)?;
        self.with_lock(id, "edit_review", None, async |conn| {
            let _row = Self::row(conn, owner, project, id).await?;
            Ok(())
        })
        .await?;
        let mcp = self
            .mcp_sessions
            .lock()
            .await
            .get(id)
            .cloned()
            .ok_or(AppError::NotFound)?;
        mcp.lock().await.edit_review(&self.pool).await
    }

    /// Commit only the exact generation/fingerprint returned by edit_review.
    /// Chỉ commit generation/fingerprint chính xác do edit_review trả về.
    pub async fn edit_commit(
        &self,
        owner: u64,
        project: u64,
        id: &str,
        generation: u64,
        fingerprint: &str,
    ) -> Result<serde_json::Value, AppError> {
        store::validate_id(id)?;
        self.with_lock(id, "edit_commit", None, async |conn| {
            let _row = Self::row(conn, owner, project, id).await?;
            Ok(())
        })
        .await?;
        let mcp = self
            .mcp_sessions
            .lock()
            .await
            .get(id)
            .cloned()
            .ok_or(AppError::NotFound)?;
        mcp.lock()
            .await
            .edit_commit(&self.pool, generation, fingerprint)
            .await
    }

    /// Close or reopen idempotently under the session mutation lock.
    /// Đóng hoặc mở lại idempotent dưới khóa mutation session.
    pub async fn set_status(
        &self,
        owner: u64,
        project: u64,
        id: &str,
        status: &str,
    ) -> Result<(), AppError> {
        if !matches!(status, "open" | "closed") {
            return Err(AppError::BadRequest("Invalid session status".into()));
        }
        self.with_lock(id, "set_status", None, async |conn| {
            let mut row = Self::row(conn, owner, project, id).await?;
            self.recover(conn, &mut row).await?;
            repo::status(conn, &row, status).await.map_err(db_error)?;
            if status == "closed" {
                self.mcp_sessions.lock().await.remove(id);
            }
            Ok(())
        })
        .await
    }

    /// Switch the active profile of one session without creating a session or changing history.
    /// Đổi agent đang hoạt động của session, không tạo session và không đổi lịch sử.
    pub async fn switch_profile(
        &self,
        owner: u64,
        project: u64,
        id: &str,
        profile_id: u64,
    ) -> Result<SessionInfo, AppError> {
        if profile_id == 0 {
            return Err(AppError::BadRequest("profile_id must be positive".into()));
        }
        let profile = AgentProfileRepository::find_by_id(&self.pool, profile_id)
            .await
            .map_err(db_error)?
            .ok_or(AppError::NotFound)?;
        if !profile.enabled {
            return Err(AppError::Conflict("Agent profile is disabled".into()));
        }
        ChatTransport::from_profile(&profile)?;
        self.with_lock(id, "switch_profile", None, async |conn| {
        let mut row = Self::row(conn, owner, project, id).await?;
        self.ensure_project_active(project).await?;
        if row.status != "open" {
            return Err(AppError::Conflict("Session is closed".into()));
        }
        sqlx::query("UPDATE chat_sessions SET profile_id=?,profile_version=?,updated_at=CURRENT_TIMESTAMP(6) WHERE id=? AND owner_user_id=? AND project_id=?")
            .bind(profile.id).bind(profile.version).bind(id).bind(owner).bind(project).execute(&mut *conn).await.map_err(db_error)?;
        row.profile_id = profile.id;
        row.profile_version = Some(profile.version);
        Ok(row.into())
        }).await
    }

    /// Delete one session after recovery and checksum-verified FileService removal.
    /// Xóa session sau phục hồi và xóa qua FileService đã xác minh checksum.
    pub async fn delete(&self, owner: u64, project: u64, id: &str) -> Result<(), AppError> {
        self.with_lock(id, "delete", None, async |conn| {
            let mut row = Self::row(conn, owner, project, id).await?;
            if !row.deleting {
                self.recover(conn, &mut row).await?;
                repo::mark_deleting(conn, &row).await.map_err(db_error)?;
            }
            // Keep a durable tombstone and delete the transcript last, so retry cannot recreate it.
            // Giữ tombstone bền vững, xóa transcript cuối để retry không tái tạo lịch sử.
            let timeline_bytes = match timeline::read(&self.files, project, id).await {
                Ok(bytes) => Some(bytes),
                Err(FileServiceError::FileNotFound) => None,
                Err(error) => return Err(store::file_error(error)),
            };
            if let Some(bytes) = timeline_bytes {
                if row.timeline_sha256.as_deref() != Some(&store::hash(&bytes)) {
                    return Err(timeline::corrupt());
                }
                for event in timeline::decode(&bytes, id)? {
                    if let timeline::TimelinePayload::ToolResult {
                        reference: Some(reference),
                        ..
                    } = event.payload
                    {
                        self.delete_saved_file(project, &reference.path, &reference.sha256)
                            .await?;
                    }
                }
                self.delete_saved_file(
                    project,
                    &timeline::path(id)?,
                    row.timeline_sha256
                        .as_deref()
                        .ok_or_else(timeline::corrupt)?,
                )
                .await?;
            }
            self.delete_saved_file(
                project,
                &row.message_file,
                row.file_sha256.as_deref().ok_or_else(timeline::corrupt)?,
            )
            .await?;
            repo::delete(conn, &row).await.map_err(db_error)?;
            self.mcp_sessions.lock().await.remove(id);
            Ok(())
        })
        .await
    }

    /// Delete an exact saved snapshot, treating an already removed file as successful recovery.
    /// Xóa snapshot lưu chính xác, file đã xóa được xem là recovery thành công.
    async fn delete_saved_file(&self, project: u64, path: &str, sha: &str) -> Result<(), AppError> {
        match self.files.delete_file(project, path, sha).await {
            Ok(_) | Err(FileServiceError::FileNotFound) => Ok(()),
            Err(error) => Err(store::file_error(error)),
        }
    }

    /// Persist owner first, call the pinned profile once, then finalize the same JSONL record.
    /// Lưu owner trước, gọi snapshot profile một lần, rồi hoàn tất cùng record JSONL.
    pub async fn message(
        &self,
        owner: u64,
        project: u64,
        id: &str,
        input: MessageRequest,
    ) -> Result<ChatTurn, AppError> {
        store::validate_id(&input.request_id)?;
        if input.content.trim().is_empty() || input.content.len() > 65_536 {
            return Err(AppError::BadRequest(
                "Message must contain 1..65536 bytes".into(),
            ));
        }
        self.with_lock(id, "message", Some(&input.request_id), async |conn| {
            let mut row = Self::row(conn, owner, project, id).await?;
            self.ensure_project_active(project).await?;
            let mut turns = self.recover(conn, &mut row).await?;
            if let Some(previous) = turns.iter().find(|t| t.request_id == input.request_id) {
                if previous.owner.content != input.content {
                    return Err(AppError::Conflict(
                        "Request ID was used for different content".into(),
                    ));
                }
                return Ok(previous.clone());
            }
            if row.status != "open" {
                return Err(AppError::Conflict("Session is closed".into()));
            }
            if turns.len() >= store::MAX_TURNS {
                return Err(AppError::BadRequest("Session turn limit reached".into()));
            }
            let profile = AgentProfileRepository::find_by_id(&self.pool, row.profile_id)
                .await
                .map_err(db_error)?
                .ok_or(AppError::NotFound)?;
            if !profile.enabled {
                return Err(AppError::Conflict("Agent profile is disabled".into()));
            }
            if row.profile_version != Some(profile.version) {
                return Err(AppError::Conflict(
                    "Agent profile changed; reopen with a new session".into(),
                ));
            }
            let transport = ChatTransport::from_profile(&profile)?;
            #[cfg(test)]
            let transport = match self.test_endpoint {
                Some(address) => transport.test_endpoint(address),
                None => transport,
            };
            let checkpoint =
                super::checkpoint::load(conn, row.owner_user_id, row.project_id, &row.id)
                    .await
                    .ok()
                    .flatten()
                    .filter(|checkpoint| super::checkpoint::validate(checkpoint, &turns));
            let request = provider_history(
                &turns,
                &input.content,
                checkpoint.as_ref().map(|value| value.summary.as_str()),
            )?;
            if row.title.as_deref().is_none_or(str::is_empty) {
                let title = input.content.lines().next().unwrap_or_default().trim();
                let title: String = title.chars().take(160).collect();
                if !title.is_empty() {
                    repo::set_initial_title(conn, &row, &title)
                        .await
                        .map_err(db_error)?;
                    row.title = Some(title);
                }
            }
            let turn = ChatTurn {
                usage: None,
                schema_version: 1,
                sequence: row.last_sequence + 1,
                request_id: input.request_id.clone(),
                owner: ChatTurnOwner {
                    content: input.content,
                    created_at: chrono::Utc::now().to_rfc3339(),
                },
                agent: None,
                status: "pending".into(),
                error_code: None,
            };
            turns.push(turn);
            let pending_request_id = turns.last().ok_or(AppError::NotFound)?.request_id.clone();
            let pending_sequence = turns.last().ok_or(AppError::NotFound)?.sequence;
            // Register before persisting the pending turn so a concurrent event poll sees this
            // request as live instead of recovering the session under a competing lock.
            // Đăng ký trước khi persist lượt pending để poll event đồng thời thấy request live,
            // thay vì recovery session dưới một lock cạnh tranh.
            let events = self
                .load_timeline(conn, &mut row)
                .await?
                .into_iter()
                .filter(|event| event.turn_sequence == pending_sequence)
                .collect();
            let (_live, mut cancel) = self.begin_live(&row, &pending_request_id, events)?;
            self.persist(conn, &mut row, &turns).await?;
            let turn_started = std::time::Instant::now();
            let result = self
                .tool_turn(
                    conn,
                    &mut row,
                    &profile,
                    &transport,
                    &request.messages,
                    &pending_request_id,
                    &mut cancel,
                    None,
                )
                .await;
            // Keep the advisory lock through the final transcript/timeline publish.
            // Giữ advisory lock tới khi publish transcript/timeline cuối cùng hoàn tất.
            // Releasing here allowed a second request to recover the same pending turn while
            // this request still held a stale row/checksum in memory.
            // Nhả khóa tại đây cho phép request thứ hai recovery cùng lượt pending khi request
            // hiện tại vẫn giữ row/checksum cũ trong memory.
            let observed_usage = super::continuation::latest(&self.files, conn, &row)
                .await
                .ok()
                .flatten()
                .filter(|e| e.request_id == pending_request_id)
                .and_then(|e| e.usage);
            let last = turns.last_mut().ok_or(AppError::NotFound)?;
            last.usage = observed_usage;
            if let Some(usage) = last.usage.as_mut() {
                usage.turn_elapsed_ms = Some(turn_started.elapsed().as_millis() as u64);
            }
            if result.is_err() {
                if let Some(usage) = last.usage.as_mut() {
                    usage.incomplete = true;
                }
            }
            match result {
                Ok((text, usage)) => {
                    last.usage = Some(usage.clone());
                    last.agent = Some(ChatTurnAgent {
                        content: text,
                        profile_id: profile.id,
                        provider: profile.provider,
                        model: profile.model,
                        created_at: chrono::Utc::now().to_rfc3339(),
                        usage: Some(usage),
                    });
                    last.status = "completed".into();
                }
                Err(error) => {
                    last.status = "failed".into();
                    let code = if *cancel.borrow() {
                        "CANCELLED".to_string()
                    } else {
                        error.public_code()
                    };
                    tracing::warn!(
                        target = "forgerust::chat",
                        request_id = %pending_request_id,
                        session_id = %row.id,
                        profile_id = row.profile_id,
                        project_id = row.project_id,
                        error_code = %code,
                        error = %error,
                        "chat turn failed"
                    );
                    last.error_code = Some(code);
                }
            }
            self.persist(conn, &mut row, &turns).await?;
            turns.pop().ok_or(AppError::NotFound)
        })
        .await
    }
}

/// Project at most three complete exchanges without modifying durable history or active tool rounds.
/// Chiếu tối đa ba lượt hoàn chỉnh, không sửa history bền vững hoặc vòng tool đang chạy.
fn provider_history(
    turns: &[ChatTurn],
    content: &str,
    summary: Option<&str>,
) -> Result<ChatRequest, AppError> {
    let plan = super::context::plan_with_summary(
        turns,
        content,
        crate::modules::agent_profiles::chat::HISTORY_BYTES,
        summary,
    )?;
    tracing::debug!(target: "forgerust::chat::context", policy="recent_three_v1", selected_exchanges=plan.selected, omitted_exchanges=plan.omitted, context_bytes=plan.bytes, context_degraded=plan.degraded, "provider context planned");
    Ok(plan.request)
}

#[cfg(test)]
mod tests;
