//! Bounded Unix-socket bridge for the project-scoped code-read cache.
//! Cầu nối Unix-socket bounded cho cache code-read theo project.

use std::{io, path::Path, sync::Arc, time::Duration};

use serde::{Deserialize, Serialize};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{UnixListener, UnixStream},
    time::timeout,
};

use super::code_read::{self, CodeCache, ReadCodeRequest, ReadCodeResponse};
use crate::modules::files::service::FileService;

pub const PROTOCOL_VERSION: u16 = 1;
pub const MAX_FRAME_BYTES: usize = 64 * 1024;
pub const MAX_IN_FLIGHT: usize = 16;
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// Return the bounded request deadline, allowing only a test-only override.
/// Trả deadline bounded, chỉ cho phép override dành riêng cho test.
fn request_timeout() -> Duration {
    if crate::config::control_plane::is_production_runtime() {
        return REQUEST_TIMEOUT;
    }
    std::env::var("FORGERUST_CODE_READ_DAEMON_TEST_TIMEOUT_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .map(|value| Duration::from_millis(value.clamp(1, 10_000)))
        .unwrap_or(REQUEST_TIMEOUT)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeRequest {
    pub version: u16,
    pub request_id: String,
    pub project_id: u64,
    pub operation: String,
    pub path: String,
    pub start_line: Option<u32>,
    pub end_line: Option<u32>,
    pub expected_sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeResponse {
    pub version: u16,
    pub request_id: String,
    pub ok: bool,
    pub result: Option<ReadCodeResponse>,
    pub error: Option<String>,
    pub stats: Option<BridgeStats>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BridgeStats {
    pub cache_hits: u64,
    pub cache_misses: u64,
}

/// Run the daemon and keep one cache owner for every accepted client.
/// Chạy daemon và giữ một cache owner duy nhất cho mọi client kết nối.
pub async fn run_daemon(
    files: FileService,
    trusted_project_id: u64,
    socket: &Path,
) -> io::Result<()> {
    if let Some(parent) = socket.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let _ = tokio::fs::remove_file(socket).await;
    let listener = UnixListener::bind(socket)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tokio::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o600)).await?;
    }
    let cache = Arc::new(CodeCache::new());
    let semaphore = Arc::new(tokio::sync::Semaphore::new(MAX_IN_FLIGHT));
    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let (stream, _) = accepted?;
                let files = files.clone();
                let cache = Arc::clone(&cache);
                let semaphore = Arc::clone(&semaphore);
                tokio::spawn(async move {
                    let _permit = match semaphore.acquire_owned().await { Ok(p) => p, Err(_) => return };
                    let _ = serve_client(stream, files, cache, trusted_project_id).await;
                });
            }
            _ = shutdown_signal() => break,
        }
    }
    let _ = tokio::fs::remove_file(socket).await;
    Ok(())
}

/// Serve newline-delimited requests with bounded frames and trusted scope.
/// Phục vụ request từng dòng với frame bounded và scope đáng tin cậy.
async fn serve_client(
    stream: UnixStream,
    files: FileService,
    cache: Arc<CodeCache>,
    trusted_project_id: u64,
) -> io::Result<()> {
    let (mut reader, mut write_half) = stream.into_split();
    loop {
        let Some(line) = read_frame(&mut reader).await? else {
            break;
        };
        let response = if line.len() > MAX_FRAME_BYTES {
            BridgeResponse {
                version: PROTOCOL_VERSION,
                request_id: String::new(),
                ok: false,
                result: None,
                error: Some("request_too_large".into()),
                stats: None,
            }
        } else {
            match serde_json::from_slice::<BridgeRequest>(&line) {
                Ok(request) => handle_request(request, &files, &cache, trusted_project_id).await,
                Err(_) => BridgeResponse {
                    version: PROTOCOL_VERSION,
                    request_id: String::new(),
                    ok: false,
                    result: None,
                    error: Some("invalid_request".into()),
                    stats: None,
                },
            }
        };
        let payload = serde_json::to_vec(&response).map_err(io::Error::other)?;
        if payload.len() > MAX_FRAME_BYTES {
            return Err(io::Error::other("response_too_large"));
        }
        write_half.write_all(&payload).await?;
        write_half.write_all(b"\n").await?;
    }
    Ok(())
}

