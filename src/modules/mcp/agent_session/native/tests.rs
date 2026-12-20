//! Native reply framing cancellation regression; no database or provider required.
//! Hồi quy cancellation framing reply native; không cần database hoặc provider.

use super::*;
use futures_util::FutureExt;
use tokio::sync::oneshot;

/// Keep the partially consumed prefix across cancellation; reject a foreign RPC ID.
/// Giữ prefix đã đọc qua cancellation; từ chối RPC ID khác.
#[tokio::test]
async fn native_n4r2_partial_reply_drain() {
    for wrong_id in [false, true] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (prefix_tx, prefix_rx) = oneshot::channel();
        let (release_tx, release_rx) = oneshot::channel();
        let task = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            socket
                .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":")
                .await
                .unwrap();
            prefix_tx.send(()).unwrap();
            release_rx.await.unwrap();
            socket
                .write_all(if wrong_id {
                    b"8,\"result\":{}}\n"
                } else {
                    b"7,\"result\":{}}\n"
                })
                .await
                .unwrap();
        });
        let mut reader = BufReader::new(TcpStream::connect(addr).await.unwrap());
        prefix_rx.await.unwrap();
        let mut buffer = Vec::new();
        // Poll until the prefix has been consumed and the next byte is pending.
        // Poll tới khi prefix đã được tiêu thụ và byte kế tiếp còn pending.
        loop {
            assert!(
                read_reply(&mut reader, &mut buffer)
                    .now_or_never()
                    .is_none()
            );
            if !buffer.is_empty() {
                break;
            }
            tokio::task::yield_now().await;
        }
        assert_eq!(buffer, b"{\"jsonrpc\":\"2.0\",\"id\":");
        release_tx.send(()).unwrap();
        let reply =
            tokio::time::timeout(Duration::from_secs(2), read_reply(&mut reader, &mut buffer))
                .await
                .unwrap()
                .unwrap();
        assert_eq!(valid_reply(&reply, 7), !wrong_id);
        assert!(buffer.is_empty());
        task.await.unwrap();
    }
}
/// Completion receipts are endpoint-local, single invocation evidence; missing receipts stay pending.
/// Receipt completion là evidence invocation riêng endpoint; thiếu receipt vẫn pending.
#[tokio::test]
async fn native_n4r2_receipt_identity_and_not_admitted() {
    use crate::modules::mcp::native_operation::{Operations, Receipt};
    let a = Operations::default();
    let b = Operations::default();
    let op = a.register(7).unwrap();
    assert!(a.register(8).is_err());
    assert!(b.get(7).is_none());
    assert!(a.get(8).is_none());
    op.cancel(|| {});
    let called = std::sync::atomic::AtomicBool::new(false);
    assert!(
        op.execute(async { called.store(true, std::sync::atomic::Ordering::SeqCst) })
            .await
            .is_none()
    );
    assert!(!called.load(std::sync::atomic::Ordering::SeqCst));
    assert_eq!(op.finished().await, Receipt::NotAdmitted);
    let next = a.register(8).unwrap();
    next.execute(async {}).await;
    assert_eq!(next.finished().await, Receipt::Returned);
    assert_eq!(op.receipt(), Some(Receipt::NotAdmitted));
}

/// A wrong-ID response cannot turn cleanup into Closed even with an independent completion receipt.
/// Response sai ID không biến cleanup thành Closed dù có receipt completion độc lập.
#[tokio::test]
async fn native_n4r2_wrong_reply_keeps_unconfirmed() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let operations = Arc::new(Operations::default());
    let remote_ops = operations.clone();
    let (stop, mut stopped) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(async move {
        let serve = async {
            let (socket, _) = listener.accept().await?;
            let mut reader = BufReader::new(socket);
            let request = frame(&mut reader).await?;
            let id = request["id"].as_u64().unwrap();
            let op = remote_ops.get(id).unwrap();
            op.execute(async {}).await;
            reader
                .get_mut()
                .write_all(
                    format!("{}\n", json!({"jsonrpc":"2.0","id":id+1,"result":{}})).as_bytes(),
                )
                .await?;
            std::future::pending::<io::Result<()>>().await
        };
        tokio::select! {result=serve=>result,_=&mut stopped=>Ok(())}
    });
    let bound = BoundMcpSession {
        address,
        token: String::new(),
        expires: Instant::now() + Duration::from_secs(30),
        catalog_verified: Arc::new(AtomicBool::new(true)),
        stop: Some(stop),
        task: Some(task),
        edits: None,
    };
    let mut client = NativeConnection {
        bound,
        peer: BufReader::new(TcpStream::connect(address).await.unwrap()),
        next_id: 7,
        catalog: vec![],
        pending_reply: None,
        cleanup_uncertain: false,
        revoked: false,
        reply_buffer: vec![],
        operations,
        evidence_session: uuid::Uuid::new_v4().as_u128(),
        invocation: None,
        publication: None,
    };
    assert_eq!(
        client.rpc("tools/call", json!({})).await.unwrap_err(),
        NativeError::Protocol
    );
    assert!(client.invocation.as_ref().unwrap().receipt().is_some());
    assert!(client.close().await.is_err());
    assert!(
        client.close().await.is_err(),
        "idempotent close cannot erase observed framing uncertainty"
    );
}
