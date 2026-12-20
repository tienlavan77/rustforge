//! Offline native CLI dispatch through real HTTP/SSE and project-bound MCP, plus terminal failures.
//! Dispatch CLI native offline qua HTTP/SSE thật và MCP bind project, cùng lỗi terminal.

#[path = "../../../../../tests/support/native_collector.rs"]
#[allow(dead_code)]
mod acceptance_collector;

use super::*;
use crate::{
    cli::{
        command::{Cli, CliCommand},
        commands::{
            agent::dispatch,
            agent_native::{self, Binding},
        },
    },
    modules::agent::{
        bridge::tests::Fixture,
        orchestrator::{Cleanup, Counters, Outcome, TurnBudget, TurnReport},
    },
};
use clap::Parser;
use std::{
    pin::Pin,
    task::{Context, Poll},
};
use tokio::io::AsyncWrite;

/// Serve scripted messages using a private loopback override unavailable to production CLI.
/// Phục vụ message định sẵn bằng override loopback private không mở cho CLI production.
pub(super) async fn scripted_provider(
    messages: Vec<Vec<Value>>,
) -> (AnthropicTransport, tokio::task::JoinHandle<Vec<Value>>) {
    scripted_provider_observed(messages, |_| {}).await
}

/// Inspect continuation arrival only in test memory before emitting each response.
/// Xem continuation đến chỉ trong memory test trước phát từng response.
pub(super) async fn scripted_provider_observed(
    messages: Vec<Vec<Value>>,
    mut observe: impl FnMut(usize) + Send + 'static,
) -> (AnthropicTransport, tokio::task::JoinHandle<Vec<Value>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let task = tokio::spawn(async move {
        let mut requests = vec![];
        for (round, frames) in messages.into_iter().enumerate() {
            let (mut peer, _) = timeout(Duration::from_secs(10), listener.accept())
                .await
                .unwrap()
                .unwrap();
            let raw = capture(&mut peer).await;
            super::n6r4::check_headers(&raw);
            observe(round);
            let split = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
            requests.push(serde_json::from_slice(&raw[split..]).unwrap());
            peer.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
            )
            .await
            .unwrap();
            for value in frames {
                peer.write_all(&frame(value, false)).await.unwrap();
            }
        }
        requests
    });
    let (mut transport, _) =
        agent_native::preflight(Some("KEY_SENTINEL"), "claude-sonnet-4-5-20250929", None, 30)
            .unwrap();
    transport.endpoint = reqwest::Url::parse(&format!("http://{address}/v1/messages")).unwrap();
    (transport, task)
}

/// Build one complete tool batch with stable provider IDs and valid stop semantics.
/// Dựng một batch tool hoàn chỉnh với ID provider ổn định và semantics stop hợp lệ.
pub(super) fn calls(items: Vec<(&str, &str, Value)>) -> Vec<Value> {
    let mut frames =
        vec![json!({"type":"message_start","message":{"role":"assistant","content":[]}})];
    for (index, (id, name, arguments)) in items.into_iter().enumerate() {
        frames.push(json!({"type":"content_block_start","index":index,"content_block":{"type":"tool_use","id":id,"name":name,"input":{}}}));
        frames.push(json!({"type":"content_block_delta","index":index,"delta":{"type":"input_json_delta","partial_json":arguments.to_string()}}));
        frames.push(json!({"type":"content_block_stop","index":index}));
    }
    frames.push(json!({"type":"message_delta","delta":{"stop_reason":"tool_use"}}));
    frames.push(json!({"type":"message_stop"}));
    frames
}

/// Parse the production CLI command rather than constructing a fake native handler request.
/// Parse command CLI production thay vì dựng request giả cho handler native.
pub(super) fn command() -> crate::cli::command::AgentCommand {
    let cli = Cli::try_parse_from([
        "forgerust",
        "agent",
        "run",
        "--backend",
        "native-anthropic",
        "--prompt",
        "public fixture",
        "--timeout-secs",
        "30",
    ])
    .unwrap();
    match cli.command.unwrap() {
        CliCommand::Agent { command } => command,
        _ => panic!("wrong CLI command"),
    }
}