/// Read one newline-delimited frame without allocating beyond the protocol bound.
/// Đọc một frame phân cách newline mà không cấp phát vượt giới hạn protocol.
async fn read_frame(reader: &mut tokio::net::unix::OwnedReadHalf) -> io::Result<Option<Vec<u8>>> {
    let mut frame = Vec::new();
    let mut byte = [0_u8; 1];
    loop {
        let read = reader.read(&mut byte).await?;
        if read == 0 {
            return if frame.is_empty() {
                Ok(None)
            } else {
                Ok(Some(frame))
            };
        }
        frame.push(byte[0]);
        if frame.len() > MAX_FRAME_BYTES {
            while byte[0] != b'\n' {
                if reader.read(&mut byte).await? == 0 {
                    break;
                }
            }
            return Ok(Some(frame));
        }
        if byte[0] == b'\n' {
            return Ok(Some(frame));
        }
    }
}

/// Validate protocol, operation and project identity before using the shared cache.
/// Kiểm tra protocol, operation và project trước khi dùng cache dùng chung.
async fn handle_request(
    request: BridgeRequest,
    files: &FileService,
    cache: &CodeCache,
    trusted_project_id: u64,
) -> BridgeResponse {
    let request_id = request.request_id.clone();
    let fail = |error: &str| BridgeResponse {
        version: PROTOCOL_VERSION,
        request_id: request_id.clone(),
        ok: false,
        result: None,
        error: Some(error.into()),
        stats: None,
    };
    if request.request_id.is_empty() || request.request_id.len() > 128 {
        return fail("invalid_request_id");
    }
    if request.version != PROTOCOL_VERSION {
        return fail("unsupported_version");
    }
    if request.project_id != trusted_project_id {
        return fail("project_context_mismatch");
    }
    if request.operation != "code_read" {
        if request.operation == "stats" {
            let (cache_hits, cache_misses) = cache.stats();
            return BridgeResponse {
                version: PROTOCOL_VERSION,
                request_id,
                ok: true,
                result: None,
                error: None,
                stats: Some(BridgeStats {
                    cache_hits,
                    cache_misses,
                }),
            };
        }
        if request.operation == "test_delay"
            && !crate::config::control_plane::is_production_runtime()
        {
            let delayed = timeout(
                request_timeout(),
                tokio::time::sleep(Duration::from_millis(200)),
            )
            .await;
            return if delayed.is_err() {
                fail("timeout")
            } else {
                fail("test_delay_complete")
            };
        }
        return fail("unsupported_operation");
    }
    let result = timeout(
        request_timeout(),
        code_read::read_indexed_with_cache(
            files,
            cache,
            ReadCodeRequest {
                project_id: trusted_project_id,
                path: request.path,
                start_line: request.start_line,
                end_line: request.end_line,
                expected_sha256: request.expected_sha256,
            },
        ),
    )
    .await;
    match result {
        Ok(Ok(value)) => BridgeResponse {
            version: PROTOCOL_VERSION,
            request_id,
            ok: true,
            result: Some(value),
            error: None,
            stats: None,
        },
        Ok(Err(crate::modules::tools::code_read::CodeReadError::IndexFileNotFound)) => {
            fail("index_not_found")
        }
        Ok(Err(crate::modules::tools::code_read::CodeReadError::StaleIndex { .. })) => {
            fail("stale_index")
        }
        Ok(Err(_)) => fail("code_read_failed"),
        Err(_) => fail("timeout"),
    }
}

