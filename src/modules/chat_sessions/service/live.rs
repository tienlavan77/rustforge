//! Owner-scoped in-process cancellation and progress; durable history stays in FileService.
//! Hủy và tiến độ in-process theo owner; lịch sử bền vững vẫn ở FileService.

use super::*;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use tokio::sync::watch;

/// One live turn, identified by the authenticated owner and immutable request ID.
/// Một lượt đang chạy, định danh bởi owner xác thực và request ID bất biến.
pub(super) struct LiveTurn {
    owner: u64,
    project: u64,
    request: String,
    cancel: watch::Sender<bool>,
    events: Vec<timeline::TimelineEvent>,
}

/// Shared live controls never contain credentials or raw provider payloads.
/// Control đang chạy dùng chung không chứa credential hoặc payload provider thô.
pub(super) type LiveTurns = Arc<Mutex<HashMap<String, LiveTurn>>>;

/// Scope-owned registration removes its control on completion, panic or disconnect.
/// Registration theo scope xóa control khi hoàn tất, panic hoặc mất kết nối.
pub(super) struct LiveGuard {
    turns: LiveTurns,
    session: String,
}
impl Drop for LiveGuard {
    /// Release the registration without changing durable session state.
    /// Giải phóng registration mà không đổi trạng thái session bền vững.
    fn drop(&mut self) {
        if let Ok(mut turns) = self.turns.lock() {
            turns.remove(&self.session);
        }
    }
}

impl ChatSessionService {
    /// Register before pending persistence so concurrent event polling sees the live request.
    /// Đăng ký trước khi persist pending để polling event đồng thời thấy request đang chạy.
    pub(super) fn begin_live(
        &self,
        row: &ChatSession,
        request: &str,
        events: Vec<timeline::TimelineEvent>,
    ) -> Result<(LiveGuard, watch::Receiver<bool>), AppError> {
        let mut turns = self.live.lock().map_err(|_| AppError::ServiceUnavailable)?;
        if turns.len() >= 1024 || turns.contains_key(&row.id) {
            return Err(AppError::TooManyRequests);
        }
        let (cancel, receiver) = watch::channel(false);
        turns.insert(
            row.id.clone(),
            LiveTurn {
                owner: row.owner_user_id,
                project: row.project_id,
                request: request.into(),
                cancel,
                events,
            },
        );
        Ok((
            LiveGuard {
                turns: self.live.clone(),
                session: row.id.clone(),
            },
            receiver,
        ))
    }

    /// Publish only durable events, omitting file bodies from progress responses.
    /// Chỉ publish event đã bền vững, bỏ body file khỏi phản hồi tiến độ.
    pub(super) fn progress_event(&self, id: &str, mut event: timeline::TimelineEvent) {
        if let timeline::TimelinePayload::ToolResult {
            content, reference, ..
        } = &mut event.payload
        {
            *content = None;
            *reference = None;
        }
        if let Ok(mut turns) = self.live.lock() {
            if let Some(turn) = turns.get_mut(id) {
                turn.events.push(event);
                self.event_signal
                    .send_modify(|version| *version = version.wrapping_add(1));
            }
        }
    }

    /// Subscribe to bounded wakeups; readers always recover data from scoped storage.
    /// Đăng ký wakeup bounded; reader luôn đọc dữ liệu lại từ storage đúng scope.
    pub(crate) fn subscribe_events(&self) -> watch::Receiver<u64> {
        self.event_signal.subscribe()
    }

    /// Reserve a stream slot released automatically when its HTTP body is dropped.
    /// Giữ slot stream được trả tự động khi HTTP body bị drop.
    pub(crate) fn stream_slot(&self) -> Result<tokio::sync::OwnedSemaphorePermit, AppError> {
        self.stream_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| AppError::TooManyRequests)
    }

    /// Read scoped progress without acquiring a mutation lock or replaying effects.
    /// Đọc tiến độ đúng scope không lấy khóa mutation hoặc chạy lại effect.
    pub async fn progress(
        &self,
        owner: u64,
        project: u64,
        id: &str,
        request: &str,
        after: u64,
    ) -> Result<Vec<timeline::TimelineEvent>, AppError> {
        store::validate_id(id)?;
        store::validate_id(request)?;
        let mut conn = self.pool.acquire().await.map_err(db_error)?;
        Self::row(&mut conn, owner, project, id).await?;
        let turns = self.live.lock().map_err(|_| AppError::ServiceUnavailable)?;
        match turns.get(id) {
            Some(turn)
                if turn.owner == owner && turn.project == project && turn.request == request =>
            {
                Ok(turn
                    .events
                    .iter()
                    .filter(|event| event.session_sequence > after)
                    .cloned()
                    .collect())
            }
            _ => Ok(Vec::new()),
        }
    }

    /// Capture scoped live events without taking the mutation lock; never execute work.
    /// Chụp event đang chạy đúng scope không lấy khóa mutation; không thực thi công việc.
    pub(super) fn live_events(
        &self,
        owner: u64,
        project: u64,
        id: &str,
        request: &str,
    ) -> Result<Option<Vec<timeline::TimelineEvent>>, AppError> {
        let turns = self.live.lock().map_err(|_| AppError::ServiceUnavailable)?;
        Ok(turns
            .get(id)
            .filter(|turn| {
                turn.owner == owner && turn.project == project && turn.request == request
            })
            .map(|turn| turn.events.clone()))
    }

    /// Cancel only the currently registered request for this authenticated session owner.
    /// Chỉ hủy request hiện đăng ký của owner session xác thực này.
    pub async fn cancel(
        &self,
        owner: u64,
        project: u64,
        id: &str,
        request: &str,
    ) -> Result<bool, AppError> {
        store::validate_id(id)?;
        store::validate_id(request)?;
        let mut conn = self.pool.acquire().await.map_err(db_error)?;
        Self::row(&mut conn, owner, project, id).await?;
        let turns = self.live.lock().map_err(|_| AppError::ServiceUnavailable)?;
        let Some(turn) = turns.get(id).filter(|turn| {
            turn.owner == owner && turn.project == project && turn.request == request
        }) else {
            return Ok(false);
        };
        turn.cancel.send_replace(true);
        Ok(true)
    }
}

/// Wait for explicit cancellation, including an already delivered stop signal.
/// Chờ hủy tường minh, kể cả tín hiệu stop đã được gửi trước đó.
pub(super) async fn cancelled(receiver: &mut watch::Receiver<bool>) {
    if *receiver.borrow() {
        return;
    }
    let _ = receiver.wait_for(|value| *value).await;
}
