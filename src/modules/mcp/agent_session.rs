//! Host-owned ACP/native loopback MCP endpoints reusing the production Session and registry.
//! Endpoint MCP loopback thuộc host ACP/native, tái sử dụng Session và registry production.

use super::{
    agent_edits::{EditContext, HostEditControl},
    server,
};
use serde_json::{Value, json};
use sqlx::MySqlPool;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::{
    io,
    net::SocketAddr,
    path::Path,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    sync::oneshot,
    task::JoinHandle,
};
use uuid::Uuid;

// Native host connection reuses this endpoint without changing ACP lifecycle.
// Kết nối host native tái sử dụng endpoint này, không đổi lifecycle ACP.
pub(crate) mod native;
pub(crate) use native::NativeConnection;

const FRAME_LIMIT: usize = 64 * 1024;
const RESPONSE_LIMIT: usize = 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const READ_TOOLS: [&str; 4] = ["code_grep", "code_read", "code_search", "file_read"];
const STAGED_TOOLS: [&str; 11] = [
    "apply_patch",
    "code_grep",
    "code_read",
    "code_search",
    "delete_file",
    "edit_begin",
    "edit_diff",
    "edit_file",
    "edit_status",
    "file_read",
    "write_file",
];
const AUTH_TIMEOUT: Duration = Duration::from_secs(3);

/// Own one short-lived MCP endpoint, private credential and exactly one connection.
/// Sở hữu endpoint MCP ngắn hạn, credential private và đúng một connection.
pub struct BoundMcpSession {
    address: SocketAddr,
    token: String,
    expires: Instant,
    catalog_verified: Arc<AtomicBool>,
    stop: Option<oneshot::Sender<()>>,
    task: Option<JoinHandle<io::Result<()>>>,
    edits: Option<Arc<EditContext>>,
}

impl BoundMcpSession {
    /// Bind trusted host project identity and registry before accepting adapter traffic.
    /// Bind identity project và registry từ host tin cậy trước khi nhận traffic adapter.
    pub async fn create(pool: MySqlPool, project_id: u64, lifetime: Duration) -> io::Result<Self> {
        Self::create_profile(pool, project_id, lifetime, false).await
    }

    /// Create staging only for an authorized embedding host with an approved isolated adapter profile.
    /// Chỉ tạo staging cho host tích hợp đã xác thực và profile adapter cô lập được duyệt.
    /// This library API grants no CLI live admission; host authorization and discovery isolation are prerequisites.
    /// API library không mở CLI live; quyền host và isolation discovery là điều kiện bắt buộc.
    pub async fn create_staged(
        pool: MySqlPool,
        project_id: u64,
        lifetime: Duration,
    ) -> io::Result<(Self, HostEditControl)> {
        let session = Self::create_profile(pool, project_id, lifetime, true).await?;
        let context = session
            .edits
            .clone()
            .ok_or_else(|| io::Error::other("profile_unavailable[forgerust_staged_edit]"))?;
        Ok((session, HostEditControl { context }))
    }

    /// Build either a reader or host-controlled staged session without agent-selectable escalation.
    /// Dựng session đọc hoặc staged do host điều khiển, không để agent nâng quyền.
    async fn create_profile(
        pool: MySqlPool,
        project_id: u64,
        lifetime: Duration,
        staged: bool,
    ) -> io::Result<Self> {
        Self::create_profile_operations(pool, project_id, lifetime, staged, None).await
    }