/// Wait for Ctrl-C or SIGTERM so restart tests can stop the daemon cleanly.
/// Chờ Ctrl-C hoặc SIGTERM để test restart dừng daemon đúng cách.
async fn shutdown_signal() {
    #[cfg(unix)]
    {
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                .expect("install SIGTERM handler");
        tokio::select! { _ = tokio::signal::ctrl_c() => {}, _ = terminate.recv() => {} }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

/// Connect to the daemon and perform one bounded request with a deadline.
/// Kết nối daemon và thực hiện một request bounded với deadline.
pub async fn request(socket: &Path, request: BridgeRequest) -> io::Result<BridgeResponse> {
    let stream = timeout(REQUEST_TIMEOUT, UnixStream::connect(socket))
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "daemon_unavailable"))??;
    let (read_half, mut write_half) = stream.into_split();
    let payload = serde_json::to_vec(&request).map_err(io::Error::other)?;
    if payload.len() > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "request_too_large",
        ));
    }
    write_half.write_all(&payload).await?;
    write_half.write_all(b"\n").await?;
    let mut reader = read_half;
    let frame = timeout(REQUEST_TIMEOUT, read_frame(&mut reader))
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "timeout"))??
        .ok_or_else(|| io::Error::other("empty_response"))?;
    serde_json::from_slice(&frame).map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::MySqlPool;

    /// Build a lazy FileService for protocol validation tests that stop before I/O.
    /// Tạo FileService lazy cho test kiểm tra protocol dừng trước khi I/O.
    fn files() -> FileService {
        FileService::new(MySqlPool::connect_lazy("mysql://test:test@127.0.0.1:1/test").unwrap())
    }

    /// Reject a caller project override before touching the project filesystem.
    /// Từ chối project override trước khi chạm vào filesystem của project.
    #[tokio::test]
    async fn rejects_project_context_override() {
        let response = handle_request(
            BridgeRequest {
                version: PROTOCOL_VERSION,
                request_id: "r1".into(),
                project_id: 8,
                operation: "code_read".into(),
                path: "src/lib.rs".into(),
                start_line: None,
                end_line: None,
                expected_sha256: None,
            },
            &files(),
            &CodeCache::new(),
            7,
        )
        .await;
        assert_eq!(response.error.as_deref(), Some("project_context_mismatch"));
    }

    /// Reject unsupported protocol versions without filesystem or SQL access.
    /// Từ chối version protocol không hỗ trợ mà không đọc filesystem hay SQL.
    #[tokio::test]
    async fn rejects_unknown_version() {
        let response = handle_request(
            BridgeRequest {
                version: 99,
                request_id: "r2".into(),
                project_id: 7,
                operation: "code_read".into(),
                path: "src/lib.rs".into(),
                start_line: None,
                end_line: None,
                expected_sha256: None,
            },
            &files(),
            &CodeCache::new(),
            7,
        )
        .await;
        assert_eq!(response.error.as_deref(), Some("unsupported_version"));
    }

    /// Keep cache statistics bounded and free of filesystem details.
    /// Giữ thống kê cache bounded và không chứa chi tiết filesystem.
    #[test]
    fn cache_stats_are_process_local() {
        let cache = CodeCache::new();
        assert_eq!(cache.stats(), (0, 0));
        cache.record_lookup(false);
        cache.record_lookup(true);
        assert_eq!(cache.stats(), (1, 1));
    }

    /// Reject stats access when the caller project differs from daemon scope.
    /// Từ chối stats khi project caller khác scope của daemon.
    #[tokio::test]
    async fn stats_rejects_project_context_override() {
        let response = handle_request(
            BridgeRequest {
                version: PROTOCOL_VERSION,
                request_id: "stats-override".into(),
                project_id: 8,
                operation: "stats".into(),
                path: String::new(),
                start_line: None,
                end_line: None,
                expected_sha256: None,
            },
            &files(),
            &CodeCache::new(),
            7,
        )
        .await;
        assert_eq!(response.error.as_deref(), Some("project_context_mismatch"));
    }
}
