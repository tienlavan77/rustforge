//! Native R2 cancellation at the production overlay publication gate.
//! Cancellation native R2 tại gate publication overlay production.

use super::*;

/// Cancel after candidate I/O and before overlay publication through the real MCP dispatcher.
/// Cancel sau I/O candidate và trước publication overlay qua dispatcher MCP thật.
#[tokio::test]
async fn native_n4r2_cancel_before_overlay_publish() {
    let mut f = Fixture::new().await;
    let id = f.project(b"original").await;
    let (mut bridge, control) =
        NativeBridge::create(f.pool.clone(), f.actor, id, Duration::from_secs(30), true)
            .await
            .unwrap();
    let control = control.unwrap();
    let prior_approval = control
        .approve(control.review().await.unwrap(), Duration::from_secs(30))
        .await
        .unwrap();
    let (entered_tx, entered_rx) = oneshot::channel();
    let (_release_tx, release_rx) = oneshot::channel();
    bridge.before_publish((entered_tx, release_rx));
    let receipts = bridge.receipts();
    let (mut provider, server) = scripted(vec![tool_frames(vec![
        (
            "candidate",
            "write_file",
            json!({"path":"sample.md","content":"must never publish"}),
        ),
        (
            "later",
            "write_file",
            json!({"path":"later.md","content":"must not run"}),
        ),
    ])])
    .await;
    let cancel = Cancellation::default();
    let signal = cancel.clone();
    let controller = tokio::spawn(async move {
        entered_rx.await.unwrap();
        signal.cancel();
    });
    let (tx, output) = sink();
    let mut runner = TurnRunner::integrated(bridge);
    let report = runner
        .run(
            &mut provider,
            "stage files",
            tx,
            cancel,
            TurnBudget::default(),
        )
        .await;
    assert_eq!(report.outcome, Outcome::Cancelled);
    assert_eq!(report.cleanup, Cleanup::Closed);
    assert_eq!(report.counters.requests, 1);
    assert_eq!(
        receipts.get(3).unwrap().receipt(),
        Some(crate::modules::mcp::native_operation::Receipt::CooperativelyStopped)
    );
    assert!(control.review().await.is_err());
    assert!(
        control.commit(prior_approval).await.is_err(),
        "revocation also invalidates pre-issued host commit authority"
    );
    assert_eq!(
        f.files.read_file(id, "sample.md").await.unwrap().content,
        b"original"
    );
    assert!(f.files.read_file(id, "later.md").await.is_err());
    controller.await.unwrap();
    assert_eq!(server.await.unwrap().len(), 1);
    assert!(output.await.unwrap().is_empty());
    runner.close().await.unwrap();
    f.cleanup().await;
}
