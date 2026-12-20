//! Offline N4 runtime acceptance with real HTTP/SSE and project-bound production MCP.
//! Nghiệm thu runtime N4 offline với HTTP/SSE thật và MCP production bind project.

mod r2;
use super::*;
use crate::modules::agent::{
    bridge::{NativeBridge, tests::Fixture},
    orchestrator::{Cleanup, Outcome, TurnBudget, TurnRunner},
};
use tokio::sync::mpsc;

/// Serve finite fake messages and capture each outbound continuation for assertions.
/// Phục vụ message giả hữu hạn và chụp từng continuation gửi ra để assert.
async fn scripted(
    messages: Vec<Vec<Value>>,
) -> (AnthropicTransport, tokio::task::JoinHandle<Vec<Value>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let task = tokio::spawn(async move {
        let mut captured = vec![];
        for frames in messages {
            let (mut peer, _) = timeout(Duration::from_secs(10), listener.accept())
                .await
                .unwrap()
                .unwrap();
            let raw = capture(&mut peer).await;
            let split = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
            captured.push(serde_json::from_slice(&raw[split..]).unwrap());
            peer.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
            )
            .await
            .unwrap();
            for v in frames {
                peer.write_all(&frame(v, false)).await.unwrap();
            }
        }
        captured
    });
    (transport(address), task)
}
/// Build a complete tool message preserving provider ID and block ordering.
/// Tạo message tool hoàn chỉnh giữ ID provider và thứ tự block.
fn tool_frames(calls: Vec<(&str, &str, Value)>) -> Vec<Value> {
    let mut frames =
        vec![json!({"type":"message_start","message":{"role":"assistant","content":[]}})];
    for (index, (id, name, args)) in calls.into_iter().enumerate() {
        frames.push(json!({"type":"content_block_start","index":index,"content_block":{"type":"tool_use","id":id,"name":name,"input":{}}}));
        frames.push(json!({"type":"content_block_delta","index":index,"delta":{"type":"input_json_delta","partial_json":args.to_string()}}));
        frames.push(json!({"type":"content_block_stop","index":index}));
    }
    frames.push(json!({"type":"message_delta","delta":{"stop_reason":"tool_use"}}));
    frames.push(json!({"type":"message_stop"}));
    frames
}
/// Collect bounded text while preserving output order and exerting channel backpressure.
/// Thu text bounded giữ thứ tự output và tạo backpressure qua channel.
fn sink() -> (mpsc::Sender<String>, tokio::task::JoinHandle<Vec<String>>) {
    let (sender, mut receiver) = mpsc::channel(1);
    let task = tokio::spawn(async move {
        let mut text = vec![];
        while let Some(value) = receiver.recv().await {
            text.push(value);
        }
        text
    });
    (sender, task)
}
/// Verify output order, valid completion and rejection of truncated or unsupported messages.
/// Kiểm tra thứ tự output, completion hợp lệ và từ chối message cụt hoặc không hỗ trợ.
#[tokio::test]
async fn native_n4_text_terminal_and_partial_failure() {
    let mut bad = text_frames();
    bad.pop();
    let mut unsupported = text_frames();
    unsupported[5] = json!({"type":"message_delta","delta":{"stop_reason":"max_tokens"}});
    for (frames, expected) in [
        (text_frames(), Outcome::Completed),
        (bad, Outcome::Failed(NativeError::Protocol)),
        (unsupported, Outcome::Failed(NativeError::Protocol)),
    ] {
        let (mut provider, server) = scripted(vec![frames]).await;
        let mut runner = TurnRunner::text_only().unwrap();
        let (tx, output) = sink();
        let report = runner
            .run(
                &mut provider,
                "host prompt",
                tx,
                Cancellation::default(),
                TurnBudget::default(),
            )
            .await;
        assert_eq!(report.outcome, expected);
        assert_eq!(output.await.unwrap(), vec!["hi 界😀"]);
        assert_eq!(server.await.unwrap().len(), 1);
        assert_eq!(report.counters.requests, 1);
        if expected == Outcome::Completed {
            assert_eq!(report.cleanup, Cleanup::RetainedForHost);
        } else {
            assert_eq!(report.cleanup, Cleanup::Closed);
        }
    }
}
/// Reject tool use in direct-text sessions without attempting any MCP session.
/// Từ chối tool use trong phiên direct-text mà không thử mở phiên MCP.
#[tokio::test]
async fn native_n4_text_forbids_discovery_and_tools() {
    let (mut provider, server) = scripted(vec![tool_frames(vec![(
        "denied",
        "file_read",
        json!({"path":"x"}),
    )])])
    .await;
    let (tx, output) = sink();
    let mut runner = TurnRunner::text_only().unwrap();
    let report = runner
        .run(
            &mut provider,
            "text only",
            tx,
            Cancellation::default(),
            TurnBudget::default(),
        )
        .await;
    assert!(matches!(report.outcome, Outcome::Failed(_)));
    assert!(output.await.unwrap().is_empty());
    assert_eq!(server.await.unwrap()[0]["tools"], json!([]));
}
/// Drive three HTTP requests and two real MCP batches, retaining staging for host review.
/// Điều khiển ba HTTP request và hai batch MCP thật, giữ staging cho host review.
#[tokio::test]
async fn native_n4_multiround_staged_runtime() {
    let mut f = Fixture::new().await;
    let id = f.project(b"original").await;
    let (bridge, control) =
        NativeBridge::create(f.pool.clone(), f.actor, id, Duration::from_secs(30), true)
            .await
            .unwrap();
    let control = control.unwrap();
    let messages = vec![
        tool_frames(vec![(
            "stage",
            "write_file",
            json!({"path":"sample.md","content":"overlay from runner"}),
        )]),
        tool_frames(vec![
            ("read", "file_read", json!({"path":"sample.md"})),
            ("diff", "edit_diff", json!({})),
        ]),
        text_frames(),
    ];
    let (mut provider, server) = scripted(messages).await;
    let (tx, output) = sink();
    let mut runner = TurnRunner::integrated(bridge);
    let report = runner
        .run(
            &mut provider,
            "stage then read",
            tx,
            Cancellation::default(),
            TurnBudget::default(),
        )
        .await;
    assert_eq!(report.outcome, Outcome::Completed);
    assert_eq!(report.cleanup, Cleanup::RetainedForHost);
    assert_eq!(report.counters.requests, 3);
    assert_eq!(report.counters.invocations, 3);
    assert_eq!(output.await.unwrap(), vec!["hi 界😀"]);
    let requests = server.await.unwrap();
    assert_eq!(requests.len(), 3);
    assert_eq!(requests[1]["messages"][1]["content"][0]["id"], "stage");
    assert_eq!(
        requests[1]["messages"][2]["content"][0]["tool_use_id"],
        "stage"
    );
    assert_eq!(requests[2]["messages"][3]["content"][0]["id"], "read");
    let results = requests[2]["messages"][4]["content"].as_array().unwrap();
    assert_eq!(results[0]["tool_use_id"], "read");
    assert_eq!(results[1]["tool_use_id"], "diff");
    let read: Value = serde_json::from_str(results[0]["content"].as_str().unwrap()).unwrap();
    assert_eq!(read["structuredContent"]["content"], "overlay from runner");
    assert_eq!(read["structuredContent"]["source"], "staged");
    assert_eq!(
        f.files.read_file(id, "sample.md").await.unwrap().content,
        b"original"
    );
    assert!(
        control
            .review()
            .await
            .unwrap()
            .diff()
            .to_string()
            .contains("overlay from runner")
    );
    runner.close().await.unwrap();
    assert!(control.review().await.is_err());
    f.cleanup().await;
}
/// Quotas and incomplete tool terminals stop before mutation or continuation.
/// Quota và terminal tool chưa hoàn chỉnh dừng trước mutation hoặc continuation.
#[tokio::test]
async fn native_n4_limits_prevent_unbudgeted_dispatch() {
    let mut f = Fixture::new().await;
    let id = f.project(b"original").await;
    for mode in ["requests", "invocations", "history", "results", "truncated"] {
        let (bridge, control) =
            NativeBridge::create(f.pool.clone(), f.actor, id, Duration::from_secs(30), true)
                .await
                .unwrap();
        let mut frames = tool_frames(vec![(
            "stage",
            "write_file",
            json!({"path":"sample.md","content":"must not run"}),
        )]);
        let mut budget = TurnBudget::default();
        match mode {
            "requests" => budget.requests = 1,
            "invocations" => budget.invocations = 0,
            "history" => budget.history_bytes = 100000,
            "results" => budget.result_bytes = 1,
            _ => {
                frames.pop();
            }
        }
        let (mut provider, server) = scripted(vec![frames]).await;
        let (tx, output) = sink();
        let mut runner = TurnRunner::integrated(bridge);
        let report = runner
            .run(&mut provider, "mutate", tx, Cancellation::default(), budget)
            .await;
        assert_eq!(
            report.outcome,
            Outcome::Failed(if mode == "truncated" {
                NativeError::Protocol
            } else {
                NativeError::Limit
            }),
            "{mode}"
        );
        assert_eq!(report.cleanup, Cleanup::Closed);
        assert!(control.unwrap().review().await.is_err());
        assert_eq!(server.await.unwrap().len(), 1);
        assert!(output.await.unwrap().is_empty());
        assert_eq!(
            f.files.read_file(id, "sample.md").await.unwrap().content,
            b"original"
        );
    }
    f.cleanup().await;
}
/// Bound event/output/history counters across the turn and fail output disconnect explicitly.
/// Bound counter event/output/history qua turn và fail tường minh khi output ngắt.
#[tokio::test]
async fn native_n4_limits_text_output_and_preflight() {
    for mode in [
        "output",
        "events",
        "bytes",
        "history",
        "requests",
        "disconnect",
        "cancel",
    ] {
        let mut budget = TurnBudget::default();
        let cancel = Cancellation::default();
        match mode {
            "output" => budget.output_bytes = 1,
            "events" => budget.events = 0,
            "bytes" => budget.event_bytes = 1,
            "history" => budget.history_bytes = 1,
            "requests" => budget.requests = 0,
            "cancel" => cancel.cancel(),
            _ => {}
        }
        let mut runner = TurnRunner::text_only().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        // Preflight cases must not open a provider connection.
        // Case preflight không được mở connection provider.
        if ["history", "requests", "disconnect", "cancel"].contains(&mode) {
            let mut provider = transport(address);
            let (tx, rx) = mpsc::channel(1);
            if mode == "disconnect" {
                drop(rx);
            }
            let report = runner
                .run(&mut provider, "prompt", tx, cancel, budget)
                .await;
            assert_eq!(
                report.outcome,
                match mode {
                    "disconnect" => Outcome::OutputDisconnected,
                    "cancel" => Outcome::Cancelled,
                    _ => Outcome::Failed(NativeError::Limit),
                }
            );
            assert!(listener.accept().now_or_never().is_none());
        } else {
            drop(listener);
            let (mut provider, server) = scripted(vec![text_frames()]).await;
            let (tx, output) = sink();
            let report = runner
                .run(&mut provider, "prompt", tx, cancel, budget)
                .await;
            assert_eq!(report.outcome, Outcome::Failed(NativeError::Limit));
            assert!(output.await.unwrap().is_empty());
            server.await.unwrap();
        }
    }
}
/// Use barriers to cancel header/body waits or disconnect a blocked bounded output sink.
/// Dùng barrier để cancel lúc chờ header/body hoặc ngắt sink output bounded đang block.
#[tokio::test]
async fn native_n4_cancel_http_and_output() {
    for mode in ["headers", "body", "output", "deadline", "disconnect"] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (entered_tx, entered_rx) = oneshot::channel();
        let (closed_tx, closed_rx) = oneshot::channel();
        let server = tokio::spawn(async move {
            let (mut peer, _) = listener.accept().await.unwrap();
            capture(&mut peer).await;
            if mode != "headers" {
                peer.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n").await.unwrap();
                if mode == "output" {
                    for v in text_frames().into_iter().take(4) {
                        peer.write_all(&frame(v, false)).await.unwrap();
                    }
                }
            }
            entered_tx.send(()).unwrap();
            let mut byte = [0];
            let eof = timeout(Duration::from_secs(5), peer.read(&mut byte))
                .await
                .unwrap()
                .unwrap();
            assert_eq!(eof, 0);
            closed_tx.send(()).unwrap();
        });
        let (tx, rx) = mpsc::channel(1);
        if mode == "output" {
            tx.send("full".into()).await.unwrap();
        }
        let cancel = Cancellation::default();
        let signal = cancel.clone();
        let control = tokio::spawn(async move {
            entered_rx.await.unwrap();
            if mode == "disconnect" {
                drop(rx);
            } else if mode != "deadline" {
                signal.cancel();
            } else {
                closed_rx.await.unwrap();
                drop(rx);
                return;
            }
            closed_rx.await.unwrap();
        });
        let mut provider = transport(address);
        let mut runner = TurnRunner::text_only().unwrap();
        let budget = TurnBudget {
            timeout: if mode == "deadline" {
                Duration::from_millis(300)
            } else {
                Duration::from_secs(5)
            },
            ..TurnBudget::default()
        };
        let report = runner
            .run(&mut provider, "prompt", tx, cancel, budget)
            .await;
        assert_eq!(
            report.outcome,
            match mode {
                "disconnect" => Outcome::OutputDisconnected,
                "deadline" => Outcome::TimedOut,
                _ => Outcome::Cancelled,
            },
            "{mode}"
        );
        assert_eq!(report.cleanup, Cleanup::Closed);
        control.await.unwrap();
        server.await.unwrap();
    }
}

