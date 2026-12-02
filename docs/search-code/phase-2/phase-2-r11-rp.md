# Search Phase 2 R11 — Implementation Report

Ngày: 2026-12-01

## Đã triển khai

- Thêm fixture multi-relation production path với cùng source và target:
  - `imports` tới `src/target.rs`;
  - `dependencies` tới `src/target.rs`;
  - `imports` tới `src/other.rs`.
- Xác nhận các relation khác nhau được giữ riêng, không bị gộp mất.
- Chạy cùng request search hai lần và so sánh path, symbol, relation theo đúng thứ tự.
- Giữ related ordering với path, symbol, relation và `edge_id` tie-breaker.
- Tests relation được chốt `DEFERRED` có căn cứ: bảng `code_index_tests` có hướng `test_file_id -> source_file_id`, nhưng chưa có resolution/publication/version semantics và chưa có contract map vào `RelatedResult`.
- Chạy watcher integration hiện có: create/modify/delete, checksum race và rename đều chạy qua worker subprocess thật. Đây là watcher filesystem/index acceptance; live graph search revision sau mutation vẫn `DEFERRED` vì test harness chưa assert search edge publication N → N+1.

## Validation

- `cargo fmt --check`: PASS
- `cargo check --all-targets`: PASS
- `cargo test --test search_code --no-fail-fast`: **10 passed**
- `cargo test --test worker_watcher -- --nocapture`: **2 passed**
- `cargo test --all-targets --no-fail-fast`: unit/integration run completed; no failure reported in executed suites.

## Acceptance matrix

| Capability | R11 status | Evidence |
|---|---|---|
| Phase 1 search | PASS | Existing regression suite |
| Resolved imports | PASS | Published graph fixtures |
| Publication/version guard | PASS | Stale publication tests |
| Candidate evidence | PASS | R8/R9 fixtures |
| Cross-project candidate | PASS | Dedicated isolation test |
| CLI JSON process smoke | PASS | Real binary process test |
| Calls | PASS evidence-based | R10 relation fixture |
| References | PASS evidence-based | R10 relation fixture |
| Dependencies | PASS evidence-based | R10 relation fixture |
| Multi-relation deterministic | PASS | `multi_relation_edges_are_preserved_and_stable` |
| Tests relation | DEFERRED | Missing verified resolution/publication/response semantics |
| Watcher filesystem/index flow | PASS | `worker_watcher`: 2 tests passed |
| Live watcher graph revision | DEFERRED | No assertion of graph search publication revision after live mutation |
| HTTP / LLM / embedding | DEFERRED | Outside R11 scope |

## Release decision

Search Phase 2 graph expansion and CLI/tool acceptance đạt **PASS theo verified scope**. Tests relation và live graph revision được giữ `DEFERRED` với lý do kỹ thuật rõ ràng, không bị gắn PASS bằng suy đoán. Nếu product yêu cầu hai capability này là bắt buộc, trạng thái tổng thể cần tiếp tục là `PARTIAL`.
