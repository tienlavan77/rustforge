//! Production staged-readback proof and capability-free terminal receipt collection.
//! Proof staged-readback production và thu receipt terminal không giữ capability.

use crate::modules::{
    files::{checksum, service::FileService},
    mcp::agent_edits::{EntryObservation, EntryReceipt, HostEditControl},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Mutex;

/// Host-pinned staged fixture facts, never derived from model output.
/// Facts fixture staged do host pin, không suy từ output model.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StageContract {
    pub actor: u64,
    pub project: u64,
    pub path: String,
    pub baseline_sha: String,
    pub staged_sha: String,
    pub staged_line: String,
    pub start: u32,
    pub end: u32,
}
struct Proof {
    contract: StageContract,
    session: Option<u128>,
    rpc: u64,
    step: u8,
    failed: bool,
    receipt: Option<EntryReceipt>,
}
tokio::task_local! { static ACTIVE: Mutex<Proof>; }

/// Bind the staged proof to exactly one authorized native owner before model execution.
/// Bind proof staged vào đúng một owner native đã authorize trước thực thi model.
pub(crate) fn bind(session: u128, actor: u64, project: u64, staged: bool) -> bool {
    ACTIVE
        .try_with(|p| {
            let Ok(mut p) = p.lock() else {
                return false;
            };
            if !staged
                || p.session.is_some()
                || p.contract.actor != actor
                || p.contract.project != project
            {
                p.failed = true;
                return false;
            }
            p.session = Some(session);
            true
        })
        .unwrap_or(true)
}

/// Register a receipt only after correlated edit and exact staged readback from the same owner.
/// Đăng ký receipt chỉ sau edit correlated và readback staged chính xác từ cùng owner.
pub(crate) async fn tool(
    session: u128,
    rpc: u64,
    name: &str,
    args: &Value,
    response: &Value,
    control: Option<&HostEditControl>,
) {
    let observation = ACTIVE
        .try_with(|p| {
            let Ok(mut p) = p.lock() else {
                return None;
            };
            if p.failed {
                return None;
            }
            if p.session != Some(session) || rpc <= p.rpc {
                p.failed = true;
                return None;
            }
            p.rpc = rpc;
            let d = &response["result"]["structuredContent"];
            let ok = response.get("error").is_none() && response["result"]["isError"] != true;
            if p.step == 0 && name == "edit_file" && ok && args["path"] == p.contract.path {
                p.step = 1;
                return None;
            }
            if p.step == 1
                && name == "file_read"
                && ok
                && args["path"] == p.contract.path
                && args["start_line"].as_u64() == Some(p.contract.start as u64)
                && args["end_line"].as_u64() == Some(p.contract.end as u64)
                && d["path"] == p.contract.path
                && d["source"] == "staged"
                && d["sha256"] == p.contract.staged_sha
                && d["content"] == p.contract.staged_line
                && d["start_line"].as_u64() == Some(p.contract.start as u64)
                && d["end_line"].as_u64() == Some(p.contract.end as u64)
            {
                p.step = 2;
                return Some((p.contract.project, p.contract.path.clone()));
            }
            p.failed = true;
            None
        })
        .ok()
        .flatten();
    if let Some((project, path)) = observation {
        let observed = match control {
            Some(control) => control.observe_entry(project, &path).await,
            None => Err(EntryObservation::PermissionDenied),
        };
        let _ = ACTIVE.try_with(|p| {
            if let Ok(mut p) = p.lock() {
                match observed {
                    Ok((true, receipt))
                        if receipt.after_close() == EntryObservation::SessionGone =>
                    {
                        p.receipt = Some(receipt)
                    }
                    _ => p.failed = true,
                }
            }
        });
    }
}

/// Verify disk snapshots and the exact owner-published receipt after actual execution/cleanup.
/// Xác minh snapshot disk và receipt do đúng owner công bố sau thực thi/cleanup thực tế.
pub(crate) async fn verify<F: std::future::Future<Output = bool>>(
    contract: StageContract,
    files: FileService,
    execution: F,
) -> bool {
    let path_ok = !crate::modules::files::path_policy::is_denied_path(&contract.path)
        && crate::modules::files::path_policy::normalize_relative_path(&contract.path)
            .is_ok_and(|p| p == contract.path && !p.is_empty());
    if !path_ok
        || contract.actor == 0
        || contract.project == 0
        || contract.start == 0
        || contract.end < contract.start
        || contract.staged_line.len() > 4096
        || ACTIVE.try_with(|_| ()).is_ok()
    {
        return false;
    }
    let Ok(before) = files
        .read_source_snapshot(contract.project, &contract.path, 65536)
        .await
    else {
        return false;
    };
    if checksum::calculate(&before) != contract.baseline_sha {
        return false;
    }
    let project = contract.project;
    let path = contract.path.clone();
    ACTIVE
        .scope(
            Mutex::new(Proof {
                contract,
                session: None,
                rpc: 0,
                step: 0,
                failed: false,
                receipt: None,
            }),
            async {
                let closed = execution.await;
                let receipt_ok = ACTIVE.with(|p| {
                    p.lock().is_ok_and(|p| {
                        !p.failed
                            && p.step == 2
                            && p.session.is_some()
                            && p.receipt
                                .as_ref()
                                .is_some_and(|r| r.after_close() == EntryObservation::Absent)
                    })
                });
                let Ok(after) = files.read_source_snapshot(project, &path, 65536).await else {
                    return false;
                };
                closed && receipt_ok && before == after
            },
        )
        .await
}
