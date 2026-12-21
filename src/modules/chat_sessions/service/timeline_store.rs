//! Session-locked timeline/checksum recovery through FileService; no provider execution.
//! Phục hồi timeline/checksum dưới khóa session qua FileService; không gọi provider.

use super::*;
use crate::modules::chat_sessions::{
    events,
    timeline::{TimelineEvent, TimelinePage, TimelinePayload},
};

impl ChatSessionService {
    /// Recover only an exact old/new canonical snapshot, never accept an arbitrary changed file.
    /// Chỉ recover snapshot canonical cũ/mới khớp, không nhận file đổi tùy ý.
    pub(super) async fn load_timeline(
        &self,
        conn: &mut MySqlConnection,
        row: &mut ChatSession,
    ) -> Result<Vec<TimelineEvent>, AppError> {
        let bytes = match timeline::read(&self.files, row.project_id, &row.id).await {
            Ok(bytes) => Some(bytes),
            Err(FileServiceError::FileNotFound) => None,
            Err(error) => return Err(store::file_error(error)),
        };
        let actual = bytes.as_ref().map(|bytes| store::hash(bytes));
        if let Some(pending) = row.timeline_pending_sha256.clone() {
            if actual.as_deref() == Some(&pending) {
                let seq = row
                    .timeline_pending_sequence
                    .ok_or_else(timeline::corrupt)?;
                let events =
                    timeline::decode(bytes.as_deref().ok_or_else(timeline::corrupt)?, &row.id)?;
                if events.len() as u64 != seq {
                    return Err(timeline::corrupt());
                }
                repo::timeline_finish(conn, row, &pending, seq)
                    .await
                    .map_err(db_error)?;
                row.timeline_sha256 = Some(pending);
                row.timeline_sequence = seq;
            } else if actual == row.timeline_sha256 {
                repo::timeline_clear(conn, row).await.map_err(db_error)?;
            } else {
                return Err(timeline::corrupt());
            }
            row.timeline_pending_sha256 = None;
            row.timeline_pending_sequence = None;
        }
        let events = match (&row.timeline_sha256, bytes) {
            (None, None) if row.timeline_sequence == 0 => Vec::new(),
            (None, Some(bytes)) if bytes.is_empty() && row.timeline_sequence == 0 => Vec::new(),
            (Some(expected), Some(bytes)) if Some(expected) == actual.as_ref() => {
                timeline::decode(&bytes, &row.id)?
            }
            _ => return Err(timeline::corrupt()),
        };
        if events.len() as u64 != row.timeline_sequence {
            return Err(timeline::corrupt());
        }
        for event in &events {
            if let TimelinePayload::ToolResult {
                reference: Some(reference),
                ..
            } = &event.payload
            {
                let bytes = self
                    .files
                    .read_file_bounded(row.project_id, &reference.path, timeline::MAX_FILE)
                    .await
                    .map_err(store::file_error)?;
                if bytes.len() as u64 != reference.bytes || store::hash(&bytes) != reference.sha256
                {
                    return Err(timeline::corrupt());
                }
            }
        }
        Ok(events)
    }

    /// Append by atomic compare-and-swap replacement, with durable intent on the same lock connection.
    /// Append bằng thay file atomic so checksum, có intent bền vững trên connection khóa.
    pub(super) async fn save_timeline(
        &self,
        conn: &mut MySqlConnection,
        row: &mut ChatSession,
        events: &[TimelineEvent],
    ) -> Result<(), AppError> {
        let bytes = timeline::encode(events, &row.id)?;
        let sha = store::hash(&bytes);
        let seq = events.len() as u64;
        if row.timeline_sha256.as_deref() == Some(&sha) {
            return Ok(());
        }
        repo::timeline_intent(conn, row, &sha, seq)
            .await
            .map_err(db_error)?;
        timeline::write(
            &self.files,
            row.project_id,
            &row.id,
            &bytes,
            row.timeline_sha256.as_deref(),
        )
        .await?;
        repo::timeline_finish(conn, row, &sha, seq)
            .await
            .map_err(db_error)?;
        row.timeline_sha256 = Some(sha);
        row.timeline_sequence = seq;
        Ok(())
    }

    /// Extend legacy transcript checkpoints without replacing existing tool/text ordering.
    /// Mở rộng checkpoint transcript cũ mà không thay thứ tự tool/text hiện có.
    pub(super) async fn sync_timeline(
        &self,
        conn: &mut MySqlConnection,
        row: &mut ChatSession,
        turns: &[ChatTurn],
    ) -> Result<(), AppError> {
        let mut events = self.load_timeline(conn, row).await?;
        timeline::reconcile(&mut events, turns, &row.id)?;
        self.save_timeline(conn, row, &events).await?;
        self.event_signal
            .send_modify(|version| *version = version.wrapping_add(1));
        Ok(())
    }

