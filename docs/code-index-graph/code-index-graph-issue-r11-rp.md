# Báo cáo nghiệm thu thực tế Code Index/Code Graph — R11

Ngày: 2026-12-01
Project vận hành: 10 — ForgeRust
Kết quả: PARTIAL

## R11-A — File-worker retry

Đã tách retry thành `retry_projection` ở boundary transaction trong `src/modules/code_index/index_repository.rs`.

Test deterministic đã chạy:

```text
retry_1213_then_success: PASS — 3 attempts
retry_1205_and_permanent_error: PASS — 1205 retry 2 attempts; parser error 1 attempt
retry_exhaustion_is_bounded: PASS — 4 attempts, trả lỗi cuối
```

Retry chỉ áp dụng MariaDB 1205/1213; transaction được rollback trước backoff; permanent error không retry.

## R11-B — Ambiguous candidates

Resolver đã bổ sung fallback bảo toàn các method candidates khi receiver thiếu type evidence. Fixture R9/R11 hiện cho kết quả:

```text
resolved imports: 2
resolved dependencies: 2
resolved calls: 3
ambiguous edges: 1
candidate rows: 3
unresolved edges: 1
target_symbol_id của ambiguous edge: NULL
```

Candidate rows được persist theo rank/reason và không chọn bừa target đầu tiên. Đây là bằng chứng production repository/reconciliation thật, không insert edge giả.

Candidate API và lifecycle re-index riêng chưa có integration assertion đầy đủ; gate này đạt một phần.

## R11-C — Dynamic dispatch

Fixture có trait object được parse và edge không được resolve exact tới implementation tùy ý. Edge dynamic vẫn thuộc unresolved/ambiguous contract.

Chưa có test riêng truy vấn chính xác `resolution_reason=dynamic_dispatch` qua API; gate dynamic dispatch chưa đủ evidence để PASS.

## R11-D — Trace limits

Chưa tạo fixture graph chain/fan-out qua production Graph API để nghiệm thu độc lập `max_depth`, `max_nodes`, `max_edges`, `max_files` và controlled timeout.

Trace implementation hiện có bounds, nhưng R11 yêu cầu response `truncated=true` với từng reason và chưa có integration evidence. Gate này PENDING.

## Full validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --all-targets --no-fail-fast: PASS
35 unit tests: PASS
R9 semantic fixture: PASS
graph_reconciliation: 2 passed, 1 ignored
projects_api: 4 passed
worker_watcher: 1 passed
0 failed
```

## Project 10 smoke sau production code change

Vì R11 thay đổi resolver/repository production, đã chạy lại:

```text
project index rebuild --project-id 10: PASS
files queued: 144
worker activate/deactivate: PASS
index queue: pending=0, processing=0
reconciliation queue: pending=0, processing=0
index failed history: 3
reconciliation failed: 0
index_version: 28
graph_version: 4
metadata: ready
worker shutdown: graceful
```

Ba failed index jobs là lịch sử cũ R7/R8/R9, không có failed job mới trong lần R11. Không xóa hoặc sửa status lịch sử.

## Scope và source safety

R9/project API/worker isolation regression tests vẫn PASS. Worker project 10 sau smoke đã stopped; server vẫn chạy.

Rebuild/worker không sửa source project 10. Thay đổi workspace có chủ đích chỉ ở production resolver/retry và test acceptance.

## Bảng release gate

| Gate | Kết quả |
|---|---|
| Retry 1213 | PASS |
| Retry 1205 | PASS |
| Retry exhaustion | PASS ở retry seam |
| Permanent error | PASS ở retry seam |
| Ambiguous persistence | PARTIAL — 3 candidates persist, API/lifecycle test thiếu |
| Dynamic dispatch | PARTIAL — không false-positive, reason API test thiếu |
| Trace depth/nodes/edges/files/timeout | PENDING |
| Full validation | PASS |
| Regression R9 | PASS |
| Project 10 smoke | PASS |

## Kết luận

R11 đã đóng hoàn toàn file retry gate ở mức deterministic seam và chứng minh ambiguous candidates được tạo/persist trong fixture thật. Full regression và project 10 smoke đều PASS.

R11 vẫn là PARTIAL vì chưa có integration evidence đầy đủ cho Candidate API/dynamic reason và chưa có production trace-limit fixture cho năm giới hạn. Không gọi R11 PASS khi các gate đó chưa được kiểm chứng.