    /// Keep native receipts optional so existing ACP admission and wire behavior stay unchanged.
    /// Giữ receipt native tùy chọn để admission và wire ACP hiện có không thay đổi.
    async fn create_profile_operations(
        pool: MySqlPool,
        project_id: u64,
        lifetime: Duration,
        staged: bool,
        operations: Option<Arc<super::native_operation::Operations>>,
    ) -> io::Result<Self> {
        if lifetime.is_zero() || lifetime > Duration::from_secs(600) {
            return Err(io::Error::other("MCP session lifetime invalid"));
        }
        let (registry, mut session) = if staged {
            server::agent_profile_session(&pool, project_id, true).await?
        } else {
            server::agent_reader_session(&pool, project_id).await?
        };
        let names = session.snapshot.tools.keys().cloned().collect::<Vec<_>>();
        if !valid_profile_names(&names, staged) {
            return Err(io::Error::other(
                "mcp_unavailable: read-only catalog incomplete",
            ));
        }
        let edits = if staged {
            let (workspace, id) = server::agent_workspace(&session);
            Some(EditContext::new(
                workspace,
                id.ok_or_else(|| io::Error::other("workspace_unavailable"))?,
                pool.clone(),
                project_id,
                lifetime,
            ))
        } else {
            None
        };
        let task_edits = edits.clone();
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let address = listener.local_addr()?;
        let token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let expected = token.clone();
        let catalog_verified = Arc::new(AtomicBool::new(false));
        let verified = catalog_verified.clone();
        let expires = Instant::now() + lifetime;
        let (stop, mut stopped) = oneshot::channel();
        let task = tokio::spawn(async move {
            let serve = async {
                // Invalid probes cannot reserve or replace the one authenticated session.
                // Probe sai không được chiếm hoặc thay session đã xác thực.
                loop {
                    let (socket, _) = listener.accept().await?;
                    let mut reader = BufReader::new(socket);
                    let auth = tokio::time::timeout(AUTH_TIMEOUT, frame(&mut reader)).await;
                    let valid = matches!(auth, Ok(Ok(ref value)) if value["token"].as_str().is_some_and(|token| valid_token(token) && token==expected));
                    if !valid {
                        continue;
                    }
                    reader.get_mut().write_all(b"{\"ready\":true}\n").await?;
                    let mut initialized = false;
                    loop {
                        let request =
                            match tokio::time::timeout(REQUEST_TIMEOUT, frame(&mut reader)).await {
                                Ok(Ok(request)) => request,
                                Ok(Err(error)) if error.kind() == io::ErrorKind::UnexpectedEof => {
                                    return Ok(());
                                }
                                Ok(Err(error)) => return Err(error),
                                Err(_) => {
                                    return Err(io::Error::new(
                                        io::ErrorKind::TimedOut,
                                        "MCP request timeout",
                                    ));
                                }
                            };
                        let _edit_guard = match &task_edits {
                            Some(context) => {
                                let guard = context.gate.lock().await;
                                if operations.is_none() {
                                    context.check()?;
                                }
                                Some(guard)
                            }
                            None => None,
                        };
                        let reply = tokio::time::timeout(REQUEST_TIMEOUT, async {
                            if let Some(operations) = &operations {
                                let op = request["id"]
                                    .as_u64()
                                    .and_then(|id| operations.get(id))
                                    .ok_or_else(|| {
                                    io::Error::other("native_invocation_unregistered")
                                })?;
                                let dispatch = async {
                                    op.execute(async {
                                        if task_edits.as_ref().is_some_and(|context|context.check().is_err()) {
                                            return Some(json!({"jsonrpc":"2.0","id":request["id"],
                                                "error":{"code":-32000,"message":"workspace_unavailable"}}));
                                        }
                                        server::agent_reader_request(&pool,&registry,&mut session,&request).await
                                    }).await.flatten()
                                };
                                Ok::<_, io::Error>(op.clone().scope(dispatch).await)
                            } else {
                                Ok(server::agent_reader_request(
                                    &pool,
                                    &registry,
                                    &mut session,
                                    &request,
                                )
                                .await)
                            }
                        })
                        .await
                        .map_err(|_| {
                            io::Error::new(io::ErrorKind::TimedOut, "MCP handler timeout")
                        })??;
                        if let Some(response) = reply {
                            let bytes = response_bytes(&response)?;
                            reader.get_mut().write_all(&bytes).await?;
                            if request["method"] == "initialize" && response.get("result").is_some()
                            {
                                initialized = true;
                            }
                            if initialized && request["method"] == "tools/list" {
                                verify_profile_catalog(&response, staged)?;
                                verified.store(true, Ordering::Release);
                            }
                        }
                    }
                }
            };
            let result = tokio::select! {
                result = serve => result,
                _ = &mut stopped => Ok(()),
                _ = tokio::time::sleep(lifetime) => Ok(()),
            };
            if let Some(edits) = &task_edits {
                let cleanup = edits.shutdown().await;
                result?;
                cleanup
            } else {
                result
            }
        });
        Ok(Self {
            address,
            token,
            expires,
            catalog_verified,
            stop: Some(stop),
            task: Some(task),
            edits,
        })
    }

