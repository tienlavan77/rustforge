//! Host-only native acceptance proof from correlated production replies and streamed output.
//! Chứng cứ nghiệm thu native chỉ host từ reply production đúng correlation và output stream.
//! No environment switch, model tool, transcript retention, endpoint override or authority grant.
//! Không env switch, tool model, giữ transcript, override endpoint hoặc cấp quyền.

/// Wire validation only; callers must establish host authorization independently.
/// Chỉ kiểm tra wire; caller phải thiết lập xác thực host độc lập.
#[path = "host_evidence.rs"]
pub mod host_evidence;

#[path = "supervisor.rs"]
pub(crate) mod supervisor;

#[path = "staged_evidence.rs"]
pub(crate) mod staged_evidence;

#[path = "cancel_evidence.rs"]
pub(crate) mod cancel_evidence;

#[path = "provider_policy.rs"]
pub(crate) mod provider_policy;

#[path = "live_runner.rs"]
pub(crate) mod live_runner;

/// Internal issuer shares verified principal resolution with HTTP authentication.
/// Issuer nội bộ dùng chung resolver principal xác thực với authentication HTTP.
#[path = "host_authorization.rs"]
pub mod host_authorization;

use serde_json::Value;
use std::sync::Mutex;

/// A pinned disposable fixture contract, supplied only by trusted embedding host code.
/// Contract fixture disposable pin trước, chỉ do code host tích hợp tin cậy cấp.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadContract {
    pub actor: u64,
    pub project: u64,
    pub symbol: String,
    pub code_path: String,
    pub code_sha256: String,
    pub file_path: String,
    pub file_sha256: String,
    /// Exact one-based inclusive range; empty snapshots and EOF-clamped requests are not admissible.
    /// Range chính xác one-based inclusive; không nhận snapshot rỗng hoặc request bị cắt tại EOF.
    pub start: u32,
    pub end: u32,
    /// Exact approved semantic statement for this checksum-pinned synthetic source.
    /// Phát biểu semantic duyệt trước chính xác cho source tổng hợp pin bằng checksum này.
    pub explanation: String,
}

/// Only fixed verdicts may leave the host verifier; never source or upstream diagnostics.
/// Chỉ verdict cố định được rời verifier host; không source hoặc diagnostic upstream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadVerdict {
    Pass,
    InvalidContract,
    BindingMismatch,
    ToolMismatch,
    SearchMismatch,
    CodeMismatch,
    RangeMismatch,
    ExplanationMismatch,
    MissingEvidence,
    CleanupUnconfirmed,
}

struct Proof {
    contract: ReadContract,
    session: Option<u128>,
    last_rpc: u64,
    step: u8,
    terminal: bool,
    expected: Vec<u8>,
    position: usize,
    whitespace: bool,
    bytes: usize,
    failure: Option<ReadVerdict>,
}
tokio::task_local! { static ACTIVE: Mutex<Proof>; }

/// Validate host fixture metadata before running production configuration or network code.
/// Kiểm tra metadata fixture host trước chạy config production hoặc code network.
fn valid(c: &ReadContract) -> bool {
    let digest = |s: &str| {
        s.strip_prefix("sha256:")
            .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
    };
    let path = |s: &str| {
        s.len() <= 512
            && !crate::modules::files::path_policy::is_denied_path(s)
            && crate::modules::files::path_policy::normalize_relative_path(s)
                .is_ok_and(|p| p == s && !p.is_empty())
    };
    c.project > 0
        && c.actor > 0
        && !c.symbol.is_empty()
        && c.symbol.len() <= 128
        && c.symbol
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && digest(&c.code_sha256)
        && digest(&c.file_sha256)
        && path(&c.code_path)
        && path(&c.file_path)
        && c.start > 0
        && c.end >= c.start
        && !c.explanation.is_empty()
        && c.explanation.len() <= 1024
        && c.explanation
            .bytes()
            .all(|b| b.is_ascii_graphic() || b.is_ascii_whitespace())
}

/// Normalize case and whitespace only; punctuation and word order remain significant.
/// Chỉ chuẩn hóa hoa thường và whitespace; dấu câu và thứ tự từ vẫn có ý nghĩa.
fn canonical(text: &str) -> Vec<u8> {
    text.split_ascii_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
        .into_bytes()
}

/// Run the actual native CLI handler/configuration under a trusted in-process fixture contract.
/// Chạy handler/config CLI native thực dưới contract fixture trong process tin cậy.
/// No provider/DB factory injection; no new model permissions. Caller owns live consent and child exit.
/// Không inject factory provider/DB; không thêm quyền model. Caller chịu trách nhiệm duyệt live và child exit.
pub async fn verify_native(contract: ReadContract, prompt: String, seconds: u64) -> ReadVerdict {
    verify_execution(contract, async {
        crate::cli::commands::agent_native::execute(prompt, seconds)
            .await
            .is_ok()
    })
    .await
}