/// Verify native configuration without networking and keep total-turn timeout capped.
/// Kiểm tra cấu hình native không networking và giữ cap timeout toàn turn.
#[test]
fn native_n5_preflight_policy() {
    let model = "claude-sonnet-4-5-20250929";
    for key in [None, Some(""), Some("KEY\nSENTINEL"), Some(" KEY_SENTINEL")] {
        assert_eq!(
            agent_native::preflight(key, model, None, 30).unwrap_err(),
            NativeError::Credential
        );
    }
    for endpoint in [
        "http://127.0.0.1:1234/v1/messages",
        "https://proxy.invalid/v1/messages",
        "https://api.anthropic.com/v1/messages?x=1",
    ] {
        assert_eq!(
            agent_native::preflight(Some("fake"), model, Some(endpoint), 30).unwrap_err(),
            NativeError::Config
        );
    }
    assert_eq!(
        agent_native::preflight(Some("fake"), "not-allowlisted", None, 30).unwrap_err(),
        NativeError::Config
    );
    assert_eq!(
        agent_native::preflight(Some("fake"), model, None, 0).unwrap_err(),
        NativeError::Config
    );
    let (_, budget) = agent_native::preflight(Some("fake"), model, None, u64::MAX).unwrap();
    assert_eq!(budget.timeout, TurnBudget::default().timeout);
}

