# Phase 3 Revision 4 — Implementation Report

Ngày: 2026-12-01

## Quyết định policy

- Phase 3 bounded search API chính thức dùng **Admin-only authorization** theo middleware hiện có.
- Per-user project membership chưa có bảng/policy trong product hiện tại, nên giữ `DEFERRED`; không tuyên bố project authorization theo membership.
- `include_non_resolved` hiện nằm trong Admin-scoped route; permission riêng cho user thường chưa mở vì per-user policy chưa tồn tại.
- Timeout wrapper 10 giây tiếp tục `PASS implementation`; runtime timeout injection `DEFERRED` vì chưa có controlled slow database harness ổn định.
- Metrics backend, cursor, cache và FULLTEXT tiếp tục `DEFERRED` có chủ đích; repository chưa có telemetry convention, bounded top-N chưa có requirement pagination/cache, và benchmark chưa chứng minh bottleneck.

## Code hardening

- Đưa giới hạn search thành hằng số dùng chung:
  - `MAX_QUERY_CHARS = 512`;
  - `MAX_SEARCH_LIMIT = 50`.
- Đưa timeout HTTP thành hằng số `SEARCH_TIMEOUT_SECS = 10`.
- Giữ nguyên validation relation/path/limit và không thay đổi domain response CLI/HTTP.
- Benchmark in thêm MariaDB version và environment fixture metadata.

## Benchmark Revision 4

Environment:

```text
MariaDB 11.8.9-MariaDB-4ubuntu2
Rust debug test build
20 Rust files
10 samples/case
connection settings từ DATABASE_URL
```

| Case | p50 | p95 | p99 |
|---|---:|---:|---:|
| exact | 5.020 ms | 5.363 ms | 5.363 ms |
| Vietnamese alias | 3.933 ms | 4.315 ms | 4.315 ms |
| path filter | 2.172 ms | 4.107 ms | 4.107 ms |
| keyword/language | 4.248 ms | 4.549 ms | 4.549 ms |
| empty result | 5.737 ms | 6.611 ms | 6.611 ms |
| include related | 47.033 ms | 60.946 ms | 60.946 ms |

Đây vẫn là fixture baseline, chưa phải production SLO/load evidence. FULLTEXT chưa được triển khai.

## Validation

- `cargo fmt --check`: PASS
- `cargo check --all-targets`: PASS
- `cargo test --test search_api --no-fail-fast`: **4 passed**
- `cargo test --test search_benchmark -- --nocapture`: **1 passed**

## Acceptance matrix

| Capability | R4 status | Evidence |
|---|---|---|
| Authenticated HTTP search | PASS | Contract tests |
| Admin authorization | PASS | Non-admin receives 403 |
| Per-user membership | DEFERRED | Ngoài current Admin-only policy |
| Cross-project isolation | PASS | Runtime scope test |
| Input boundaries | PASS | Boundary regression |
| Timeout wrapper | PASS implementation | 10-second constant/wrapper |
| Runtime timeout injection | DEFERRED | No stable slow DB harness |
| CLI/HTTP parity | PASS | Domain parity test |
| Structured observability | PASS MVP | Bounded query fingerprint logs |
| Metrics backend | DEFERRED | No telemetry convention |
| Benchmark baseline/environment | PASS | Percentile matrix + DB version |
| Production SLO/FULLTEXT | DEFERRED | No product SLO/bottleneck evidence |
| Cursor pagination | DEFERRED | No requirement |
| Cache | DEFERRED | No requirement/revision-safe design |
| Tests relation | DEFERRED | Semantics not verified |
| Live graph revision | DEFERRED | No E2E watcher→publication→API test |
| LLM/embedding | Not implemented | Outside MVP |

## Release decision

`Authenticated HTTP Search MVP`: **PASS**.

`Phase 3 bounded product API`: **PASS theo verified scope**.

`Full Phase 3 product acceptance`: **PARTIAL** vì các capability deferred được phân loại rõ theo policy và evidence, không bị trình bày sai thành PASS.
