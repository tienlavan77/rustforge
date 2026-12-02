# Phase 3 Revision 2 — Implementation Report

Ngày: 2026-12-01

## Đã triển khai

- Mở rộng security/boundary regression cho HTTP search:
  - query rỗng/whitespace;
  - query vượt 512 ký tự;
  - `limit=0`, `limit>50`;
  - `related_limit>50`;
  - relation ngoài whitelist;
  - path traversal và absolute path.
- Giữ authentication và project isolation test: request không token bị `401`, dữ liệu project khác không xuất hiện.
- Giữ CLI/HTTP parity regression bằng cùng fixture và cùng domain response.
- Thêm benchmark matrix test production search trên fixture 20 files:
  - exact symbol;
  - Vietnamese alias;
  - path filter;
  - language/keyword query;
  - empty result;
  - include related.
- Benchmark in latency sample và result/related count để làm evidence trước quyết định FULLTEXT.
- Không thêm FULLTEXT, cache, cursor pagination hoặc metrics backend speculative.
- Metrics backend tiếp tục `DEFERRED`; structured logs là observability MVP.
- Tests relation semantics và live graph revision tiếp tục `DEFERRED` theo evidence Phase 2.

## Benchmark sample

Fixture: 20 Rust files, MariaDB test schema, current Code Index/Graph implementation.

| Case | Sample latency |
|---|---:|
| exact | 8 ms |
| Vietnamese alias | 11 ms |
| path filter | 27 ms |
| language/keyword | 8 ms |
| empty result | 8 ms |
| include related | 90 ms |

Đây là baseline test sample, chưa phải p50/p95/p99 production load benchmark. Chưa có evidence đủ để thêm FULLTEXT projection.

## Validation

- `cargo fmt --check`: PASS
- `cargo check --all-targets`: PASS
- `cargo test --test search_api --no-fail-fast`: **3 passed**
- `cargo test --test search_code --no-fail-fast`: **10 passed**
- `cargo test --test search_benchmark -- --nocapture`: **1 passed**

## Acceptance matrix

| Capability | Revision 2 status | Evidence |
|---|---|---|
| Authenticated HTTP search | PASS | Contract tests |
| CLI/HTTP parity | PASS | Domain parity test |
| Authentication/project isolation | PASS | Negative coverage |
| Input boundaries | PASS | Extended boundary assertions |
| Timeout | PASS implementation / runtime injection DEFERRED | 10-second timeout wrapper |
| Structured observability | PASS MVP | Fingerprinted structured logs |
| Metrics backend | DEFERRED | No telemetry convention |
| Benchmark baseline | PASS | Production search matrix |
| FULLTEXT projection | DEFERRED | Baseline chưa chứng minh bottleneck |
| Cursor pagination | DEFERRED | Bounded top-N đủ cho MVP |
| Cache | DEFERRED | Chưa có requirement/revision-safe cache contract |
| Tests relation | DEFERRED | Chưa có resolution/publication semantics |
| Live graph revision | DEFERRED | Chưa có E2E watcher → publication → API assertion |
| LLM/embedding | Not implemented | Ngoài MVP |

## Release decision

`Authenticated HTTP Search MVP`: **PASS**.

`Phase 3 bounded product API`: **PASS theo verified scope**.

`Full Phase 3 product acceptance`: **PARTIAL**, vì metrics backend, pagination, cache, production percentile benchmark, tests relation và live graph revision vẫn deferred có lý do kỹ thuật.