/// Exercise real CLI dispatch, host authorization, indexed reads, ranged reads and staged readback.
/// Kiểm tra dispatch CLI thật, quyền host, đọc index, đọc range và đọc lại staging.
#[tokio::test]
async fn native_n5_cli_dispatch_integrated() {
    let mut f = Fixture::new().await;
    let id = f.project(b"first\nsecond\nthird\n").await;
    let other = f.project(b"OTHER_PROJECT_SENTINEL").await;
    let result = std::panic::AssertUnwindSafe(async {
    let source = b"//! Fixture source.\n//! Source fixture.\n/// Return fixture.\n/// Tra fixture.\npub fn fixture_value() -> u32 { 17 }\n";
    f.index(id, source).await;
    let checksum = crate::modules::files::checksum::calculate(source);
    let messages = vec![
        calls(vec![
            ("search","code_search",json!({"query":"fixture_value","limit":3})),
            ("symbol","code_read",json!({"path":"src/lib.rs","symbol":"fixture_value","expected_sha256":checksum})),
        ]),
        calls(vec![
            ("range","file_read",json!({"path":"sample.md","start_line":2,"end_line":2})),
            ("missing","file_read",json!({"path":"missing.md"})),
        ]),
        calls(vec![("stage","write_file",json!({"path":"sample.md","content":"overlay\ninside-session\n"}))]),
        calls(vec![("overlay","file_read",json!({"path":"sample.md","start_line":2,"end_line":2}))]),
        text_frames(),
    ];
    let (mut provider, server) = scripted_provider(messages).await;
    let mut output = Vec::new();
    let pool = f.pool.clone();
    let actor = f.actor;
    let output_ref = &mut output;
    let mut metadata = Vec::new();
    let (outcome, complete) = crate::modules::agent::observer::observe(dispatch(command(), |prompt, seconds| async move {
        let (_, budget) = agent_native::preflight(Some("fake"), "claude-sonnet-4-5-20250929", None, seconds)?;
        let mut runner = agent_native::bind(pool, Binding {actor, project:id, staged:true}, budget).await?;
        agent_native::run_prepared(&mut runner, &mut provider, &prompt, output_ref, std::future::pending(), budget).await
    }), &mut metadata).await;
    outcome.unwrap();
    assert!(complete);
    let mut evidence = acceptance_collector::pipes(output.as_slice(), metadata.as_slice(), Duration::from_secs(2), || Ok(false)).await.unwrap();
    evidence.exit_success = true; // Successful host run_prepared return; not a subprocess exit claim.
    assert!(!evidence.completed(), "run_prepared alone has no pool shutdown evidence");
    assert!(evidence.events.iter().any(|e| e == "session_closed"));
    assert!(!evidence.cancelled());
    let metadata = String::from_utf8(metadata).unwrap();
    for label in ["request","bridge_call_authorized","bridge_result_correlated","continuation_validated","text_delta","end_turn_validated","session_closed"] {
        assert!(metadata.contains(label),"{label}");
    }
    for secret in ["KEY_SENTINEL","fixture_value","sample.md","inside-session","OTHER_PROJECT_SENTINEL","hi 界😀"] {
        assert!(!metadata.contains(secret),"observer leaked payload");
    }
    assert!(metadata.find("bridge_call_authorized").unwrap() < metadata.find("bridge_result_correlated").unwrap());
    assert!(metadata.find("text_delta").unwrap() < metadata.find("end_turn_validated").unwrap());
    assert!(metadata.find("end_turn_validated").unwrap() < metadata.find("session_closed").unwrap());
    assert_eq!(output, "hi 界😀".as_bytes());
    let requests = timeout(Duration::from_secs(10), server).await.unwrap().unwrap();
    assert_eq!(requests.len(), 5);
    let names: Vec<_> = requests[0]["tools"].as_array().unwrap().iter().map(|v| v["name"].as_str().unwrap()).collect();
    assert_eq!(names.len(), 11);
    assert!(!names.contains(&"edit_commit"));
    assert!(names.contains(&"file_read"));
    assert!(requests[0].get("mcp_servers").is_none());
    let result = |id: &str| requests.iter()
        .flat_map(|r| r["messages"].as_array().unwrap())
        .flat_map(|m| m["content"].as_array().unwrap())
        .find(|b| b["type"] == "tool_result" && b["tool_use_id"] == id).unwrap();
    for name in ["search","symbol","range"] {
        let result = result(name);
        assert_eq!(result["is_error"], false, "{result}");
        assert!(!result["content"].as_str().unwrap().contains("OTHER_PROJECT_SENTINEL"));
    }
    assert!(result("search")["content"].as_str().unwrap().contains("fixture_value"));
    assert!(result("symbol")["content"].as_str().unwrap().contains("pub fn fixture_value"));
    assert!(result("range")["content"].as_str().unwrap().contains("second"));
    assert!(!result("range")["content"].as_str().unwrap().contains("third"));
    assert_eq!(result("missing")["is_error"], true);
    let overlay = result("overlay");
    assert_eq!(overlay["tool_use_id"], "overlay");
    assert_eq!(overlay["is_error"], false);
    assert!(overlay["content"].as_str().unwrap().contains("inside-session"));
    assert_eq!(f.files.read_file(id,"sample.md").await.unwrap().content, b"first\nsecond\nthird\n");
    assert_eq!(f.files.read_file(other,"sample.md").await.unwrap().content, b"OTHER_PROJECT_SENTINEL");
    }).catch_unwind().await;
    f.cleanup().await;
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}

