//! Native CLI executable test-artifact A/B/C through private provider DI and production MCP.
//! A/B/C artifact thực thi test CLI native qua DI provider private và MCP production.

use super::n5::{calls, scripted_provider_observed};
use super::*;
use crate::{
    cli::{
        command::{Cli, CliCommand},
        commands::agent_native::{Binding, TEST_PROVIDER, TestProvider},
    },
    modules::agent::bridge::tests::Fixture,
};
use clap::Parser;
#[path = "../../../../../tests/support/native_collector.rs"]
#[allow(dead_code)]
mod collector;
#[path = "../../../../../tests/support/native_semantic.rs"]
#[allow(dead_code)]
mod semantic;

/// Execute the exact production CLI parser/dispatch/handler within a test-only executable child.
/// Chạy đúng parser/dispatch/handler CLI production trong child executable chỉ dành cho test.
async fn child_case(case: &str, dedicated: bool) -> bool {
    let wrong_range = case == "A:wrong_range";
    let case = if wrong_range { "A" } else { case };
    let mut f = Fixture::new().await;
    let project = f
        .project(if case == "A" {
            b"first\nORIGINAL\n".as_slice()
        } else {
            b"first\nORIGINAL\nthird\n".as_slice()
        })
        .await;
    let result=std::panic::AssertUnwindSafe(async {
        let mut answer=text_frames();
        answer[3]=json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":if case=="A" {"synthetic_sum returns the sum of its two input values."} else {"Staged marker is visible only in overlay."}}});
        let source=b"//! Synthetic sum.\n//! Cong tong hop.\n/// Sum values.\n/// Cong gia tri.\npub fn synthetic_sum(a:i32,b:i32)->i32 { a+b }\n";
        f.index(project,source).await;
        let checksum=crate::modules::files::checksum::calculate(source);
        let baseline=f.files.read_file(project,"sample.md").await.unwrap();
        let staged=case=="B";
        let entry_receipt = std::sync::Arc::new(std::sync::Mutex::new(None::<(bool, crate::modules::mcp::agent_edits::EntryReceipt)>));
        let (provider,server)=if case=="C" {
            let listener=TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address=listener.local_addr().unwrap();
            let server=tokio::spawn(async move {
                let mut requests=vec![];
                for (round,frames) in [calls(vec![("range","file_read",json!({"path":"sample.md","start_line":2,"end_line":2}))]),text_frames()].into_iter().enumerate() {
                    let (mut peer,_)=listener.accept().await.unwrap();
                    let raw=capture(&mut peer).await;
                    check_headers(&raw);
                    let split=raw.windows(4).position(|w|w==b"\r\n\r\n").unwrap()+4;
                    requests.push(serde_json::from_slice(&raw[split..]).unwrap());
                    peer.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n").await.unwrap();
                    for frame_value in frames.into_iter().take(if round==1 {4} else {usize::MAX}) {
                        peer.write_all(&frame(frame_value,false)).await.unwrap();
                    }
                    if round==1 {
                        let mut byte=[0];
                        assert_eq!(timeout(Duration::from_secs(10),peer.read(&mut byte)).await.unwrap().unwrap(),0);
                    }
                }
                requests
            });
            (transport(address),server)
        } else {
            let frames=if case=="A" {
                vec![
                    calls(vec![("search","code_search",json!({"query":"synthetic_sum","limit":2}))]),
                    calls(vec![("symbol","code_read",json!({"path":"src/lib.rs","symbol":"synthetic_sum","expected_sha256":checksum}))]),
                    calls(vec![("range","file_read",json!({"path":"sample.md","start_line":2,"end_line":2}))]),
                    answer.clone(),
                ]
            } else {
                vec![
                    calls(vec![("stage","edit_file",json!({"path":"sample.md","old_string":"ORIGINAL","new_string":"STAGED"}))]),
                    calls(vec![("overlay","file_read",json!({"path":"sample.md","start_line":2,"end_line":2}))]),
                    answer.clone(),
                ]
            };
            let before_receipt = entry_receipt.clone();
            scripted_provider_observed(frames, move |round| {
                if staged && round == 2 {
                    let observed = before_receipt.lock().unwrap();
                    let (present, receipt) = observed.as_ref().unwrap();
                    assert!(*present);
                    assert_eq!(receipt.after_close(), crate::modules::mcp::agent_edits::EntryObservation::SessionGone);
                }
            }).await
        };
        let endpoint=provider.test_address();
        drop(provider);
        let pool=sqlx::mysql::MySqlPoolOptions::new().max_connections(3)
            .connect_with((*f.pool.connect_options()).clone()).await.unwrap();
        let seam=TestProvider {endpoint,binding:Binding {actor:f.actor,project,staged},pool};
        let cli=if dedicated { Cli::parse() } else { Cli::try_parse_from(["forgerust","agent","run","--backend","native-anthropic","--prompt","synthetic fixture only","--timeout-secs","15"]).unwrap() };
        let command=match cli.command.unwrap(){CliCommand::Agent {command}=>command,_=>panic!("route")};
        let result = if case == "A" {
            let contract = crate::ReadContract {
                actor: f.actor, project, symbol: "synthetic_sum".into(), code_path: "src/lib.rs".into(),
                code_sha256: checksum.clone(), file_path: "sample.md".into(),
                file_sha256: crate::modules::files::checksum::calculate(&baseline.content),
                start: 2, end: if wrong_range {3} else {2},
                explanation: "synthetic_sum returns the sum of its two input values.".into(),
            };
            let verdict = TEST_PROVIDER.scope(seam, crate::verify_native(contract, "synthetic fixture only".into(), 15)).await;
            assert_eq!(verdict, if wrong_range { crate::ReadVerdict::RangeMismatch } else { crate::ReadVerdict::Pass });
            Ok(())
        } else if staged {
            use crate::modules::agent::acceptance::staged_evidence::{StageContract, verify};
            let contract = StageContract {
                actor: f.actor, project, path: "sample.md".into(),
                baseline_sha: crate::modules::files::checksum::calculate(&baseline.content),
                staged_sha: crate::modules::files::checksum::calculate(b"first\nSTAGED\nthird\n"),
                staged_line: "STAGED\n".into(), start: 2, end: 2,
            };
            let pass = verify(contract, f.files.clone(), async {
                crate::modules::mcp::agent_session::native::TEST_ENTRY_RECEIPT.scope(
                    entry_receipt.clone(),
                    TEST_PROVIDER.scope(seam, crate::cli::commands::agent::execute(command))
                ).await.is_ok()
            }).await;
            assert!(pass, "production B proof must validate its own receipt without a test observation hook");
            Ok(())
        } else {
            TEST_PROVIDER.scope(seam,crate::cli::commands::agent::execute(command)).await
        };
        if staged {
            let observed = entry_receipt.lock().unwrap();
            assert_eq!(observed.as_ref().unwrap().1.after_close(), crate::modules::mcp::agent_edits::EntryObservation::Absent);
        }
        if case=="C" {assert_eq!(result.unwrap_err().to_string(),"native_cancelled");}
        else {assert!(result.is_ok(),"CLI flow failed");}
        let requests=timeout(Duration::from_secs(5),server).await.unwrap().unwrap();
        assert_eq!(requests.len(),match case {"A"=>4,"B"=>3,_=>2});
        let names:Vec<_>=requests[0]["tools"].as_array().unwrap().iter().map(|t|t["name"].as_str().unwrap()).collect();
        assert!(!names.contains(&"edit_commit"));
        assert_eq!(names.len(),if staged {11}else{4});
        // Every result must match the preceding tool_use ID in the actual continuation.
        // Mọi result phải khớp tool_use ID trước đó trong continuation thực tế.
        for request in requests.iter().skip(1) {
            let messages=request["messages"].as_array().unwrap();
            let assistant=&messages[messages.len()-2]["content"][0];
            let result=&messages[messages.len()-1]["content"][0];
            assert_eq!(assistant["id"],result["tool_use_id"]);
            assert_eq!(result["is_error"],false);
        }
        let last_result=|round:usize| {
            let messages=requests[round]["messages"].as_array().unwrap();
            messages.last().unwrap()["content"][0]["content"].as_str().unwrap().to_owned()
        };
        if case=="A" {
            assert!(last_result(1).contains("synthetic_sum"));
            assert!(last_result(2).contains("pub fn synthetic_sum"));
            let range=last_result(3);
            assert!(range.contains("ORIGINAL"));
            assert!(!range.contains("third"));
        } else if case=="B" {
            let overlay=last_result(2);
            assert!(overlay.contains("STAGED"));
            assert!(overlay.contains("staged"));
            assert!(!overlay.contains("ORIGINAL"));
        }
        let after=f.files.read_file(project,"sample.md").await.unwrap();
        assert_eq!(baseline.content,after.content);
        assert_eq!(crate::modules::files::checksum::calculate(&baseline.content),
            crate::modules::files::checksum::calculate(&after.content));
    }).catch_unwind().await;
    f.cleanup().await;
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
    case != "C"
}