    /// Build the verified Codex ACP v1 stdio declaration without arbitrary server inputs.
    /// Dựng declaration stdio Codex ACP v1 đã xác minh, không nhận server tùy ý.
    pub fn codex_declaration(&self, executable: &Path) -> io::Result<Value> {
        self.declaration(executable)
    }

    /// Build the Claude ACP v1 stdio declaration independently from its delivery policy.
    /// Dựng declaration stdio Claude ACP v1 độc lập với delivery policy.
    pub fn claude_declaration(&self, executable: &Path) -> io::Result<Value> {
        self.declaration(executable)
    }

    /// Supply only owned loopback coordinates and a short-lived token through child env.
    /// Chỉ cấp tọa độ loopback thuộc host và token ngắn hạn qua env child.
    fn declaration(&self, executable: &Path) -> io::Result<Value> {
        if !executable.is_absolute() || Instant::now() >= self.expires {
            return Err(io::Error::other(
                "MCP session expired or executable invalid",
            ));
        }
        Ok(
            json!({"name":"forgerust","command":executable,"args":["agent-mcp-bridge"],
            "env":[{"name":"FORGERUST_ACP_MCP_ADDRESS","value":self.address.to_string()},
                   {"name":"FORGERUST_ACP_MCP_TOKEN","value":self.token}]}),
        )
    }

    /// Reject extra or altered declarations before spawn; never merge caller configuration.
    /// Từ chối declaration thêm hoặc sửa trước spawn; không merge cấu hình caller.
    pub fn validate_declarations(
        &self,
        declarations: &[Value],
        executable: &Path,
    ) -> io::Result<()> {
        if declarations.len() != 1 || declarations[0] != self.declaration(executable)? {
            return Err(io::Error::other("MCP declaration policy denied"));
        }
        Ok(())
    }