/// Reject unauthorized actors and absent project metadata before a provider can open.
/// Chặn actor không đủ quyền và metadata project thiếu trước khi mở provider.
#[tokio::test]
async fn native_n5_binding_fail_closed() {
    let mut f = Fixture::new().await;
    let id = f.project(b"unchanged").await;
    for binding in [
        Binding {
            actor: 0,
            project: id,
            staged: false,
        },
        Binding {
            actor: f.actor,
            project: u64::MAX,
            staged: false,
        },
    ] {
        assert!(
            agent_native::bind(f.pool.clone(), binding, TurnBudget::default())
                .await
                .is_err()
        );
    }
    let mut runner = agent_native::bind(
        f.pool.clone(),
        Binding {
            actor: f.actor,
            project: id,
            staged: false,
        },
        TurnBudget::default(),
    )
    .await
    .unwrap();
    runner.close().await.unwrap();
    sqlx::query("UPDATE mcp_tools SET status=\'disabled\' WHERE name=\'file_read\'")
        .execute(&f.pool)
        .await
        .unwrap();
    assert!(
        agent_native::bind(
            f.pool.clone(),
            Binding {
                actor: f.actor,
                project: id,
                staged: false
            },
            TurnBudget::default()
        )
        .await
        .is_err()
    );
    let metadata = f
        .files
        .read_file(id, ".forgerust/project.json")
        .await
        .unwrap();
    let checksum = crate::modules::files::checksum::calculate(&metadata.content);
    f.files
        .write_file(
            id,
            ".forgerust/project.json",
            b"{\"id\":0}",
            Some(&checksum),
        )
        .await
        .unwrap();
    assert!(
        agent_native::bind(
            f.pool.clone(),
            Binding {
                actor: f.actor,
                project: id,
                staged: false
            },
            TurnBudget::default()
        )
        .await
        .is_err()
    );
    f.cleanup().await;
}

/// Keep a fake HTTP request open until the owned native transport closes it.
/// Giữ request HTTP giả mở tới khi transport native thuộc owner đóng nó.
async fn held() -> (
    AnthropicTransport,
    oneshot::Receiver<()>,
    tokio::task::JoinHandle<()>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (entered, signal) = oneshot::channel();
    let task = tokio::spawn(async move {
        let (mut peer, _) = listener.accept().await.unwrap();
        let _ = capture(&mut peer).await;
        entered.send(()).unwrap();
        let mut bytes = [0; 64];
        assert_eq!(
            timeout(Duration::from_secs(5), peer.read(&mut bytes))
                .await
                .unwrap()
                .unwrap(),
            0
        );
    });
    (transport(address), signal, task)
}

