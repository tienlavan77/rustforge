# Phase 3 Revision 6 — Release Maintenance Report

Ngày: 2026-12-01

## Đã triển khai

- Thêm script release validation dùng chung:
  - `scripts/validate-search-phase3.sh`
  - chạy `cargo fmt --check`, `cargo check --all-targets`, `cargo test --all-targets --no-fail-fast`.
- Giữ policy lock trong release documentation:
  - Admin-scoped project access: `PASS`;
  - per-user project membership: `DEFERRED` theo product policy;
  - `include_non_resolved` chỉ nằm trong Admin-scoped route.
- Không thêm speculative metrics, cursor, cache, FULLTEXT, LLM hoặc embedding.
- Giữ benchmark là fixture baseline, không diễn giải thành production SLO.
- Giữ Tests relation và live graph revision ở trạng thái deferred với điều kiện mở lại rõ ràng.

## Full validation

Đã chạy thành công qua script:

```text
./scripts/validate-search-phase3.sh
```

Các gate:

```text
cargo fmt --check                         PASS
cargo check --all-targets                 PASS
cargo test --all-targets --no-fail-fast  PASS
```

Full suite ghi nhận không có test failure. Một migration test vẫn `ignored` vì yêu cầu database isolated riêng, không phải failure.

Các regression chính đều PASS:

```text
38 unit tests
4 search_api tests
1 search_benchmark test
10 search_code tests
2 worker_watcher tests
1 worker_lifecycle test
5 graph_reconciliation tests
17 db010_auth tests
12 file_service tests
```

## Deferred decision matrix

| Capability | Status | Reason | Reopen when |
|---|---|---|---|
| Per-user project membership | DEFERRED | Chưa có product policy/schema membership | Có requirement per-user access |
| Runtime timeout injection | DEFERRED | Chưa có controlled slow DB harness ổn định | Có harness hoặc production SLO bắt buộc |
| Metrics backend | DEFERRED | Chưa có metric registry/export convention chung | Application telemetry convention được thêm |
| Production SLO/FULLTEXT | DEFERRED | Fixture benchmark chưa phải production bottleneck evidence | Có SLO + query-plan/load evidence |
| Cursor pagination | DEFERRED | Bounded top-N đủ cho MVP | Có requirement hoặc degradation evidence |
| Cache | DEFERRED | Chưa có requirement/revision-safe cache contract | Có requirement + invalidation design |
| Tests relation | DEFERRED | Chưa xác minh resolution/publication/version semantics | Có authoritative semantics + fixture |
| Live graph revision | DEFERRED | Chưa có E2E watcher → worker → reconcile → API assertion | Harness E2E ổn định |
| LLM/embedding | Not implemented | Ngoài bounded MVP | Phase semantic riêng được phê duyệt |

## Release decision

`Authenticated HTTP Search MVP`: **PASS**.

`Phase 3 bounded product API`: **PASS theo verified scope**.

`Full Phase 3 product acceptance`: **PARTIAL**. Các capability ngoài bounded MVP đã được phân loại minh bạch, không bị trình bày sai thành PASS.
