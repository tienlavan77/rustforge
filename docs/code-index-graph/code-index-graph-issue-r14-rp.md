# Báo cáo nghiệm thu thực tế Code Index/Code Graph — R14

Ngày: 2026-12-01
Kết quả: PARTIAL

## Candidate lifecycle/cross-project

Đã thêm và chạy `tests/r14_candidate_lifecycle.rs` qua parser, index repository và reconciliation thật.

Kết quả:

```text
re-index cùng source không tăng candidate: PASS
candidate count ổn định: PASS
cross-project edge_id không leak: PASS
orphan scope kiểm tra: PASS
```

Candidate API integration R12 vẫn PASS. Lifecycle source-change/target-delete/recreate đầy đủ qua FileService chưa được chứng minh trong test riêng; gate lifecycle đạt một phần.

## Dynamic dispatch

Fixture trait-object vẫn không false-positive resolve tới implementation tùy ý; R9 semantic regression pass.

R14 chưa có API assertion riêng kiểm tra `resolution_reason=dynamic_dispatch` trên response dynamic edge. Gate dynamic reason vẫn PARTIAL.

## Trace limits

Chưa tạo được production graph chain/fan-out fixture với toàn bộ exact resolved outgoing edges để gọi Graph API và thu response truncation ổn định.

Vì vậy chưa có evidence thực tế cho:

- max_depth;
- max_nodes;
- max_edges;
- max_files;
- timeout.

Trace limits vẫn PENDING; không đánh dấu đạt chỉ dựa vào code bounds.

## Migration isolated

Đã chạy migration acceptance trên MariaDB tạm:

```text
migration_up_down_and_atomic_retry: PASS
database: MariaDB isolated port 43306
up/down/up: PASS
legacy data/foreign keys/rollback: PASS
```

## Full validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --all-targets --no-fail-fast: PASS
r14_candidate_lifecycle: PASS
r12_candidate_api: PASS
r9_semantic: PASS
graph_reconciliation: PASS (2 passed, 1 ignored in normal suite)
worker_watcher: PASS
0 failed
```

## Project 10

R14 chỉ thêm test, không thay đổi production resolver/indexer/trace code. Không chạy rebuild lại project 10.
Trạng thái read-only: project 10 stopped, worker stopped, index_version 29, graph_version 5, metadata ready.

## Bảng release gate

| Gate | Kết quả |
|---|---|
| Candidate re-index same source | PASS |
| Candidate source change | PENDING |
| Candidate target delete/recreate | PENDING |
| Candidate cross-project | PASS |
| Dynamic status/reason API | PARTIAL |
| Dynamic exact filter | PASS nền |
| Trace max_depth | PENDING |
| Trace max_nodes | PENDING |
| Trace max_edges | PENDING |
| Trace max_files | PENDING |
| Trace timeout | PENDING |
| Migration isolated | PASS |
| Full validation | PASS |
| R13 regression | PASS |

## Kết luận

R14 đã đóng candidate idempotency/cross-project evidence và migration isolated. R14 vẫn PARTIAL vì candidate delete/recreate lifecycle, dynamic reason API và production trace-limit fixture chưa có đầy đủ response evidence. Không gọi R14 PASS khi các trace limits chưa được kiểm chứng qua Graph API thật.