/// Cancel between completed batch operations; the second mutation must never execute.
/// Cancel giữa các operation batch đã hoàn thành; mutation thứ hai không được chạy.
#[tokio::test]
async fn native_n4_cancel_between_batch_operations() {
    let mut f = Fixture::new().await;
    let id = f.project(b"original").await;
    let (mut bridge, control) =
        NativeBridge::create(f.pool.clone(), f.actor, id, Duration::from_secs(30), true)
            .await
            .unwrap();
    let (entered_tx, entered_rx) = oneshot::channel();
    let (_release_tx, release_rx) = oneshot::channel();
    bridge.after_call = Some((entered_tx, release_rx));
    let (mut provider, server) = scripted(vec![tool_frames(vec![
        ("read", "file_read", json!({"path":"sample.md"})),
        (
            "must-not-run",
            "write_file",
            json!({"path":"sample.md","content":"forbidden"}),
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
            "read then write",
            tx,
            cancel,
            TurnBudget::default(),
        )
        .await;
    assert_eq!(report.outcome, Outcome::Cancelled);
    assert_eq!(report.cleanup, Cleanup::Closed);
    assert_eq!(report.counters.requests, 1);
    controller.await.unwrap();
    server.await.unwrap();
    assert!(output.await.unwrap().is_empty());
    assert!(control.unwrap().review().await.is_err());
    assert_eq!(
        f.files.read_file(id, "sample.md").await.unwrap().content,
        b"original"
    );
    f.cleanup().await;
}
/// Observe a real MCP FileService database query blocked on an owned disposable table lock.
/// Quan sát query database FileService MCP thật bị chặn bởi table lock disposable sở hữu riêng.
async fn blocked_project_query(pool: &sqlx::MySqlPool) {
    timeout(Duration::from_secs(5),async{
        loop{
            let count:i64=sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.PROCESSLIST WHERE DB=DATABASE() AND STATE LIKE '%lock%' AND INFO LIKE '%projects%'")
                .fetch_one(pool).await.unwrap();
            if count>0 {break;}tokio::task::yield_now().await;
        }
    }).await.expect("production FileService query must have entered MariaDB");
}
/// Cancel only after production MCP work starts; drain joins when released, otherwise report uncertainty.
/// Chỉ cancel sau khi MCP production bắt đầu; drain join khi nhả lock, nếu không báo chưa xác nhận.
#[tokio::test]
async fn native_n4_cancel_inflight_mcp_cleanup() {
    let mut f = Fixture::new().await;
    let id = f.project(b"original").await;
    for release_before_cleanup in [true, false] {
        let (bridge, control) =
            NativeBridge::create(f.pool.clone(), f.actor, id, Duration::from_secs(30), true)
                .await
                .unwrap();
        let control = control.unwrap();
        let receipts = bridge.receipts();
        let mut lock = f.pool.acquire().await.unwrap();
        sqlx::query("LOCK TABLES projects WRITE")
            .execute(&mut *lock)
            .await
            .unwrap();
        let (mut provider, server) = scripted(vec![tool_frames(vec![
            ("read", "file_read", json!({"path":"sample.md"})),
            (
                "must-not-run",
                "write_file",
                json!({"path":"sample.md","content":"forbidden"}),
            ),
        ])])
        .await;
        let cancel = Cancellation::default();
        let signal = cancel.clone();
        let pool = f.pool.clone();
        let (release_tx, release_rx) = oneshot::channel();
        let controller = tokio::spawn(async move {
            blocked_project_query(&pool).await;
            signal.cancel();
            if !release_before_cleanup {
                release_rx.await.unwrap();
            }
            // The observed read may finish; this is a join, not rollback or retry.
            // Read đã quan sát có thể hoàn thành; đây là join, không rollback hoặc retry.
            sqlx::query("UNLOCK TABLES")
                .execute(&mut *lock)
                .await
                .unwrap();
        });
        let (tx, output) = sink();
        let mut runner = TurnRunner::integrated(bridge);
        let report = runner
            .run(
                &mut provider,
                "read then write",
                tx,
                cancel,
                TurnBudget::default(),
            )
            .await;
        assert_eq!(report.outcome, Outcome::Cancelled);
        let receipt = receipts.get(3).unwrap().receipt();
        if release_before_cleanup {
            assert_eq!(report.cleanup, Cleanup::Closed);
            assert!(receipt.is_some(), "Closed requires operation receipt");
        } else {
            // MariaDB statement timeout may quiesce the lock wait inside the budget.
            // MariaDB statement timeout có thể làm lock wait quiescent trong budget.
            assert!(matches!(
                report.cleanup,
                Cleanup::Closed | Cleanup::Unconfirmed
            ));
            if report.cleanup == Cleanup::Closed {
                assert!(receipt.is_some());
            } else {
                assert!(receipt.is_none());
            }
            release_tx.send(()).unwrap();
        }
        controller.await.unwrap();
        // Keep ownership after timeout and explicitly join once the DB lock is released.
        // Giữ ownership sau timeout và join tường minh khi lock DB được nhả.
        if !release_before_cleanup {
            let _ = runner.close().await;
        }
        server.await.unwrap();
        assert!(output.await.unwrap().is_empty());
        assert!(control.review().await.is_err());
        assert_eq!(
            f.files.read_file(id, "sample.md").await.unwrap().content,
            b"original"
        );
        assert_eq!(report.counters.requests, 1);
    }
    f.cleanup().await;
}
/// Enforce request budgets across continuations and preserve finite redacted tool-error results.
/// Bắt budget request qua continuation và giữ result lỗi tool hữu hạn đã redact.
#[tokio::test]
async fn native_n4_limits_across_continuations() {
    let mut f = Fixture::new().await;
    let id = f.project(b"original").await;
    let (bridge, control) =
        NativeBridge::create(f.pool.clone(), f.actor, id, Duration::from_secs(30), true)
            .await
            .unwrap();
    let (mut provider, server) = scripted(vec![
        tool_frames(vec![(
            "missing",
            "file_read",
            json!({"path":"does-not-exist-private"}),
        )]),
        tool_frames(vec![(
            "stage",
            "write_file",
            json!({"path":"sample.md","content":"must not run"}),
        )]),
    ])
    .await;
    let (tx, output) = sink();
    let mut runner = TurnRunner::integrated(bridge);
    let budget = TurnBudget {
        requests: 2,
        ..TurnBudget::default()
    };
    let report = runner
        .run(
            &mut provider,
            "try then stop",
            tx,
            Cancellation::default(),
            budget,
        )
        .await;
    assert_eq!(report.outcome, Outcome::Failed(NativeError::Limit));
    assert_eq!(report.counters.requests, 2);
    assert_eq!(report.cleanup, Cleanup::Closed);
    assert!(control.unwrap().review().await.is_err());
    let captured = server.await.unwrap();
    let result = &captured[1]["messages"][2]["content"][0];
    assert_eq!(result["is_error"], true);
    assert_eq!(result["content"], "native_tool_failed");
    assert!(!captured[1].to_string().contains("password"));
    assert!(output.await.unwrap().is_empty());
    assert_eq!(
        f.files.read_file(id, "sample.md").await.unwrap().content,
        b"original"
    );
    f.cleanup().await;
}

/// Dropping the host run future revokes existing staging while the runner retains join ownership.
/// Drop future run của host thu hồi staging hiện có trong khi runner giữ quyền sở hữu join.
#[tokio::test]
async fn native_n4_cancel_dropped_host_future() {
    let mut f = Fixture::new().await;
    let id = f.project(b"original").await;
    let (mut bridge, control) =
        NativeBridge::create(f.pool.clone(), f.actor, id, Duration::from_secs(30), true)
            .await
            .unwrap();
    let control = control.unwrap();
    crate::modules::agent::bridge::tests::call(
        &mut bridge,
        ReadTool::WriteFile,
        json!({"path":"sample.md","content":"unapproved before drop"}),
    )
    .await;
    assert!(
        control
            .review()
            .await
            .unwrap()
            .diff()
            .to_string()
            .contains("unapproved before drop")
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (entered_tx, mut entered_rx) = oneshot::channel();
    let server = tokio::spawn(async move {
        let (mut peer, _) = listener.accept().await.unwrap();
        capture(&mut peer).await;
        entered_tx.send(()).unwrap();
        let mut byte = [0];
        assert_eq!(
            timeout(Duration::from_secs(3), peer.read(&mut byte))
                .await
                .unwrap()
                .unwrap(),
            0
        );
    });
    let mut provider = transport(address);
    let mut runner = TurnRunner::integrated(bridge);
    let (tx, output) = sink();
    {
        let run = runner.run(
            &mut provider,
            "wait",
            tx,
            Cancellation::default(),
            TurnBudget::default(),
        );
        tokio::pin!(run);
        tokio::select! {biased;
            _=&mut entered_rx=>{},
            result=&mut run=>panic!("run must be pending: {result:?}"),
        }
    }
    assert!(control.review().await.is_err());
    runner.close().await.unwrap();
    assert_eq!(
        f.files.read_file(id, "sample.md").await.unwrap().content,
        b"original"
    );
    assert!(output.await.unwrap().is_empty());
    server.await.unwrap();
    f.cleanup().await;
}