/// Assert transport contract using only booleans; never print raw key/header/body on failure.
/// Assert contract transport chỉ qua boolean; không in key/header/body thô khi lỗi.
pub(super) fn check_headers(raw: &[u8]) {
    let header = String::from_utf8_lossy(raw).to_ascii_lowercase();
    assert!(header.starts_with("post /v1/messages http/1.1\r\n"));
    assert!(header.contains("anthropic-version: 2023-06-01\r\n"));
    assert!(
        header.contains("x-api-key: fake_key_sentinel\r\n")
            || header.contains("x-api-key: key_sentinel\r\n")
    );
}

/// Verify A's explanation against bounded facts without retaining its transcript.
/// Kiểm tra explanation ca A với facts bounded mà không giữ transcript.
#[test]
fn native_n6r6_semantic_explanation() {
    let facts = semantic::FactBundle::new("synthetic_sum", "sha256:abcdef123456", 2, 2, "3");
    let mut verifier = semantic::SemanticVerifier::new(facts);
    verifier.feed("symbol synthetic_sum checksum abcdef123456 range 2 2 correlation 3");
    assert_eq!(verifier.finish(true), semantic::SemanticVerdict::Pass);

    let mut wrong = semantic::SemanticVerifier::new(semantic::FactBundle::new(
        "synthetic_sum",
        "sha256:abcdef123456",
        2,
        2,
        "3",
    ));
    wrong.feed("symbol synthetic_sum checksum abcdef123456 range 2 3 correlation 3");
    assert_eq!(wrong.finish(true), semantic::SemanticVerdict::MissingFact);
}