/// Apply the same proof to explicit host binding without reading actor or project from environment.
/// Áp cùng proof cho binding host tường minh không đọc actor/project từ environment.
pub(crate) async fn verify_execution<F: std::future::Future<Output = bool>>(
    contract: ReadContract,
    execution: F,
) -> ReadVerdict {
    if !valid(&contract) || ACTIVE.try_with(|_| ()).is_ok() {
        return ReadVerdict::InvalidContract;
    }
    let proof = Mutex::new(Proof {
        expected: canonical(&contract.explanation),
        contract,
        session: None,
        last_rpc: 0,
        step: 0,
        terminal: false,
        position: 0,
        whitespace: false,
        bytes: 0,
        failure: None,
    });
    ACTIVE
        .scope(proof, async {
            let closed = execution.await;
            finish(closed)
        })
        .await
}

/// Evaluate semantic and cleanup separately; missing provenance never becomes a successful proof.
/// Đánh giá semantic và cleanup riêng; thiếu provenance không thành chứng cứ thành công.
fn finish(closed: bool) -> ReadVerdict {
    ACTIVE.with(|proof| {
        let Ok(p) = proof.lock() else {
            return ReadVerdict::MissingEvidence;
        };
        if let Some(failure) = p.failure {
            return failure;
        }
        if p.step != 3 || !p.terminal || p.session.is_none() {
            return ReadVerdict::MissingEvidence;
        }
        if p.position != p.expected.len() {
            return ReadVerdict::ExplanationMismatch;
        }
        if !closed {
            return ReadVerdict::CleanupUnconfirmed;
        }
        ReadVerdict::Pass
    })
}

/// Bind exactly one authorized production native endpoint to host actor/project expectations.
/// Bind đúng một endpoint native production đã authorize với actor/project host dự kiến.
pub(crate) fn bind(session: u128, actor: u64, project: u64, staged: bool) -> bool {
    ACTIVE
        .try_with(|p| {
            let Ok(mut p) = p.lock() else {
                return false;
            };
            if staged
                || p.session.is_some()
                || actor != p.contract.actor
                || project != p.contract.project
            {
                p.failure = Some(ReadVerdict::BindingMismatch);
                false
            } else {
                p.session = Some(session);
                true
            }
        })
        .unwrap_or(true)
}

/// Extract only verified metadata after actual RPC correlation and a termination receipt.
/// Chỉ lấy metadata đã kiểm chứng sau correlation RPC thật và receipt termination.
/// Raw reply/arguments are borrowed for this call and never retained or logged.
/// Reply/argument thô chỉ được mượn trong lời gọi này, không giữ hoặc log.
pub(crate) fn tool(session: u128, rpc: u64, name: &str, args: &Value, reply: &Value) {
    let _ = ACTIVE.try_with(|p| {
        if let Ok(mut p) = p.lock() {
            if p.failure.is_some() {
                return;
            }
            if p.session != Some(session) || rpc <= p.last_rpc {
                p.failure = Some(ReadVerdict::BindingMismatch);
                return;
            }
            p.last_rpc = rpc;
            let d = &reply["result"]["structuredContent"];
            let c = &p.contract;
            let ok = reply.get("error").is_none() && reply["result"]["isError"] != true;
            let matches = match (p.step, name) {
                (0, "code_search") => {
                    ok && d["project_id"].as_u64() == Some(c.project)
                        && d["results"].as_array().is_some_and(|rows| {
                            rows.iter()
                                .filter(|r| {
                                    r["name"] == c.symbol
                                        && r["path"] == c.code_path
                                        && r["sha256"] == c.code_sha256
                                        && r["status"] == "current"
                                })
                                .count()
                                == 1
                        })
                }
                (1, "code_read") => {
                    ok && args["symbol"] == c.symbol
                        && args["path"] == c.code_path
                        && args["expected_sha256"] == c.code_sha256
                        && d["project_id"].as_u64() == Some(c.project)
                        && d["path"] == c.code_path
                        && d["sha256"] == c.code_sha256
                        && d["stale_against_expected"] == false
                        && d["stale_against_index"] == false
                        && d["truncated"] == false
                }
                (2, "file_read") => {
                    ok && args["path"] == c.file_path
                        && d["path"] == c.file_path
                        && args["start_line"].as_u64() == Some(c.start as u64)
                        && args["end_line"].as_u64() == Some(c.end as u64)
                        && d["start_line"].as_u64() == Some(c.start as u64)
                        && d["end_line"].as_u64() == Some(c.end as u64)
                        && d["sha256"] == c.file_sha256
                        && d["source"] == "disk"
                        && d["truncated"] == false
                }
                _ => false,
            };
            if matches {
                p.step += 1;
            } else {
                p.failure = Some(match p.step {
                    0 => ReadVerdict::SearchMismatch,
                    1 => ReadVerdict::CodeMismatch,
                    2 => ReadVerdict::RangeMismatch,
                    _ => ReadVerdict::ToolMismatch,
                });
            }
        }
    });
}

