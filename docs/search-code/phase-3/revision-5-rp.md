# Phase 3 Revision 5 — Release Regression Report

Ngày: 2026-12-01

## Release policy

- Phase 3 bounded search API dùng **Admin-scoped authorization**.
- Per-user project membership authorization là `DEFERRED`, vì product hiện chưa có membership model/policy.
- `include_non_resolved` tiếp tục nằm trong Admin-scoped route.
- Timeout wrapper 10 giây là `PASS implementation`; runtime timeout injection `DEFERRED` vì chưa có controlled slow database harness ổn định.
- Metrics backend, cursor, cache và FULLTEXT giữ `DEFERRED` có chủ đích.
- Tests relation semantics và live graph publication sau watcher mutation giữ `DEFERRED` theo evidence Phase 2.

## Full regression

Đã chạy:

```text
cargo fmt --check                         PASS
cargo check --all-targets                 PASS
cargo test --all-targets --no-fail-fast  PASS
```

Tổng hợp output full suite:

```text
38 unit tests                 passed
3 api_errors                  passed
1 appsettings_api             passed
1 appsettings_repository      passed
11 config tests               passed
17 db010_auth tests           passed
12 file_service tests         passed
4 graceful_shutdown tests    passed
5 graph_reconciliation       passed
1 health_readiness            passed
1 projects_api                passed
1 r14 candidate lifecycle    passed
1 r9 semantic                 passed
4 search_api                  passed
1 search_benchmark            passed
10 search_code                passed
1 worker_lifecycle            passed
2 worker_watcher              passed
```

Có một migration test được đánh dấu `ignored` vì yêu cầu database isolated riêng; không tính là failure.

## Regression gates

- Missing token → `401`.
- Authenticated non-admin → `403`.
- Admin search theo project route → PASS.
- Cross-project result/candidate isolation → PASS.
- CLI/HTTP domain parity → PASS.
- Query, limit, relation và path boundaries → PASS.
- Empty result JSON → PASS.
- Candidate/publication/version/stale filtering → PASS.
- Related deterministic ordering → PASS.
- Worker watcher create/modify/delete/checksum race/rename → PASS.

## Benchmark scope

Baseline benchmark vẫn là fixture, không phải production SLO:

```text
MariaDB 11.8.9-MariaDB-4ubuntu2
Rust debug test build
20 Rust files
10 samples per case
```

Không có evidence production bottleneck hoặc SLO vượt ngưỡng để thêm FULLTEXT.

## Acceptance matrix

| Capability | R5 status |
|---|---|
| Authenticated HTTP search | PASS |
| Admin-scoped authorization | PASS |
| Per-user membership authorization | DEFERRED by product policy |
| Cross-project isolation | PASS |
| Input boundary/error contract | PASS |
| Timeout wrapper | PASS implementation |
| Runtime timeout injection | DEFERRED — no stable controlled slow DB harness |
| CLI/HTTP parity | PASS |
| Structured observability | PASS MVP |
| Metrics backend | DEFERRED — no application telemetry convention |
| Benchmark baseline | PASS fixture evidence |
| Production SLO/FULLTEXT | DEFERRED — no production bottleneck evidence |
| Cursor pagination | DEFERRED — no requirement |
| Cache | DEFERRED — no requirement/revision-safe contract |
| Tests relation | DEFERRED — semantics not verified |
| Live graph revision | DEFERRED — no E2E watcher→worker→reconcile→API test |
| LLM/embedding | Not implemented |

## Release decision

`Authenticated HTTP Search MVP`: **PASS**.

`Phase 3 bounded product API`: **PASS theo verified scope**.

`Full Phase 3 product acceptance`: **PARTIAL**, with all outside-MVP capabilities explicitly classified and no deferred capability presented as implemented.
