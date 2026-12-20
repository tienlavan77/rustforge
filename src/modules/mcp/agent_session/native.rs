//! Native-only host connector to the existing authenticated MCP loopback endpoint.
//! Connector host chỉ native tới endpoint MCP loopback xác thực hiện có.

use super::*;
use crate::modules::agent::contract::NativeError;
use crate::modules::mcp::native_operation::{Invocation, Operations};
use tokio::io::AsyncReadExt;

/// Own the MCP endpoint and its sole native connection; coordinates never enter model input.
/// Sở hữu endpoint MCP và kết nối native duy nhất; tọa độ không vào input model.
pub(crate) struct NativeConnection {
    bound: BoundMcpSession,
    peer: BufReader<TcpStream>,
    next_id: u64,
    catalog: Vec<Value>,
    pending_reply: Option<u64>,
    cleanup_uncertain: bool,
    revoked: bool,
    reply_buffer: Vec<u8>,
    pub(crate) operations: Arc<Operations>,
    pub(crate) evidence_session: u128,
    invocation: Option<Arc<Invocation>>,
    #[cfg(test)]
    pub(crate) publication: Option<(
        tokio::sync::oneshot::Sender<()>,
        tokio::sync::oneshot::Receiver<()>,
    )>,
}
#[cfg(test)]
tokio::task_local! {
    pub(crate) static TEST_ENTRY_RECEIPT: Arc<std::sync::Mutex<Option<(bool, crate::modules::mcp::agent_edits::EntryReceipt)>>>;
}
impl NativeConnection {
    /// Resolve only a host-selected authorized project/profile and obtain its exact catalog.
    /// Chỉ resolve project/profile host đã authorize và lấy catalog chính xác.
    pub(crate) async fn create(
        pool: MySqlPool,
        project: u64,
        lifetime: Duration,
        staged: bool,
    ) -> Result<(Self, Option<HostEditControl>), NativeError> {
        let operations = Arc::new(Operations::default());
        let bound = BoundMcpSession::create_profile_operations(
            pool,
            project,
            lifetime,
            staged,
            Some(operations.clone()),
        )
        .await
        .map_err(|_| NativeError::Permission)?;
        let control = bound
            .edits
            .clone()
            .map(|context| HostEditControl { context });
        let mut peer = BufReader::new(
            TcpStream::connect(bound.address)
                .await
                .map_err(|_| NativeError::Transport)?,
        );
        peer.get_mut()
            .write_all(format!("{}\n", json!({"token":bound.token})).as_bytes())
            .await
            .map_err(|_| NativeError::Transport)?;
        let ready = tokio::time::timeout(AUTH_TIMEOUT, read_reply(&mut peer, &mut Vec::new()))
            .await
            .map_err(|_| NativeError::Timeout)??;
        if ready["ready"] != true {
            return Err(NativeError::Protocol);
        }
        let mut client = Self {
            bound,
            peer,
            next_id: 1,
            catalog: vec![],
            pending_reply: None,
            cleanup_uncertain: false,
            revoked: false,
            reply_buffer: Vec::new(),
            operations,
            evidence_session: uuid::Uuid::new_v4().as_u128(),
            invocation: None,
            #[cfg(test)]
            publication: None,
        };
        let initialized = tokio::time::timeout(
            AUTH_TIMEOUT,
            client.rpc(
                "initialize",
                json!({"protocolVersion":"2025-06-18","capabilities":{}}),
            ),
        )
        .await
        .map_err(|_| NativeError::Timeout)??;
        if initialized.get("error").is_some() {
            return Err(NativeError::Permission);
        }
        let listed = tokio::time::timeout(AUTH_TIMEOUT, client.rpc("tools/list", json!({})))
            .await
            .map_err(|_| NativeError::Timeout)??;
        verify_profile_catalog(&listed, staged).map_err(|_| NativeError::Permission)?;
        client
            .bound
            .verify_ready()
            .map_err(|_| NativeError::Permission)?;
        client.catalog = listed["result"]["tools"]
            .as_array()
            .cloned()
            .ok_or(NativeError::Protocol)?;
        client
            .catalog
            .sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        Ok((client, control))
    }
    /// Return the immutable registry-derived schemas, not a second catalog.
    /// Trả schema bất biến từ registry, không tạo catalog thứ hai.
    pub(crate) fn catalog(&self) -> &[Value] {
        &self.catalog
    }
    /// Refuse expired, revoked or stopped owner before each invocation.
    /// Từ chối owner hết hạn, thu hồi hoặc đã dừng trước mỗi invocation.
    pub(crate) fn check(&self) -> Result<(), NativeError> {
        if self.revoked {
            return Err(NativeError::Permission);
        }
        self.bound
            .verify_ready()
            .map_err(|_| NativeError::Permission)?;
        if let Some(edits) = &self.bound.edits {
            edits.check().map_err(|_| NativeError::Permission)?;
        }
        Ok(())
    }
    /// Invoke production MCP admission/dispatcher through the already authenticated connection.
    /// Gọi admission/dispatcher MCP production qua kết nối đã xác thực.
    pub(crate) async fn call(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, NativeError> {
        self.check()?;
        if !self.catalog.iter().any(|t| t["name"] == name) {
            return Err(NativeError::Permission);
        }
        let rpc = self.next_id;
        let response = self
            .rpc("tools/call", json!({"name":name,"arguments":arguments}))
            .await?;
        #[cfg(test)]
        if name == "file_read" {
            if let Some(context) = &self.bound.edits {
                if let Ok(slot) = TEST_ENTRY_RECEIPT.try_with(Clone::clone) {
                    if let Some(path) = arguments["path"].as_str() {
                        let control = HostEditControl {
                            context: context.clone(),
                        };
                        let observed = control
                            .observe_entry(context.project(), path)
                            .await
                            .map_err(|_| NativeError::Transport)?;
                        *slot.lock().map_err(|_| NativeError::Transport)? = Some(observed);
                    }
                }
            }
        }
        let control = self.bound.edits.as_ref().map(|context| HostEditControl {
            context: context.clone(),
        });
        crate::modules::agent::acceptance::staged_evidence::tool(
            self.evidence_session,
            rpc,
            name,
            &arguments,
            &response,
            control.as_ref(),
        )
        .await;
        drop(control);
        crate::modules::agent::acceptance::tool(
            self.evidence_session,
            rpc,
            name,
            &arguments,
            &response,
        );
        Ok(response)
    }
    /// Bound request/reply framing and correlate JSON-RPC identity; never replay an operation.
    /// Bound framing request/reply và đối chiếu identity JSON-RPC; không replay operation.
    async fn rpc(&mut self, method: &str, params: Value) -> Result<Value, NativeError> {
        let id = self.next_id;
        self.next_id = self.next_id.checked_add(1).ok_or(NativeError::Limit)?;
        let mut bytes =
            serde_json::to_vec(&json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))
                .map_err(|_| NativeError::Protocol)?;
        if bytes.len() + 1 > FRAME_LIMIT {
            return Err(NativeError::Limit);
        }
        bytes.push(b'\n');
        self.invocation = Some(
            self.operations
                .register(id)
                .map_err(|_| NativeError::Protocol)?,
        );
        #[cfg(test)]
        if let Some(barrier) = self.publication.take() {
            if let Some(op) = &self.invocation {
                *op.publication.lock().map_err(|_| NativeError::Protocol)? = Some(barrier);
            }
        }
        self.pending_reply = Some(id);
        self.peer
            .get_mut()
            .write_all(&bytes)
            .await
            .map_err(|_| NativeError::Transport)?;
        let reply = match read_reply(&mut self.peer, &mut self.reply_buffer).await {
            Ok(reply) => reply,
            Err(error) => {
                if matches!(error, NativeError::Protocol | NativeError::Limit) {
                    self.cleanup_uncertain = true;
                }
                return Err(error);
            }
        };
        if !valid_reply(&reply, id) {
            self.cleanup_uncertain = true;
            return Err(NativeError::Protocol);
        }
        if self
            .invocation
            .as_ref()
            .is_none_or(|op| op.receipt().is_none())
        {
            return Err(NativeError::Protocol);
        }
        if let Some(op) = &self.invocation {
            op.observe("wire_reply_correlated");
        }
        self.pending_reply = None;
        Ok(reply)
    }
    /// Revoke authority synchronously when the runner future is dropped; host still owns join.
    /// Thu hồi quyền đồng bộ khi future runner bị drop; host vẫn sở hữu việc join.
    pub(crate) fn revoke(&mut self) {
        self.revoked = true;
        let edits = self.bound.edits.clone();
        if let Some(op) = &self.invocation {
            op.cancel(|| {
                if let Some(edits) = edits {
                    edits.revoke();
                }
            });
        } else if let Some(edits) = edits {
            edits.revoke();
        }
        // Keep endpoint ownership until a matching completion or explicit cleanup.
        // Giữ ownership endpoint tới completion khớp hoặc cleanup tường minh.
    }
    /// Revoke authority first, then await the exact completion receipt within the cleanup budget.
    /// Thu hồi quyền trước, rồi chờ receipt completion chính xác trong budget cleanup.
    pub(crate) async fn close(&mut self) -> Result<(), NativeError> {
        self.revoke();
        if let Some(id) = self.pending_reply {
            if let Some(op) = &self.invocation {
                op.observe("invocation_drain");
            }
            let Some(op) = self.invocation.as_ref() else {
                return Err(NativeError::Transport);
            };
            // Completion survives a lost reply. Partial framing never discards prefix bytes.
            // Completion tồn tại khi mất reply. Framing dở không bỏ bytes prefix.
            let wait = async {
                tokio::select! { biased;
                    receipt=op.finished()=>Some((receipt,false)),
                    reply=read_reply(&mut self.peer,&mut self.reply_buffer)=>{
                        match reply {Ok(reply) if valid_reply(&reply,id)=>Some((op.finished().await,true)),_=>None}
                    }
                }
            };
            match tokio::time::timeout(Duration::from_secs(2), wait).await {
                Ok(Some((_, true))) => self.pending_reply = None,
                // A receipt confirms domain completion, not consumption of a valid wire frame.
                // Receipt xác nhận domain hoàn tất, không xác nhận đã đọc wire frame hợp lệ.
                Ok(Some((_, false))) => {}
                _ => {
                    self.cleanup_uncertain = true;
                    return Err(NativeError::Transport);
                }
            }
        }
        let closed = self.bound.close().await.map_err(|_| NativeError::Transport);
        if self.cleanup_uncertain {
            Err(NativeError::Transport)
        } else {
            closed
        }
    }
}
/// Accept only the complete reply belonging to the pending host request.
/// Chỉ nhận reply hoàn chỉnh thuộc request host đang chờ.
fn valid_reply(reply: &Value, id: u64) -> bool {
    reply["jsonrpc"] == "2.0" && reply["id"] == id
}

#[cfg(test)]
mod tests;

/// Read a response using a hard byte cap before parsing, including newline-free responses.
/// Đọc response với byte cap cứng trước parse kể cả response không newline.
async fn read_reply(
    reader: &mut BufReader<TcpStream>,
    bytes: &mut Vec<u8>,
) -> Result<Value, NativeError> {
    loop {
        let b = reader.read_u8().await.map_err(|_| NativeError::Transport)?;
        if bytes.len() >= RESPONSE_LIMIT {
            return Err(NativeError::Limit);
        }
        if b == b'\n' {
            break;
        }
        bytes.push(b);
    }
    let result = serde_json::from_slice(bytes).map_err(|_| NativeError::Protocol);
    if result.is_ok() {
        bytes.clear();
    }
    result
}