/// A real native tool chain must fail when the host-pinned range differs from the requested range.
/// Chain tool native thật phải fail khi range host pin khác range yêu cầu.
#[tokio::test]
async fn native_n8_range_mismatch_real_chain() {
    assert!(child_case("A:wrong_range", false).await);
}

/// Whole CLI A/B and signal C using the same production handler, private cfg(test) factory and real collector.
/// Toàn CLI A/B và signal C dùng cùng handler production, factory cfg(test) private và collector thật.
#[tokio::test]
async fn native_n6_whole_cli_flow() {
    executable(false).await;
}

/// Launch the dedicated test executable or unit-test child with actual CLI argv and bounded collector.
/// Mở executable test riêng hoặc child unit-test với argv CLI thật và collector bounded.
pub(crate) async fn executable(dedicated: bool) {
    if let Ok(case) = std::env::var("FORGERUST_N6_CASE") {
        let success = child_case(&case, dedicated).await;
        std::process::exit(if success { 0 } else { 1 });
    }
    for case in ["A", "B", "C"] {
        let mut command = tokio::process::Command::new(std::env::current_exe().unwrap());
        if dedicated {
            command.args([
                "agent",
                "run",
                "--backend",
                "native-anthropic",
                "--prompt",
                "synthetic fixture only",
                "--timeout-secs",
                "15",
            ]);
        } else {
            command.args([
                "--exact",
                "modules::agent::anthropic::tests::n6r4::native_n6_whole_cli_flow",
                "--nocapture",
            ]);
        }
        command
            .env("FORGERUST_N6_CASE", case)
            .env("FORGERUST_NATIVE_OBSERVER", "1")
            .env("RUST_LOG", "off")
            .env_remove("ANTHROPIC_API_KEY")
            .env_remove("FORGERUST_NATIVE_CONFIG_FILE")
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .stdin(std::process::Stdio::null())
            .kill_on_drop(true);
        let mut child = command.spawn().unwrap();
        let evidence = collector::child(&mut child, case == "C", Duration::from_secs(30))
            .await
            .unwrap();
        if case == "C" {
            assert!(evidence.cancelled(), "{evidence:?}");
        } else {
            assert!(evidence.completed(), "{evidence:?}");
            let expected = if case == "A" {
                b"synthetic_sum returns the sum of its two input values.".as_slice()
            } else {
                b"Staged marker is visible only in overlay.".as_slice()
            };
            if dedicated {
                assert_eq!(
                    evidence.stdout_sha256,
                    crate::modules::files::checksum::calculate(expected)
                );
            }
        }
        let tools = evidence
            .invocations
            .values()
            .filter(|history| history.iter().any(|p| p == "dispatcher_admitted"))
            .collect::<Vec<_>>();
        assert_eq!(
            tools.len(),
            if case == "A" {
                3
            } else if case == "B" {
                2
            } else {
                1
            }
        );
        for history in tools {
            assert!(history.iter().any(|p| p == "receipt_returned"));
            assert!(history.iter().any(|p| p == "wire_reply_correlated"));
        }
        assert!(
            evidence
                .invocations
                .values()
                .any(|h| h.iter().any(|p| p == "invocation_revoked"))
        );
        assert_eq!(evidence.snapshots.len(), 1);
        let (_, staged, start, end, sha) = &evidence.snapshots[0];
        assert_eq!((*start, *end), (2, 2));
        assert_eq!(*staged, case == "B");
        let expected = if case == "B" {
            b"first\nSTAGED\nthird\n".as_slice()
        } else if case == "A" {
            b"first\nORIGINAL\n".as_slice()
        } else {
            b"first\nORIGINAL\nthird\n".as_slice()
        };
        let expected = crate::modules::files::checksum::calculate(expected);
        assert_eq!(
            sha.trim_start_matches("sha256:"),
            expected.trim_start_matches("sha256:")
        );
    }
}