/// Inspect accepted text before writing it; retain only a matching position and whitespace state.
/// Kiểm tra text đã nhận trước khi ghi; chỉ giữ vị trí khớp và trạng thái whitespace.
pub(crate) fn text(text: &str) {
    let _ = ACTIVE.try_with(|p| {
        if let Ok(mut p) = p.lock() {
            if p.failure.is_some() {
                return;
            }
            if p.step != 3 || text.len() > 4096usize.saturating_sub(p.bytes) {
                p.failure = Some(ReadVerdict::ExplanationMismatch);
                return;
            }
            p.bytes += text.len();
            for byte in text.bytes() {
                if byte.is_ascii_whitespace() {
                    p.whitespace |= p.position > 0;
                    continue;
                }
                if !byte.is_ascii_graphic() {
                    p.failure = Some(ReadVerdict::ExplanationMismatch);
                    return;
                }
                if p.whitespace {
                    if p.expected.get(p.position) != Some(&b' ') {
                        p.failure = Some(ReadVerdict::ExplanationMismatch);
                        return;
                    }
                    p.position += 1;
                    p.whitespace = false;
                }
                if p.expected.get(p.position) != Some(&byte.to_ascii_lowercase()) {
                    p.failure = Some(ReadVerdict::ExplanationMismatch);
                    return;
                }
                p.position += 1;
            }
        }
    });
}

