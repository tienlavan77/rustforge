//! Owns the advisory lock from acquisition through confirmed release or connection close.
//! Sở hữu khóa advisory từ lúc lấy đến khi xác nhận nhả hoặc đóng kết nối.

use super::{AppError, ChatSessionService, db_error, store};
use sqlx::{MySql, MySqlConnection, pool::PoolConnection};
use std::time::{Duration, Instant};

pub(super) struct SessionLock<'a> {
    conn: PoolConnection<MySql>,
    id: &'a str,
    operation: &'static str,
    request_id: Option<&'a str>,
    connection_id: u64,
    started: Instant,
    released: bool,
}

impl ChatSessionService {
    /// Wait for startup recovery, then run one operation with guaranteed cleanup on return.
    /// Đợi recovery khởi động, rồi chạy một thao tác với dọn khóa khi trả kết quả.
    pub(super) async fn with_lock<T>(
        &self,
        id: &str,
        operation: &'static str,
        request_id: Option<&str>,
        work: impl AsyncFnOnce(&mut MySqlConnection) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        self.startup_recovery.wait().await;
        self.with_lock_raw(id, operation, request_id, work).await
    }

    /// Run under the lock without waiting on the startup gate used by normal requests.
    /// Chạy dưới khóa mà không chờ cổng startup dành cho request thông thường.
    pub(super) async fn with_lock_raw<T>(
        &self,
        id: &str,
        operation: &'static str,
        request_id: Option<&str>,
        work: impl AsyncFnOnce(&mut MySqlConnection) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        let mut lock = SessionLock::acquire(self, id, operation, request_id).await?;
        let result = work(&mut lock.conn).await;
        lock.release(result.as_ref().err()).await;
        // A cleanup error must not turn a committed operation into an apparent failure.
        // Lỗi dọn khóa không biến thao tác đã commit thành lỗi giả.
        result
    }

    /// Hold a raw lock only in fixtures that simulate interrupted publication.
    /// Chỉ giữ khóa thô trong fixture mô phỏng publish bị gián đoạn.
    #[cfg(test)]
    pub(super) async fn lock<'a>(&self, id: &'a str) -> Result<SessionLock<'a>, AppError> {
        self.startup_recovery.wait().await;
        SessionLock::acquire(self, id, "test_fixture", None).await
    }
}

impl<'a> SessionLock<'a> {
    /// Obtain the lock on a connection that will never return to the pool with an unknown state.
    /// Lấy khóa trên kết nối không được trả vào pool khi trạng thái khóa chưa rõ.
    async fn acquire(
        service: &ChatSessionService,
        id: &'a str,
        operation: &'static str,
        request_id: Option<&'a str>,
    ) -> Result<Self, AppError> {
        store::validate_id(id)?;
        let name = format!("fr-chat-{id}");
        let mut conn = service.pool.acquire().await.map_err(|error| {
            tracing::warn!(target: "forgerust::chat", session_id=%id, operation, ?request_id, phase="pool_acquire", "chat lock database operation failed");
            db_error(error)
        })?;
        conn.close_on_drop();
        for attempt in 1..=2 {
            let (acquired, connection_id): (Option<i64>, u64) =
                sqlx::query_as("SELECT GET_LOCK(?,0), CAST(CONNECTION_ID() AS UNSIGNED)")
                    .bind(&name)
                    .fetch_one(&mut *conn)
                    .await
                    .map_err(|error| {
                        tracing::warn!(target: "forgerust::chat", session_id=%id, operation, ?request_id, attempt, phase="get_lock", "chat lock database operation failed");
                        db_error(error)
                    })?;
            match acquired {
                Some(1) => {
                    tracing::info!(target: "forgerust::chat", session_id=%id, operation, ?request_id, connection_id, attempt, "chat session lock acquired");
                    return Ok(Self {
                        conn,
                        id,
                        operation,
                        request_id,
                        connection_id,
                        started: Instant::now(),
                        released: false,
                    });
                }
                Some(0) => {
                    let holder: Result<Option<u64>, _> = tokio::time::timeout(
                        Duration::from_secs(2),
                        sqlx::query_scalar("SELECT CAST(IS_USED_LOCK(?) AS UNSIGNED)")
                            .bind(&name)
                            .fetch_one(&mut *conn),
                    )
                    .await
                    .map_err(|_| ())
                    .and_then(|result| result.map_err(|_| ()));
                    tracing::warn!(target: "forgerust::chat", session_id=%id, operation, ?request_id, connection_id, attempt, holder_connection_id=?holder.as_ref().ok().copied().flatten(), holder_lookup_ok=holder.is_ok(), error_code="SESSION_BUSY", "chat session lock contended");
                    if holder == Ok(None) && attempt == 1 {
                        continue;
                    }
                    return Err(AppError::Conflict(
                        "Session is busy; wait for its current operation".into(),
                    ));
                }
                _ => {
                    tracing::error!(target: "forgerust::chat", session_id=%id, operation, ?request_id, connection_id, ?acquired, "chat session GET_LOCK returned an invalid result");
                    return Err(AppError::InternalServerError(
                        "Could not acquire chat session lock".into(),
                    ));
                }
            }
        }
        return Err(AppError::InternalServerError(
            "Could not acquire chat session lock".into(),
        ));
    }

