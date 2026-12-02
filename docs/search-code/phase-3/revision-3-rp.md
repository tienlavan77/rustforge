# Phase 3 Revision 3 — Implementation Report

Ngày: 2026-12-01

## Đã triển khai

- Bổ sung RBAC runtime test cho policy hiện tại: search route thuộc Admin scope; user đã xác thực nhưng không có Admin role nhận `403`.
- Giữ missing-token `401` và cross-project isolation regression.
- Giữ đầy đủ input boundary: query rỗng, query quá dài, limit, related limit, relation whitelist, path traversal và absolute path.
- Mở rộng benchmark từ một sample latency thành 10 lần đo cho mỗi case và in `p50/p95/p99/min/max`.
- Benchmark gồm exact symbol, Vietnamese alias, path filter, keyword/language, empty result và include-related.
- Không thêm metrics backend vì repository chưa có telemetry convention.
- Không thêm cursor/cache/FULLTEXT speculative.
- Timeout runtime injection được chốt `DEFERRED`: timeout wrapper 10 giây đã có, nhưng harness chưa có controlled slow database operation ổn định để test runtime timeout mà không gây flaky.
- Tests relation semantics và live graph revision tiếp tục `DEFERRED` theo evidence Phase 2.

## Benchmark evidence

Fixture: 20 Rust files, MariaDB test schema, debug test build, 10 samples/case.

| Case | p50 | p95 | p99 |
|---|---:|---:|---:|
| exact | 3.956 ms | 4.973 ms | 4.973 ms |
| Vietnamese alias | 4.054 ms | 15.309 ms | 15.309 ms |
| path filter | 2.757 ms | 10.299 ms | 10.299 ms |
| keyword/language | 5.000 ms | 6.406 ms | 6.406 ms |
| empty result | 6.050 ms | 6.517 ms | 6.517 ms |
| include related | 58.949 ms | 110.405 ms | 110.405 ms |

Đây là fixture benchmark, chưa phải production traffic SLO. Chưa có evidence query plan/rows scanned hoặc bottleneck production để triển khai FULLTEXT.

## Validation

- `cargo fmt --check`: PASS
- `cargo check --all-targets`: PASS
- `cargo test --test search_api --no-fail-fast`: **4 passed**
- `cargo test --test search_benchmark -- --nocapture`: **1 passed**

## Acceptance matrix

| Capability | Revision 3 status | Evidence |
|---|---|---|
| Authenticated HTTP search | PASS | Contract tests |
| Admin authorization | PASS | Non-admin authenticated user receives 403 |
| Per-user project membership | DEFERRED | Current product policy is Admin-scoped; no membership model |
| Cross-project isolation | PASS | Dedicated project scope test |
| Input boundaries | PASS | Extended boundary regression |
| Timeout wrapper | PASS implementation | 10-second bound |
| Runtime timeout injection | DEFERRED | No stable controlled slow DB harness |
| CLI/HTTP parity | PASS | Domain parity test |
| Structured observability | PASS MVP | Fingerprinted logs, no secrets |
| Metrics backend | DEFERRED | No telemetry convention |
| Benchmark percentile baseline | PASS | 10-sample matrix with p50/p95/p99 |
| FULLTEXT | DEFERRED | No production bottleneck evidence |
| Cursor pagination | DEFERRED | Bounded top-N remains MVP |
| Cache | DEFERRED | No requirement/revision-safe contract |
| Tests relation | DEFERRED | Semantics not verified |
| Live graph revision | DEFERRED | No E2E watcher-to-API publication assertion |
| LLM/embedding | Not implemented | Outside MVP |

## Release decision

`Authenticated HTTP Search MVP`: **PASS**.

`Phase 3 bounded product API`: **PASS theo verified scope**.

`Full Phase 3 product acceptance`: **PARTIAL**, with authorization policy, timeout runtime injection, metrics backend, pagination, cache, production SLO/FULLTEXT, tests relation và live graph revision classified explicitly.