    /// Watch endpoint termination while an ACP prompt is running.
    /// Theo dõi endpoint kết thúc khi prompt ACP đang chạy.
    pub async fn wait_closed(&self) {
        loop {
            if self.task.as_ref().is_none_or(|task| task.is_finished()) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// Require the authenticated MCP client to obtain its restricted catalog before a prompt.
    /// Yêu cầu client MCP đã xác thực lấy catalog giới hạn trước khi gửi prompt.
    pub fn verify_ready(&self) -> io::Result<()> {
        if Instant::now() >= self.expires
            || self.task.as_ref().is_none_or(|task| task.is_finished())
            || !self.catalog_verified.load(Ordering::Acquire)
        {
            return Err(io::Error::other("ACP MCP session not verified"));
        }
        Ok(())
    }

    /// Revoke the endpoint and drop its Session/cache/overlay ownership before returning.
    /// Thu hồi endpoint và bỏ sở hữu Session/cache/overlay trước khi trả về.
    pub async fn close(&mut self) -> io::Result<()> {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(mut task) = self.task.take() {
            match tokio::time::timeout(Duration::from_secs(3), &mut task).await {
                Ok(result) => result.map_err(|_| io::Error::other("MCP task failed"))??,
                Err(_) => {
                    task.abort();
                    let _ = task.await;
                    return Err(io::Error::other("MCP cleanup timed out"));
                }
            }
        }
        if let Some(edits) = &self.edits {
            edits.shutdown().await?;
        }
        Ok(())
    }
}

impl Drop for BoundMcpSession {
    /// Revoke unfinished endpoints when parent ACP setup fails or its future is cancelled.
    /// Thu hồi endpoint chưa đóng khi setup ACP lỗi hoặc future parent bị hủy.
    fn drop(&mut self) {
        if let Some(edits) = &self.edits {
            edits.revoke();
        }
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

/// Proxy stdio to exactly the host-issued endpoint; no database/provider configuration is read.
/// Proxy stdio tới đúng endpoint do host cấp; không đọc cấu hình database/provider.
pub async fn run_bridge() -> io::Result<()> {
    let address: SocketAddr = std::env::var("FORGERUST_ACP_MCP_ADDRESS")
        .ok()
        .and_then(|s| s.parse().ok())
        .filter(|a: &SocketAddr| a.ip().is_loopback())
        .ok_or_else(|| io::Error::other("MCP bridge address invalid"))?;
    let token = std::env::var("FORGERUST_ACP_MCP_TOKEN")
        .map_err(|_| io::Error::other("MCP bridge credential missing"))?;
    if !valid_token(&token) {
        return Err(io::Error::other("MCP bridge credential invalid"));
    }
    let mut socket = TcpStream::connect(address)
        .await
        .map_err(|_| io::Error::other("MCP bridge session unavailable"))?;
    let auth = format!("{}\n", json!({"token":token}));
    socket.write_all(auth.as_bytes()).await?;
    let mut socket = BufReader::new(socket);
    let ready = tokio::time::timeout(AUTH_TIMEOUT, frame(&mut socket))
        .await
        .map_err(|_| io::Error::other("MCP bridge authentication timeout"))??;
    if ready["ready"] != true {
        return Err(io::Error::other("MCP bridge authentication rejected"));
    }
    let (mut remote_read, mut remote_write) = socket.into_inner().into_split();
    let mut input = tokio::io::stdin();
    let mut output = tokio::io::stdout();
    tokio::select! {
        result = tokio::io::copy(&mut input, &mut remote_write) => { result?; },
        result = tokio::io::copy(&mut remote_read, &mut output) => { result?; },
    }
    Ok(())
}

/// Read a bounded frame without buffering an unbounded attacker-controlled line.
/// Đọc frame bounded mà không buffer dòng do attacker điều khiển không giới hạn.
async fn frame<R: tokio::io::AsyncBufRead + Unpin>(reader: &mut R) -> io::Result<Value> {
    let mut bytes = Vec::new();
    loop {
        let chunk = reader.fill_buf().await?;
        if chunk.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "MCP peer closed",
            ));
        }
        let n = chunk
            .iter()
            .position(|b| *b == b'\n')
            .map_or(chunk.len(), |i| i + 1);
        if bytes.len() + n > FRAME_LIMIT {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "protocol_error: MCP frame exceeds limit",
            ));
        }
        let done = chunk[n - 1] == b'\n';
        bytes.extend_from_slice(&chunk[..n]);
        reader.consume(n);
        if done {
            break;
        }
    }
    serde_json::from_slice(&bytes).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "protocol_error: MCP frame invalid",
        )
    })
}

/// Validate a bounded opaque credential without including it in diagnostics.
/// Kiểm tra credential opaque bounded mà không đưa nó vào chẩn đoán.
fn valid_token(token: &str) -> bool {
    token.len() == 64 && token.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Match exactly the host-selected capability list; edit_commit is never an agent tool.
/// Khớp chính xác capability host chọn; edit_commit không bao giờ là tool agent.
fn valid_profile_names(names: &[String], staged: bool) -> bool {
    let mut sorted = names.to_vec();
    sorted.sort();
    let expected: &[&str] = if staged { &STAGED_TOOLS } else { &READ_TOOLS };
    sorted
        .iter()
        .map(String::as_str)
        .eq(expected.iter().copied())
}

/// Require the exact reader catalog and valid JSON-RPC before readiness.
/// Yêu cầu đúng catalog đọc và JSON-RPC hợp lệ trước readiness.
#[cfg(test)]
fn verify_catalog(response: &Value) -> io::Result<()> {
    verify_profile_catalog(response, false)
}

/// Check the selected immutable profile against the registry-derived wire response.
/// Kiểm tra profile bất biến đã chọn với response wire từ registry.
fn verify_profile_catalog(response: &Value, staged: bool) -> io::Result<()> {
    let names = response
        .pointer("/result/tools")
        .and_then(Value::as_array)
        .and_then(|tools| {
            tools
                .iter()
                .map(|tool| tool["name"].as_str().map(str::to_owned))
                .collect::<Option<Vec<_>>>()
        });
    let path_reader_valid = response
        .pointer("/result/tools")
        .and_then(Value::as_array)
        .and_then(|tools| tools.iter().find(|tool| tool["name"] == "file_read"))
        .is_some_and(|tool| {
            let schema = &tool["inputSchema"];
            schema["additionalProperties"] == false
                && schema["required"] == json!(["path"])
                && schema["properties"]
                    == json!({
                        "path":{"type":"string","minLength":1,"maxLength":1024},
                        "start_line":{"type":"integer","minimum":1,"maximum":4294967295_u64},
                        "end_line":{"type":"integer","minimum":1,"maximum":4294967295_u64},
                        "max_bytes":{"type":"integer","minimum":1,"maximum":65536},
                        "include_line_numbers":{"type":"boolean"}
                    })
        });
    if !path_reader_valid
        || response["jsonrpc"] != "2.0"
        || !names
            .as_deref()
            .is_some_and(|names| valid_profile_names(names, staged))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "protocol_error: MCP catalog invalid",
        ));
    }
    Ok(())
}