    /// Confirm release on the exact owning connection; close on drop if unconfirmed.
    /// Xác nhận nhả khóa trên đúng kết nối sở hữu; đóng kết nối nếu chưa xác nhận.
    async fn release(&mut self, work_error: Option<&AppError>) {
        let result = tokio::time::timeout(
            Duration::from_secs(2),
            sqlx::query_scalar::<_, Option<i64>>("SELECT RELEASE_LOCK(?)")
                .bind(format!("fr-chat-{}", self.id))
                .fetch_one(&mut *self.conn),
        )
        .await;
        let work_error_code = work_error.map(AppError::public_code);
        let held_ms = self.started.elapsed().as_millis() as u64;
        match result {
            Ok(Ok(Some(1))) => {
                self.released = true;
                tracing::info!(target: "forgerust::chat", session_id=%self.id, operation=self.operation, request_id=?self.request_id, connection_id=self.connection_id, held_ms, ?work_error_code, "chat session lock released");
            }
            other => {
                let (outcome, release_value) = match other {
                    Ok(Ok(value)) => ("unconfirmed", value),
                    Ok(Err(_)) => ("sql_error", None),
                    Err(_) => ("timeout", None),
                };
                tracing::error!(target: "forgerust::chat", session_id=%self.id, operation=self.operation, request_id=?self.request_id, connection_id=self.connection_id, held_ms, ?work_error_code, outcome, ?release_value, "chat session lock release not confirmed");
            }
        }
    }
}

impl Drop for SessionLock<'_> {
    /// Record cancellation or an unconfirmed release before SQLx discards the connection.
    /// Ghi nhận thao tác bị hủy hoặc nhả chưa xác nhận trước khi SQLx loại kết nối.
    fn drop(&mut self) {
        if !self.released {
            tracing::warn!(target: "forgerust::chat", session_id=%self.id, operation=self.operation, request_id=?self.request_id, connection_id=self.connection_id, held_ms=self.started.elapsed().as_millis() as u64, "chat session lock falling back to connection close");
        }
    }
}

#[cfg(test)]
impl std::ops::Deref for SessionLock<'_> {
    type Target = MySqlConnection;

    /// Expose the locked connection to recovery fixtures.
    /// Cho fixture recovery truy cập kết nối đang giữ khóa.
    fn deref(&self) -> &Self::Target {
        &self.conn
    }
}

#[cfg(test)]
impl std::ops::DerefMut for SessionLock<'_> {
    /// Expose mutable access to the locked connection to recovery fixtures.
    /// Cho fixture recovery truy cập mutable kết nối đang giữ khóa.
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.conn
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Check real advisory-lock cleanup from a separate connection after errors and cancellation.
    /// Kiểm tra nhả advisory lock thật từ kết nối khác sau lỗi và hủy thao tác.
    #[tokio::test]
    #[ignore = "requires a disposable local MariaDB via FORGERUST_CHAT_TEST_DATABASE_URL"]
    async fn session_lock_error_timeout_and_cancellation() {
        let url = std::env::var("FORGERUST_CHAT_TEST_DATABASE_URL").unwrap();
        let parsed = url::Url::parse(&url).unwrap();
        assert!(matches!(
            parsed.host_str(),
            Some("127.0.0.1" | "localhost" | "[::1]")
        ));
        let pool = sqlx::mysql::MySqlPoolOptions::new()
            .max_connections(4)
            .connect(&url)
            .await
            .unwrap();
        let service =
            ChatSessionService::new(pool.clone(), super::super::FileService::new(pool.clone()));
        let id = super::super::new_id().unwrap();
        let name = format!("fr-chat-{id}");
        let mut observer = pool.acquire().await.unwrap();
        observer.close_on_drop();
        for error in [
            None,
            Some(AppError::NotFound),
            Some(AppError::GatewayTimeout),
        ] {
            let expected = error.as_ref().map(AppError::public_code);
            let result = service
                .with_lock(&id, "test", None, async |_| error.map_or(Ok(()), Err))
                .await;
            assert_eq!(result.err().as_ref().map(AppError::public_code), expected);
            let acquired: Option<i64> = sqlx::query_scalar("SELECT GET_LOCK(?,0)")
                .bind(&name)
                .fetch_one(&mut *observer)
                .await
                .unwrap();
            assert_eq!(acquired, Some(1), "operation returned before lock release");
            let busy = service
                .with_lock(&id, "test_contender", None, async |_| Ok(()))
                .await;
            assert_eq!(busy.unwrap_err().public_code(), "SESSION_BUSY");
            let released: Option<i64> = sqlx::query_scalar("SELECT RELEASE_LOCK(?)")
                .bind(&name)
                .fetch_one(&mut *observer)
                .await
                .unwrap();
            assert_eq!(released, Some(1));
        }
        let (entered, wait) = tokio::sync::oneshot::channel();
        let task = tokio::spawn({
            let id = id.clone();
            async move {
                service
                    .with_lock(&id, "test_cancel", None, async |_| {
                        entered.send(()).unwrap();
                        std::future::pending::<Result<(), AppError>>().await
                    })
                    .await
            }
        });
        tokio::time::timeout(Duration::from_secs(5), wait)
            .await
            .unwrap()
            .unwrap();
        let holder: Option<u64> = sqlx::query_scalar("SELECT CAST(IS_USED_LOCK(?) AS UNSIGNED)")
            .bind(&name)
            .fetch_one(&mut *observer)
            .await
            .unwrap();
        assert!(holder.is_some());
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        let acquired: Option<i64> = sqlx::query_scalar("SELECT GET_LOCK(?,5)")
            .bind(&name)
            .fetch_one(&mut *observer)
            .await
            .unwrap();
        assert_eq!(acquired, Some(1), "cancellation failed to release lock");
    }
}
