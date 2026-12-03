# Giai đoạn 4 Revision 19 — Worker Boundary Trace Report

Ngày: 2026-12-02

## Đã triển khai

- Thêm bounded tracing tại hai boundary:
  - `index_worker::index_job`: `project_id`, path, `tests_count` sau parse;
  - `index_repository::replace_file_once`: path và `tests_count` nhận được.
- Thêm parser-boundary test, tổng search suite hiện **15 passed**.
- Không thêm migration/search abstraction mới và không thêm MCP.

## Runtime result

Live worker test vẫn bị `ignored` với diagnostic:

```text
initial test relation was not created project=1634 test_file_id=8329 source_file_id=8328 jobs=1 pending=0
```

Điều đã chứng minh:

```text
parser target_hint: PASS
file rows: PASS
worker job tồn tại: PASS/PARTIAL
code_index_tests pending/resolved row: MISSING
```

Production insert stage vẫn là first failing boundary trong runtime harness. Tracing mới giúp phân biệt `tests_count` worker → replace_file ở run tiếp theo; chưa có evidence runtime để claim relation insert PASS.

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test search_code --no-fail-fast: 15 passed
cargo test --test worker_watcher live_worker_invalidates_tests_relation_after_endpoint_modify: ignored
```

## Acceptance matrix

| Capability | R19 status | Evidence |
|---|---|---|
| Parser target hint | PASS | Parser boundary test |
| Worker/replace_file diagnostics | PASS implementation | Structured bounded tracing |
| Search current/stale/delete semantics | PASS | 15 search tests |
| Worker production relation insert | BLOCKED/DEFERRED | Runtime row missing, pending=0 |
| Source-trigger/publication | DEFERRED | No relation row to resolve |
| Existing live graph modify/delete | PASS | Existing worker tests |
| Rename graph publication | DEFERRED | No requirement |
| MCP | OUT OF SCOPE R19 | Explicit scope lock |

## Next blocker

Cần chạy live harness với tracing và đọc `tests_count` thực tế trong worker/replace boundary. Nếu `tests_count=0`, lỗi nằm ở runtime binary/parser path; nếu `tests_count=1` nhưng row vẫn missing, lỗi nằm ở insert/transaction/error propagation. Không tiếp tục thêm migration/helper trước khi có giá trị stage này.

## Release decision

`Parser/search fixture`: **PASS**.

`Worker production relation insert`: **BLOCKED/DEFERRED**.

`Live worker tests-relation mutation`: **DEFERRED**.

`Phase 4 overall`: **PARTIAL theo verified scope**.