/// Mark only provider end_turn already validated by the actual decoder/state machine.
/// Chỉ đánh dấu end_turn provider đã được decoder/state machine thật kiểm chứng.
pub(crate) fn terminal() {
    let _ = ACTIVE.try_with(|p| {
        if let Ok(mut p) = p.lock() {
            p.terminal = true;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Pin synthetic fixture metadata without source or credentials.
    /// Pin metadata fixture tổng hợp không chứa source hoặc credential.
    fn contract() -> ReadContract {
        ReadContract {
            actor: 1,
            project: 2,
            symbol: "synthetic_sum".into(),
            code_path: "src/lib.rs".into(),
            code_sha256: format!("sha256:{}", "a".repeat(64)),
            file_path: "sample.md".into(),
            file_sha256: format!("sha256:{}", "b".repeat(64)),
            start: 2,
            end: 2,
            explanation: "synthetic_sum returns the sum of its two input values.".into(),
        }
    }

    /// Make the same bounded host state used by the production entry point.
    /// Tạo cùng state host bounded được entry point production sử dụng.
    fn proof() -> Mutex<Proof> {
        let contract = contract();
        Mutex::new(Proof {
            expected: canonical(&contract.explanation),
            contract,
            session: None,
            last_rpc: 0,
            step: 0,
            terminal: false,
            position: 0,
            whitespace: false,
            bytes: 0,
            failure: None,
        })
    }

    /// Supply deterministic wire-shaped metadata for guard tests only, not production flow evidence.
    /// Cấp metadata dạng wire xác định chỉ test guard, không là evidence flow production.
    fn chain() {
        chain_with(|_, _, _| {});
    }

    /// Mutate only synthetic wire metadata to exercise strict project/checksum/range guards.
    /// Chỉ đổi metadata wire tổng hợp để kiểm tra gate project/checksum/range chính xác.
    fn chain_with(mut change: impl FnMut(usize, &mut Value, &mut Value)) {
        let c = contract();
        let data = [
            (
                "code_search",
                json!({}),
                json!({"project_id":2,"results":[{"name":c.symbol,"path":c.code_path,"sha256":c.code_sha256,"status":"current"}]}),
            ),
            (
                "code_read",
                json!({"symbol":c.symbol,"path":c.code_path,"expected_sha256":c.code_sha256}),
                json!({"project_id":2,"path":c.code_path,"sha256":c.code_sha256,"stale_against_expected":false,"stale_against_index":false,"truncated":false}),
            ),
            (
                "file_read",
                json!({"path":c.file_path,"start_line":2,"end_line":2}),
                json!({"path":c.file_path,"sha256":c.file_sha256,"start_line":2,"end_line":2,"source":"disk","truncated":false}),
            ),
        ];
        for (i, (name, mut args, data)) in data.into_iter().enumerate() {
            let mut reply = json!({"result":{"structuredContent":data}});
            change(i, &mut args, &mut reply);
            tool(9, i as u64 + 3, name, &args, &reply);
        }
    }

    /// Reject numeric offsets, extra page/truncation, stale checksums and wrong project at source.
    /// Chặn lệch số dòng, trang dư/truncation, checksum stale và sai project tại nguồn.
    #[tokio::test]
    async fn native_proof_canonical_range_matrix() {
        for mode in 0..12 {
            ACTIVE
                .scope(proof(), async {
                    assert!(bind(9, 1, 2, false));
                    chain_with(|stage, args, reply| {
                        let d = &mut reply["result"]["structuredContent"];
                        match (mode, stage) {
                            (0, 2) => d["start_line"] = json!(1),
                            (1, 2) => d["end_line"] = json!(3),
                            (2, 2) => d["start_line"] = json!(0),
                            (3, 2) => d["end_line"] = json!("2"),
                            (4, 2) => args["end_line"] = json!(3),
                            (5, 2) => d["truncated"] = json!(true),
                            (6, 2) => d["sha256"] = json!(format!("sha256:{}", "c".repeat(64))),
                            (7, 1) => d["project_id"] = json!(3),
                            (8, 1) => d["stale_against_index"] = json!(true),
                            (9, 1) => d["sha256"] = json!(format!("sha256:{}", "c".repeat(64))),
                            (10, 0) => d["results"][0]["status"] = json!("stale"),
                            (11, 0) => {
                                let row = d["results"][0].clone();
                                d["results"].as_array_mut().unwrap().push(row);
                            }
                            _ => {}
                        }
                    });
                    text(&contract().explanation);
                    terminal();
                    let expected = match mode {
                        0..=6 => ReadVerdict::RangeMismatch,
                        7..=9 => ReadVerdict::CodeMismatch,
                        _ => ReadVerdict::SearchMismatch,
                    };
                    assert_eq!(finish(true), expected);
                })
                .await;
        }
    }

    /// Verify every text split and independent terminal/cleanup evidence, without output retention.
    /// Kiểm tra mọi cách chia text và evidence terminal/cleanup độc lập, không giữ output.
    #[tokio::test]
    async fn native_proof_stream_and_cleanup() {
        let expected = contract().explanation;
        for split in 0..=expected.len() {
            ACTIVE
                .scope(proof(), async {
                    assert!(bind(9, 1, 2, false));
                    chain();
                    text(&expected[..split]);
                    text(&expected[split..]);
                    assert_eq!(finish(true), ReadVerdict::MissingEvidence);
                    terminal();
                    assert_eq!(finish(false), ReadVerdict::CleanupUnconfirmed);
                    assert_eq!(finish(true), ReadVerdict::Pass);
                })
                .await;
        }
    }

    /// Reject foreign sessions, stale/range/project failures, duplicate facts and wrong explanations.
    /// Chặn session khác, lỗi stale/range/project, facts trùng và explanation sai.
    #[tokio::test]
    async fn native_proof_negative_evidence() {
        for mode in 0..10 {
            ACTIVE
                .scope(proof(), async {
                    assert!(bind(9, 1, 2, false));
                    match mode {
                        0 => {
                            assert!(!bind(10, 1, 2, false));
                        }
                        1 => tool(10, 3, "code_search", &json!({}), &json!({})),
                        2 => tool(9, 3, "code_search", &json!({}), &json!({"error":{}})),
                        3 => tool(
                            9,
                            3,
                            "code_search",
                            &json!({}),
                            &json!({"result":{"structuredContent":{"project_id":3,"results":[]}}}),
                        ),
                        4 => {
                            chain();
                            text("wrong explanation");
                        }
                        5 => {
                            chain();
                            text(&contract().explanation);
                            text(" or maybe not");
                        }
                        6 => {
                            chain();
                            text(&"x".repeat(4097));
                        }
                        7 => {
                            chain();
                            text("\u{fffd}");
                        }
                        8 => {
                            chain();
                            tool(9, 5, "file_read", &json!({}), &json!({}));
                        }
                        _ => {
                            text(&contract().explanation);
                        }
                    }
                    terminal();
                    assert_ne!(finish(true), ReadVerdict::Pass);
                })
                .await;
        }
        ACTIVE
            .scope(proof(), async {
                assert!(!bind(9, 1, 2, true));
                assert_eq!(finish(true), ReadVerdict::BindingMismatch);
            })
            .await;
    }

    /// Invalid contracts stop before native config, DB or provider access.
    /// Contract lỗi dừng trước truy cập config native, DB hoặc provider.
    #[tokio::test]
    async fn native_proof_contract_fail_closed() {
        let mut c = contract();
        c.project = 0;
        assert_eq!(
            verify_native(c, "synthetic".into(), 1).await,
            ReadVerdict::InvalidContract
        );
        let mut c = contract();
        c.code_path = "../secret".into();
        assert!(!valid(&c));
        let mut c = contract();
        c.code_sha256 = "sha256:short".into();
        assert!(!valid(&c));
        let mut c = contract();
        c.explanation = "x".repeat(1025);
        assert!(!valid(&c));
    }
}
