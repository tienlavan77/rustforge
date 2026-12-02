# Phase 3 Revision 1 — Implementation Report

Ngày: 2026-12-01

## Đã triển khai

- Thêm parity fixture chạy CLI binary thật và HTTP route trên cùng project/index fixture.
- So sánh toàn bộ domain JSON `SearchResponse`, không chỉ status code:
  `project_id`, query, terms, result ordering, score, matched fields, checksum, index/graph/resolver evidence và related fields.
- Thêm authorization negative coverage:
  - thiếu token trả `401`;
  - project scope không trả dữ liệu của project khác;
  - project ID chỉ lấy từ route.
- Bổ sung boundary tests:
  - `limit=0` và `limit>50` trả `400`;
  - `related_limit>50` trả `400`;
  - relation ngoài whitelist trả `400`;
  - empty result trả JSON hợp lệ với `200`.
- Giữ structured logs là observability MVP; metrics backend counters tiếp tục `DEFERRED` vì repository chưa có telemetry convention/counter backend.
- Cursor pagination, cache và FULLTEXT tiếp tục deferred có chủ đích; chưa thêm trước khi có requirement và benchmark.
- Tests relation semantics và live graph revision vẫn giữ deferred từ Phase 2.

## Validation

- `cargo fmt --check`: PASS
- `cargo check --all-targets`: PASS
- `cargo test --test search_api --no-fail-fast`: **3 passed**
- `cargo test --test search_code --no-fail-fast`: **10 passed**

## Acceptance matrix

| Capability | Revision 1 status | Evidence |
|---|---|---|
| Authenticated HTTP search | PASS | HTTP contract test |
| Shared CLI/HTTP tool | PASS | Same `CodeSearchTool` path |
| CLI/HTTP domain parity | PASS | `cli_and_http_search_have_domain_parity` |
| Authentication negative | PASS | Missing-token assertion |
| Cross-project isolation | PASS | `project_search_does_not_cross_project_scope` |
| Query/limit/relation bounds | PASS | Boundary assertions |
| Empty result contract | PASS | Empty query result returns 200 JSON |
| Timeout policy | PASS implementation | 10-second bounded timeout |
| Structured observability | PASS MVP | Fingerprinted query and revision logs |
| Metrics backend counters | DEFERRED | No telemetry backend convention |
| Cursor pagination | DEFERRED | Bounded top-N is current MVP contract |
| Cache | DEFERRED | Revision-safe design not required yet |
| Benchmark/FULLTEXT | DEFERRED | Must be measured before projection |
| Tests relation semantics | DEFERRED | Missing verified resolution/publication contract |
| Live graph revision | DEFERRED | No end-to-end publication-after-watcher assertion |
| LLM/embedding | Not implemented | Outside MVP |

## Release decision

`Authenticated HTTP Search MVP`: **PASS theo verified scope**.

`Full Phase 3 product acceptance`: **PARTIAL** vì metrics backend, pagination, cache, benchmark, tests relation semantics và live graph revision vẫn được phân loại rõ là deferred.