/// Keep a real admitted read pending through revoke/drain; only termination grants a receipt.
/// Giữ read thật đã admit pending qua revoke/drain; chỉ termination mới cấp receipt.
#[tokio::test]
async fn native_n6r5_rpc_inflight_cleanup() {
    use crate::modules::agent::observer;
    use crate::modules::mcp::agent_session::NativeConnection;
    use crate::modules::mcp::native_operation::Receipt;
    let mut f = Fixture::new().await;
    let project = f.project(b"synthetic").await;
    let mut output = Vec::new();
    let result = std::panic::AssertUnwindSafe(async {
        let (_, complete) = observer::observe(async {
            let (mut client, _) = NativeConnection::create(f.pool.clone(), project, Duration::from_secs(30), false).await.unwrap();
            let (entered_tx, entered_rx) = oneshot::channel();
            let (release_tx, release_rx) = oneshot::channel();
            client.publication = Some((entered_tx, release_rx));
            {
                let call = client.call("file_read", json!({"path":"sample.md"}));
                tokio::pin!(call);
                tokio::select! {
                    entered = tokio::time::timeout(Duration::from_secs(2), entered_rx) => entered.unwrap().unwrap(),
                    _ = &mut call => panic!("read terminated before admission latch"),
                }
            }
            let op = client.operations.get(3).unwrap();
            assert!(op.receipt().is_none());
            client.revoke();
            assert!(client.check().is_err());
            {
                let close = client.close();
                tokio::pin!(close);
                assert!(close.as_mut().now_or_never().is_none());
                // No receipt and no Closed result while the real dispatcher remains blocked.
                // Không receipt và không kết quả Closed khi dispatcher thật còn bị chặn.
                assert!(op.receipt().is_none());
                release_tx.send(()).unwrap();
                tokio::time::timeout(Duration::from_secs(2), close).await.unwrap().unwrap();
            }
            assert_eq!(op.receipt(), Some(Receipt::CooperativelyStopped));
            assert!(client.operations.get(4).is_none());
            client.close().await.unwrap();
        }, &mut output).await;
        assert!(complete);
        let frames: Vec<serde_json::Value> = std::str::from_utf8(&output).unwrap().lines()
            .map(|line| serde_json::from_str(line.strip_prefix("native_observer ").unwrap()).unwrap()).collect();
        let phases: Vec<_> = frames.iter().filter(|frame| frame["invocation"] == 3)
            .map(|frame| frame["event"].as_str().unwrap()).collect();
        let position = |phase| phases.iter().position(|p| *p == phase).unwrap();
        assert!(position("dispatcher_admitted") < position("invocation_revoked"));
        assert!(position("invocation_revoked") < position("invocation_drain"));
        assert!(position("invocation_drain") < position("receipt_stopped"));
        assert!(!phases.contains(&"receipt_returned"));
    }).catch_unwind().await;
    f.cleanup().await;
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}