    /// Return exact-request pages from live durable events or recovered canonical history.
    /// Trả trang đúng request từ event durable đang chạy hoặc lịch sử canonical đã phục hồi.
    pub async fn events_page(
        &self,
        owner: u64,
        project: u64,
        id: &str,
        request: &str,
        after: u64,
        limit: usize,
        expected: Option<&str>,
    ) -> Result<events::ChatEventsPage, AppError> {
        store::validate_id(request)?;
        if !(1..=100).contains(&limit) {
            return Err(AppError::BadRequest("Event limit must be 1..100".into()));
        }
        let mut conn = self.pool.acquire().await.map_err(db_error)?;
        let row = Self::row(&mut conn, owner, project, id).await?;
        drop(conn);
        let (records, sha, durable_total) =
            if let Some(records) = self.live_events(owner, project, id, request)? {
                let bytes = serde_json::to_vec(&records).map_err(|_| timeline::corrupt())?;
                (records, store::hash(&bytes), row.timeline_sequence)
            } else {
                // Reject a poll for a request absent from durable history before taking the
                // session lock; a new POST may be persisting that request concurrently.
                // Từ chối poll request chưa có trong history trước khi lấy lock; POST mới có thể
                // đang persist request đó đồng thời.
                let bytes = match store::read(&self.files, project, id).await {
                    Ok(bytes) => bytes,
                    Err(FileServiceError::FileNotFound) => return Err(AppError::NotFound),
                    Err(error) => return Err(store::file_error(error)),
                };
                let turns = store::decode(&bytes, row.last_sequence)?;
                if !turns.iter().any(|turn| turn.request_id == request) {
                    return Err(AppError::NotFound);
                }
                self.with_lock(id, "events_page", Some(request), async |conn| {
                    let mut row = Self::row(conn, owner, project, id).await?;
                    let turns = self.recover(conn, &mut row).await?;
                    let turn = turns
                        .iter()
                        .find(|t| t.request_id == request)
                        .ok_or(AppError::NotFound)?;
                    let mut records: Vec<super::super::timeline::TimelineEvent> = self
                        .load_timeline(conn, &mut row)
                        .await?
                        .into_iter()
                        .filter(|e| {
                            e.turn_sequence == turn.sequence
                                && e.request_id.as_deref().is_none_or(|value| value == request)
                        })
                        .map(|mut e| {
                            e.request_id = Some(request.into());
                            e
                        })
                        .collect();
                    timeline::hydrate_messages(&mut records, &turns);
                    Ok((
                        records,
                        row.timeline_sha256.ok_or_else(timeline::corrupt)?,
                        row.timeline_sequence,
                    ))
                })
                .await?
            };
        let total = records.last().map_or(durable_total, |e| e.session_sequence);
        if after > total || expected.is_some_and(|value| value != sha) {
            return Err(AppError::Conflict("Stale event snapshot or cursor".into()));
        }
        let projected = events::project_page(&records, after);
        let has_more = projected.len() > limit;
        let selected: Vec<_> = projected.into_iter().take(limit).collect();
        let next_after = if has_more {
            selected.last().map(|e| e.session_sequence)
        } else {
            None
        };
        Ok(events::ChatEventsPage {
            schema_version: 1,
            session_id: id.into(),
            snapshot_sha256: sha,
            total_sequence: total,
            next_after,
            events: selected,
        })
    }

    /// Read one scoped canonical page; restoring history never runs tools or providers.
    /// Đọc trang canonical đúng scope; restore không chạy tool/provider.
    pub async fn timeline_page(
        &self,
        owner: u64,
        project: u64,
        id: &str,
        after: u64,
        limit: usize,
        expected: Option<&str>,
    ) -> Result<TimelinePage, AppError> {
        self.with_lock(id, "timeline_page", None, async |conn| {
            let mut row = Self::row(conn, owner, project, id).await?;
            let turns = self.recover(conn, &mut row).await?;
            let mut events = self.load_timeline(conn, &mut row).await?;
            timeline::hydrate_messages(&mut events, &turns);
            timeline::page(
                &events,
                id,
                row.timeline_sha256.ok_or_else(timeline::corrupt)?,
                after,
                limit,
                expected,
            )
        })
        .await
    }

    /// Return already saved tool details by call ID after owner/project/checksum verification.
    /// Trả chi tiết tool đã lưu theo call ID sau kiểm tra owner/project/checksum.
    pub async fn tool_detail(
        &self,
        owner: u64,
        project: u64,
        id: &str,
        call: &str,
    ) -> Result<TimelineEvent, AppError> {
        store::validate_id(call)?;
        self.with_lock(id, "tool_detail", None, async |conn| {
        let mut row = Self::row(conn, owner, project, id).await?;
        self.recover(conn, &mut row).await?;
        let events = self.load_timeline(conn, &mut row).await?;
        events.into_iter().find(|event| matches!(&event.payload,TimelinePayload::ToolResult{tool_call_id,..} if tool_call_id==call)).ok_or(AppError::NotFound)
        }).await
    }
}
