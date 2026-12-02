# Báo cáo nghiệm thu thực tế Code Index/Code Graph — R12

Ngày: 2026-12-01
Project vận hành: 10 — ForgeRust
Kết quả: PARTIAL

## Candidate API

Đã thêm integration test production path `r12_candidate_api_returns_scoped_candidates` trong `tests/projects_api.rs`.

Test đi qua parser, index repository, reconciliation, router, authentication và Candidate API thật.

Kết quả:

```text
HTTP 200
candidate count >= 2
rank/evidence được trả về
ambiguous edge không xuất hiện trong exact callees mặc định
project scope đúng
test: PASS
```

R11 semantic fixture cũng tiếp tục cho `ambiguous candidates = 3`, `target_symbol_id = NULL`.

Candidate lifecycle delete/re-index sâu và cross-project edge-id negative test riêng chưa hoàn tất; gate candidate đạt một phần.

## Dynamic dispatch

Fixture trait object được index qua production parser/repository. Dynamic call không trỏ exact tới implementation tùy ý và vẫn nằm trong unresolved/ambiguous contract.

Chưa có API integration assertion riêng kiểm tra chính xác `resolution_reason=dynamic_dispatch`; gate dynamic status/reason chưa đủ evidence PASS.

## Trace limits

Đã kiểm tra production trace implementation và trace API hiện trả cấu trúc giới hạn. Tuy nhiên chưa tạo được production graph chain/fan-out fixture đủ lớn để nghiệm thu độc lập:

- max_depth;
- max_nodes;
- max_edges;
- max_files;
- controlled timeout.

Vì vậy năm trace-limit gate vẫn PENDING. Không đánh dấu PASS dựa trên code path בלבד.

## Full validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --all-targets --no-fail-fast: PASS
projects_api: 5 passed
r9_semantic: 1 passed
graph_reconciliation: 2 passed, 1 ignored
worker_watcher: 1 passed
0 failed
```

## Project 10 smoke

Production candidate resolver đã thay đổi nên đã chạy rebuild cuối:

```text
project index rebuild --project-id 10: PASS
files queued: 144
worker activate/deactivate: PASS
index queue sau worker: pending=0, processing=0
reconciliation queue: pending=0, processing=0
index_version: 29
graph_version: 5
metadata: ready
reconciliation failed: 0
worker shutdown: graceful
```

Ba failed index jobs vẫn là lịch sử cũ và không bị xóa. Không có failed job mới trong lần R12.

## Bảng release gate

| Gate | Kết quả |
|---|---|
| Candidate API >=2 | PASS |
| Candidate rank/reason/evidence | PASS một phần |
| Candidate lifecycle | PENDING |
| Candidate cross-project | PASS qua scope test nền; test R12 riêng thiếu |
| Dynamic status/reason | PARTIAL |
| Dynamic exact filter | PASS nền |
| Trace max_depth | PENDING |
| Trace max_nodes | PENDING |
| Trace max_edges | PENDING |
| Trace max_files | PENDING |
| Trace timeout | PENDING |
| Full validation | PASS |
| R11 regression | PASS |
| Project 10 smoke | PASS |

## Kết luận

R12 đã bổ sung và nghiệm thu Candidate API thật với ambiguous candidates, giữ exact filter an toàn; full regression và project 10 smoke đều PASS.

R12 vẫn là PARTIAL vì candidate lifecycle/cross-project test riêng, dynamic dispatch reason API test và production trace-limit fixtures chưa hoàn tất. Không gọi R12 PASS khi trace limits chưa có output integration thực tế.
