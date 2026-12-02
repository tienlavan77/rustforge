# Phase 3 Revision 7 — Release Engineering Report

Ngày: 2026-12-01

## Đã triển khai

- Tích hợp release validation vào workflow CI:
  - `.github/workflows/phase3-search.yml`
  - chạy trên push/PR khi source, tests, migrations hoặc validation script thay đổi.
- CI tạo MariaDB 11.8 service, cấu hình test environment và chạy đúng script release.
- Script `scripts/validate-search-phase3.sh` được harden:
  - tự xác định repository root từ vị trí script;
  - chạy được từ repository root hoặc thư mục khác;
  - `set -euo pipefail` fail-fast;
  - in rõ từng gate `format/check/tests` PASS/FAIL;
  - giữ nguyên stderr và exit code lỗi;
  - không in DATABASE_URL/credential;
  - không reset source, index hoặc worker production.
- Giữ release wording chính xác: Admin-scoped access là PASS; per-user membership là DEFERRED.
- Giữ deferred decision matrix với reason và trigger mở lại cho timeout runtime, metrics, FULLTEXT, cursor, cache, tests relation, live graph và LLM/embedding.

## Validation

- `bash -n scripts/validate-search-phase3.sh`: PASS
- Chạy script từ `/tmp` để xác nhận root resolution: PASS
- `cargo fmt --check`: PASS
- `cargo check --all-targets`: PASS
- `cargo test --all-targets --no-fail-fast`: PASS

Full suite không có failure. Một migration test tiếp tục `ignored` vì yêu cầu database isolated riêng; không tính là PASS capability migration đó.

## Acceptance matrix

| Capability | R7 status | Evidence |
|---|---|---|
| Release validation script | PASS | Root-safe script, fail-fast gates |
| CI release gate | PASS configured | GitHub Actions workflow with MariaDB service |
| Failure propagation | PASS by shell contract | `set -euo pipefail` + gate exit propagation |
| Admin-scoped authorization | PASS | Existing 401/403/admin tests |
| Per-user membership | DEFERRED | No product requirement/schema |
| Cross-project isolation | PASS | API/search candidate tests |
| CLI/HTTP parity | PASS | Domain parity regression |
| Input/error boundaries | PASS | Search API boundary tests |
| Candidate/publication/stale policy | PASS | Search/graph regression |
| Structured observability | PASS MVP | Bounded fingerprint logs |
| Metrics backend | DEFERRED | No application telemetry convention |
| Benchmark baseline | PASS fixture | Environment and percentile report |
| FULLTEXT | DEFERRED | No production bottleneck/SLO evidence |
| Cursor pagination | DEFERRED | No requirement |
| Cache | DEFERRED | No requirement/revision-safe contract |
| Tests relation | DEFERRED | Semantics not verified |
| Live graph revision | DEFERRED | No E2E watcher→worker→reconcile→API harness |
| LLM/embedding | Not implemented | Outside bounded MVP |

## Release decision

`Release validation`: **PASS**.

`Authenticated HTTP Search MVP`: **PASS**.

`Phase 3 bounded product API`: **PASS theo verified scope**.

`Full Phase 3 product acceptance`: **PARTIAL**. Deferred capability chỉ được mở lại khi có requirement/evidence tương ứng; không có deferred item nào được trình bày thành PASS.
