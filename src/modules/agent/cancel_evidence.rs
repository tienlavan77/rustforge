//! Trusted cancellation readiness and exact invocation lifecycle proof, without transcript retention.
//! Readiness cancellation tin cậy và proof lifecycle đúng invocation, không giữ transcript.

use crate::modules::agent::observer::Event;
use std::collections::BTreeMap;

/// Separate scenarios cannot substitute for one another.
/// Hai scenario riêng không được thay bằng chứng cho nhau.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CancelCase {
    Sse,
    Rpc,
}

/// Bounded reducer accepts only real runtime metadata and preserves cancellation race failures.
/// Reducer bounded chỉ nhận metadata runtime thật, giữ lỗi race cancellation.
pub(crate) struct Proof {
    case: CancelCase,
    pub(crate) ready: bool,
    signalled: bool,
    terminal: bool,
    failed: bool,
    session: bool,
    pool: bool,
    target: Option<u64>,
    calls: BTreeMap<u64, u8>,
}
impl Proof {
    /// Start a proof before opening any provider request.
    /// Bắt đầu proof trước mọi request provider.
    pub(crate) fn new(case: CancelCase) -> Self {
        Self {
            case,
            ready: false,
            signalled: false,
            terminal: false,
            failed: false,
            session: false,
            pool: false,
            target: None,
            calls: BTreeMap::new(),
        }
    }
    /// Return true once at the real delta or dispatcher admission boundary, never on a timer.
    /// Trả true một lần tại boundary delta hoặc dispatcher admission thật, không dùng timer.
    pub(crate) fn event(&mut self, e: &Event) -> bool {
        let mut trigger = false;
        match e {
            Event::TextDelta if self.case == CancelCase::Sse && !self.ready && !self.terminal => {
                self.ready = true;
                trigger = true;
            }
            Event::Invocation(id, "dispatcher_admitted") => {
                if self.calls.len() >= 32 || self.calls.insert(*id, 1).is_some() {
                    self.failed = true;
                }
                if self.case == CancelCase::Rpc && !self.ready && !self.terminal {
                    self.target = Some(*id);
                    self.ready = true;
                    trigger = true;
                }
            }
            Event::Invocation(id, "invocation_revoked") => {
                if self.target == Some(*id) {
                    if !self.signalled || self.calls.get(id) != Some(&1) {
                        self.failed = true;
                    }
                    self.calls.insert(*id, 2);
                }
            }
            Event::Invocation(id, "invocation_drain") if self.target == Some(*id) => {
                if self.calls.get(id) != Some(&2) {
                    self.failed = true;
                }
                self.calls.insert(*id, 3);
            }
            Event::Invocation(
                id,
                "receipt_returned" | "receipt_stopped" | "receipt_not_admitted",
            ) if self.target == Some(*id) => {
                // A receipt before the signal/revocation means the operation won the race.
                // Receipt trước signal/revocation nghĩa operation thắng race.
                if !matches!(self.calls.get(id), Some(2 | 3)) {
                    self.failed = true;
                }
                self.calls.insert(*id, 4);
            }
            Event::CancelSignal => {
                if !self.ready || self.terminal || self.signalled {
                    self.failed = true;
                }
                self.signalled = true;
            }
            Event::Completed => {
                self.terminal = true;
                self.failed = true;
            }
            Event::CleanupClosed => {
                if !self.signalled {
                    self.failed = true;
                }
                self.session = true;
            }
            Event::PoolClosed => {
                if !self.session {
                    self.failed = true;
                }
                self.pool = true;
            }
            Event::CleanupUnconfirmed | Event::PoolUnconfirmed => self.failed = true,
            _ => {}
        }
        trigger
    }
    /// Missing receipt/cleanup, natural completion or a race can never certify cancellation.
    /// Thiếu receipt/cleanup, completion tự nhiên hoặc race không được xác nhận cancellation.
    pub(crate) fn confirmed(&self) -> bool {
        self.ready
            && self.signalled
            && !self.terminal
            && !self.failed
            && self.session
            && self.pool
            && (self.case == CancelCase::Sse
                || self
                    .target
                    .is_some_and(|id| self.calls.get(&id) == Some(&4)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Require exact target receipt, ordered cleanup and no end_turn for each distinct scenario.
    /// Yêu cầu receipt đúng target, cleanup đúng thứ tự và không end_turn cho từng scenario.
    #[test]
    fn native_r12_cancel_proof_matrix() {
        for case in [CancelCase::Sse, CancelCase::Rpc] {
            let mut proof = Proof::new(case);
            assert!(!proof.confirmed());
            assert!(proof.event(&if case == CancelCase::Sse {
                Event::TextDelta
            } else {
                Event::Invocation(7, "dispatcher_admitted")
            }));
            proof.event(&Event::CancelSignal);
            if case == CancelCase::Rpc {
                proof.event(&Event::Invocation(7, "invocation_revoked"));
                proof.event(&Event::Invocation(7, "invocation_drain"));
                proof.event(&Event::Invocation(8, "receipt_stopped"));
                assert!(!proof.confirmed());
                proof.event(&Event::Invocation(7, "receipt_stopped"));
            }
            proof.event(&Event::CleanupClosed);
            proof.event(&Event::PoolClosed);
            assert!(proof.confirmed());
            proof.event(&Event::Completed);
            assert!(!proof.confirmed());
        }
        let mut race = Proof::new(CancelCase::Rpc);
        race.event(&Event::Invocation(1, "dispatcher_admitted"));
        race.event(&Event::Invocation(1, "receipt_returned"));
        race.event(&Event::CancelSignal);
        race.event(&Event::Invocation(1, "invocation_revoked"));
        race.event(&Event::CleanupClosed);
        race.event(&Event::PoolClosed);
        assert!(!race.confirmed());
    }
}