/// Simulate a disconnected stdout without accepting any bytes.
/// Giả lập stdout ngắt kết nối không nhận byte nào.
struct BrokenOutput;
impl AsyncWrite for BrokenOutput {
    /// Return a deterministic sink error at the new terminal boundary.
    /// Trả lỗi sink xác định tại boundary terminal mới.
    fn poll_write(
        self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        _buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Poll::Ready(Err(std::io::Error::other("OUTPUT_SENTINEL")))
    }
    /// Flush without introducing another failure cause.
    /// Flush không đưa thêm nguyên nhân lỗi khác.
    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }
    /// Shutdown remains harmless and deterministic.
    /// Shutdown vô hại và xác định.
    fn poll_shutdown(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

/// Prove synchronized cancellation, deadline and stdout failure all close the project session.
/// Chứng minh cancel đồng bộ, deadline và lỗi stdout đều đóng session project.
#[tokio::test]
async fn native_n5_terminal_cleanup() {
    let mut f = Fixture::new().await;
    let id = f.project(b"unchanged").await;
    let binding = Binding {
        actor: f.actor,
        project: id,
        staged: true,
    };
    let mut runner = agent_native::bind(f.pool.clone(), binding, TurnBudget::default())
        .await
        .unwrap();
    let (mut provider, signal, server) = held().await;
    let result = agent_native::run_prepared(
        &mut runner,
        &mut provider,
        "fixture",
        &mut Vec::new(),
        async {
            signal.await.unwrap();
        },
        TurnBudget::default(),
    )
    .await;
    assert_eq!(result.unwrap_err().to_string(), "native_cancelled");
    joined(server).await;
    runner.close().await.unwrap();

    let budget = TurnBudget {
        timeout: Duration::from_millis(150),
        ..TurnBudget::default()
    };
    let mut runner = agent_native::bind(f.pool.clone(), binding, budget)
        .await
        .unwrap();
    let (mut provider, _signal, server) = held().await;
    let result = agent_native::run_prepared(
        &mut runner,
        &mut provider,
        "fixture",
        &mut Vec::new(),
        std::future::pending(),
        budget,
    )
    .await;
    assert_eq!(result.unwrap_err().to_string(), "native_timeout");
    joined(server).await;
    runner.close().await.unwrap();

    let mut runner = agent_native::bind(f.pool.clone(), binding, TurnBudget::default())
        .await
        .unwrap();
    let (mut provider, server) = scripted_provider(vec![text_frames()]).await;
    let result = agent_native::run_prepared(
        &mut runner,
        &mut provider,
        "fixture",
        &mut BrokenOutput,
        std::future::pending(),
        TurnBudget::default(),
    )
    .await;
    assert_eq!(
        result.unwrap_err().to_string(),
        "native_output_disconnected"
    );
    timeout(Duration::from_secs(5), server)
        .await
        .unwrap()
        .unwrap();
    runner.close().await.unwrap();
    assert_eq!(
        f.files.read_file(id, "sample.md").await.unwrap().content,
        b"unchanged"
    );
    f.cleanup().await;
}

/// A completed turn with uncertain cleanup is never successful; preserve both error categories.
/// Turn hoàn tất nhưng cleanup không chắc chắn không bao giờ thành công; giữ hai loại lỗi.
#[test]
fn native_n5_unconfirmed_exit() {
    for outcome in [
        Outcome::Completed,
        Outcome::Cancelled,
        Outcome::TimedOut,
        Outcome::Failed(NativeError::Provider),
    ] {
        let report = TurnReport {
            outcome,
            cleanup: Cleanup::Unconfirmed,
            counters: Counters::default(),
        };
        let error = agent_native::finish(&report, false, false)
            .unwrap_err()
            .to_string();
        assert!(error.contains("native_cleanup_unconfirmed"));
        if outcome == Outcome::Failed(NativeError::Provider) {
            assert!(error.contains("native_provider_failed"));
        }
    }
}

/// Reject model-controlled project scope terminally without reading either project's data.
/// Chặn scope project do model điều khiển ở terminal, không đọc dữ liệu hai project.
#[tokio::test]
async fn native_n5_cross_project_scope_rejected() {
    let mut f = Fixture::new().await;
    let id = f.project(b"unchanged").await;
    let other = f.project(b"other-private").await;
    let result = std::panic::AssertUnwindSafe(async {
        let budget = TurnBudget::default();
        let mut runner = agent_native::bind(
            f.pool.clone(),
            Binding {
                actor: f.actor,
                project: id,
                staged: true,
            },
            budget,
        )
        .await
        .unwrap();
        let (mut provider, server) = scripted_provider(vec![calls(vec![(
            "override",
            "file_read",
            json!({"path":"sample.md","project_id":other}),
        )])])
        .await;
        let mut output = Vec::new();
        let result = agent_native::run_prepared(
            &mut runner,
            &mut provider,
            "fixture",
            &mut output,
            std::future::pending(),
            budget,
        )
        .await;
        assert_eq!(result.unwrap_err().to_string(), "native_permission_denied");
        assert!(output.is_empty());
        runner.close().await.unwrap();
        assert_eq!(
            timeout(Duration::from_secs(5), server)
                .await
                .unwrap()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            f.files.read_file(id, "sample.md").await.unwrap().content,
            b"unchanged"
        );
        assert_eq!(
            f.files.read_file(other, "sample.md").await.unwrap().content,
            b"other-private"
        );
    })
    .catch_unwind()
    .await;
    f.cleanup().await;
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}

/// A checked-out connection cannot make CLI shutdown wait indefinitely or erase its primary error.
/// Connection đang checkout không thể khiến shutdown CLI chờ vô hạn hoặc xóa lỗi chính.
#[tokio::test]
async fn native_n5_pool_cleanup_budget() {
    let f = Fixture::new().await;
    for primary in [None, Some("native_cancelled")] {
        let pool = sqlx::mysql::MySqlPoolOptions::new()
            .max_connections(1)
            .connect_with((*f.pool.connect_options()).clone())
            .await
            .unwrap();
        let held = pool.acquire().await.unwrap();
        let result = primary.map_or(Ok(()), |error| {
            Err(Box::<dyn std::error::Error>::from(error))
        });
        let error = timeout(
            Duration::from_secs(2),
            agent_native::close_pool(pool.clone(), result, Duration::from_millis(10)),
        )
        .await
        .unwrap()
        .unwrap_err()
        .to_string();
        assert!(error.contains("native_cleanup_unconfirmed"));
        if let Some(primary) = primary {
            assert!(error.contains(primary));
        }
        drop(held);
        timeout(Duration::from_secs(2), pool.close()).await.unwrap();
    }
    f.cleanup().await;
}

/// Signal an owned native child only after a real decoded delta while loopback stream stays pending.
/// Chỉ signal child native sở hữu sau delta giải mã thật khi stream loopback còn pending.
#[tokio::test]
async fn native_n6_runtime_child_sigint() {
    if std::env::var("FORGERUST_N6_OFFLINE_CHILD").as_deref() == Ok("1") {
        let mut f = Fixture::new().await;
        let id = f.project(b"unchanged").await;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut peer, _) = listener.accept().await.unwrap();
            capture(&mut peer).await;
            peer.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
            )
            .await
            .unwrap();
            for value in text_frames().into_iter().take(4) {
                peer.write_all(&frame(value, false)).await.unwrap();
            }
            let mut byte = [0];
            assert_eq!(
                timeout(Duration::from_secs(15), peer.read(&mut byte))
                    .await
                    .unwrap()
                    .unwrap(),
                0
            );
        });
        let mut provider = transport(address); // cfg(test)-private loopback URL, never production configuration.
        let mut runner = agent_native::bind(
            f.pool.clone(),
            Binding {
                actor: f.actor,
                project: id,
                staged: false,
            },
            TurnBudget::default(),
        )
        .await
        .unwrap();
        let (result, complete) = crate::modules::agent::observer::observe(
            async {
                let result = agent_native::run_prepared(
                    &mut runner,
                    &mut provider,
                    "synthetic",
                    &mut tokio::io::stdout(),
                    async {
                        tokio::signal::ctrl_c().await.unwrap();
                    },
                    TurnBudget {
                        timeout: Duration::from_secs(10),
                        ..TurnBudget::default()
                    },
                )
                .await;
                runner.close().await.unwrap();
                server.await.unwrap();
                assert_eq!(
                    f.files.read_file(id, "sample.md").await.unwrap().content,
                    b"unchanged"
                );
                drop(runner);
                f.cleanup().await;
                crate::modules::agent::observer::emit(
                    crate::modules::agent::observer::Event::PoolClosed,
                );
                result
            },
            &mut tokio::io::stderr(),
        )
        .await;
        assert!(complete);
        assert_eq!(result.unwrap_err().to_string(), "native_cancelled");
        // Explicit nonzero child outcome after all fixture/session/server cleanup completed.
        // Outcome child khác zero tường minh sau khi cleanup fixture/session/server đã hoàn tất.
        std::process::exit(1);
    }
    let mut command = tokio::process::Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--exact",
            "modules::agent::anthropic::tests::n5::native_n6_runtime_child_sigint",
            "--nocapture",
        ])
        .env("FORGERUST_N6_OFFLINE_CHILD", "1")
        .env_remove("ANTHROPIC_API_KEY")
        .env_remove("FORGERUST_NATIVE_CONFIG_FILE")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    let mut child = command.spawn().unwrap();
    let evidence = acceptance_collector::child(&mut child, true, Duration::from_secs(25))
        .await
        .unwrap();
    assert!(evidence.cancelled(), "{evidence:?}");
    assert!(!evidence.completed());
}
