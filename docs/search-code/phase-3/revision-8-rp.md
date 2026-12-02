# Phase 3 Revision 8 — CI Runtime and Maintenance Report

Ngày: 2026-12-01

## Đã triển khai

- Cập nhật workflow `.github/workflows/phase3-search.yml`:
  - trigger khi `src`, `tests`, `migrations`, `Cargo.toml`, `Cargo.lock`, validation script hoặc workflow thay đổi;
  - MariaDB 11.8 service với healthcheck;
  - bước readiness `mysqladmin ping` trước validation;
  - test-only `DATABASE_URL` và JWT environment;
  - chạy validation script với `pipefail` để giữ exit code;
  - upload diagnostic log chỉ khi failure và redact connection/password patterns.
- Thêm controlled shell harness `scripts/test-validate-search-phase3-contract.sh`.
  - kiểm tra `fmt`, `check`, `test` failure đều non-zero;
  - xác nhận fail-fast không chạy gate sau gate lỗi;
  - không đụng source/database thật.
- Giữ script release root-safe, fail-fast, gate output rõ và secret-safe.
- Giữ Admin-only policy, deferred matrix và không mở feature speculative.

## Validation

- `bash -n scripts/validate-search-phase3.sh`: PASS
- `bash -n scripts/test-validate-search-phase3-contract.sh`: PASS
- `./scripts/test-validate-search-phase3-contract.sh`: PASS
- Chạy validation script từ `/tmp`: PASS
- `git diff --check`: PASS
- Full local script gates:
  - `cargo fmt --check`: PASS
  - `cargo check --all-targets`: PASS
  - `cargo test --all-targets --no-fail-fast`: PASS

Remote GitHub Actions runtime chưa được chạy trong môi trường hiện tại; workflow configuration và local runtime contract đã PASS. Remote CI runtime được phân loại `PENDING` cho tới khi có run thực tế trên GitHub.

## Secret safety review

Workflow không dump environment, không echo `DATABASE_URL`, token hoặc password. Diagnostic artifact chỉ được tạo khi failure và áp dụng redaction cho URI/password patterns. Không upload source snapshot hoặc auth token.

## Acceptance matrix

| Capability | R8 status | Evidence |
|---|---|---|
| Workflow path triggers | PASS review | Includes Rust, tests, migrations, Cargo and workflow changes |
| MariaDB service configuration | PASS configured | MariaDB 11.8 + healthcheck |
| MariaDB runtime readiness | PASS local/defined CI step | `mysqladmin ping` gate |
| Release validation script | PASS | Root-safe, fail-fast, secret-safe |
| Failure propagation | PASS by controlled shell harness | `test-validate-search-phase3-contract.sh` |
| Remote CI runtime | PENDING | No remote Actions run available |
| Full local regression | PASS | Script completed all gates |
| Admin authorization | PASS | Existing 401/403 tests |
| Per-user membership | DEFERRED | No requirement/schema |
| Cross-project isolation | PASS | Search/API tests |
| CLI/HTTP parity | PASS | Domain parity regression |
| Candidate/publication/stale policy | PASS | Existing graph/search regression |
| Structured observability | PASS MVP | Bounded fingerprints, no secrets |
| Metrics backend | DEFERRED | No telemetry convention |
| Benchmark baseline | PASS fixture | Not production SLO |
| FULLTEXT | DEFERRED | No bottleneck evidence |
| Cursor/cache | DEFERRED | Requirement-driven |
| Tests relation | DEFERRED | Semantics not verified |
| Live graph revision | DEFERRED | No E2E watcher→API graph harness |
| LLM/embedding | Not implemented | Outside bounded MVP |

## Release decision

`Release validation`: **PASS locally and by controlled failure-propagation harness**.

`CI workflow configuration`: **PASS**.

`Remote CI runtime`: **PENDING** until a real GitHub Actions run is available.

`Authenticated HTTP Search MVP` và `Phase 3 bounded product API`: **PASS theo verified scope**.

`Full Phase 3 product acceptance`: **PARTIAL**; deferred capability statuses remain explicit.