/// Bound encoded responses before writing; withhold oversized file contents.
/// Giới hạn response đã encode trước khi ghi; không gửi nội dung file quá lớn.
fn response_bytes(response: &Value) -> io::Result<Vec<u8>> {
    let mut bytes =
        serde_json::to_vec(response).map_err(|_| io::Error::other("MCP response invalid"))?;
    if bytes.len() > RESPONSE_LIMIT {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "protocol_error: MCP response exceeds limit",
        ));
    }
    bytes.push(b'\n');
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reject malformed credentials, incomplete/extra catalogs and unbounded responses.
    /// Từ chối credential sai, catalog thiếu/thừa và response không bounded.
    #[test]
    fn reader_policy_limits() {
        for token in ["", "x", &"a".repeat(65), &"g".repeat(64)] {
            assert!(!valid_token(token));
        }
        assert!(valid_token(&"a".repeat(64)));
        let mut good = json!({"jsonrpc":"2.0","id":1,"result":{"tools":READ_TOOLS.map(|name|json!({"name":name}))}});
        good["result"]["tools"][3]["inputSchema"] = json!({
            "additionalProperties":false,"required":["path"],"properties":{
                "path":{"type":"string","minLength":1,"maxLength":1024},
                "start_line":{"type":"integer","minimum":1,"maximum":4294967295_u64},
                "end_line":{"type":"integer","minimum":1,"maximum":4294967295_u64},
                "max_bytes":{"type":"integer","minimum":1,"maximum":65536},
                "include_line_numbers":{"type":"boolean"}
            }
        });
        for field in [
            "start_line",
            "end_line",
            "max_bytes",
            "include_line_numbers",
        ] {
            let mut malformed = good.clone();
            malformed["result"]["tools"][3]["inputSchema"]["properties"]
                .as_object_mut()
                .unwrap()
                .remove(field);
            assert!(verify_catalog(&malformed).is_err());
        }
        let mut unbounded = good.clone();
        unbounded["result"]["tools"][3]["inputSchema"]["properties"]["max_bytes"]["maximum"] =
            json!(65537);
        assert!(verify_catalog(&unbounded).is_err());
        verify_catalog(&good).unwrap();
        for names in [
            vec!["file_read"],
            vec![
                "file_read",
                "code_read",
                "code_search",
                "code_grep",
                "edit_commit",
            ],
            vec!["file_read", "code_read", "code_search", "code_search"],
        ] {
            assert!(verify_catalog(&json!({"jsonrpc":"2.0","result":{"tools":names.iter().map(|name|json!({"name":name})).collect::<Vec<_>>()}})).is_err());
        }
        assert!(response_bytes(&json!({"result":"x".repeat(RESPONSE_LIMIT)})).is_err());
    }

    /// Bound allocations even without a newline and reject malformed JSON.
    /// Giới hạn cấp phát ngay cả không có newline và từ chối JSON sai.
    #[tokio::test]
    async fn reader_frame_limits() {
        for bytes in [vec![b'x'; FRAME_LIMIT + 1], b"not-json\n".to_vec()] {
            let error = frame(&mut BufReader::new(std::io::Cursor::new(bytes)))
                .await
                .unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        }
    }
}
