# Revision 8 — Hướng dẫn nghiệm thu CI và duy trì Phase 3 Bounded Product API

> Ngày: 2026-12-01
>
> Tài liệu đối chiếu: `docs/search-code/phase-3/revision-7-rp.md`, `docs/search-code/phase-3/revision-7.md`, `docs/search-code/phase-3/README.md`.
>
> Kết luận Revision 7: **RELEASE VALIDATION VÀ CI RELEASE GATE PASS / AUTHENTICATED HTTP MVP VÀ BOUNDED PRODUCT API PASS THEO VERIFIED SCOPE / FULL PHASE 3 PARTIAL**.

## 1. Đánh giá Revision 7

Revision 7 đã đóng release engineering:

```text
CI workflow: configured
MariaDB service: configured
release validation script: PASS
root resolution: PASS
fail-fast/exit propagation: PASS
secret-safe output: PASS
full regression: PASS
```

Các policy vẫn đúng:

```text
Admin-scoped access: PASS
per-user membership: DEFERRED
candidate/publication/stale policy: PASS
CLI/HTTP parity: PASS
cross-project isolation: PASS
```

Trạng thái chính xác:

```text
Release validation: PASS
Authenticated HTTP Search MVP: PASS
Phase 3 bounded product API: PASS theo verified scope
Full Phase 3 product acceptance: PARTIAL
```

## 2. Mục tiêu Revision 8

R8 là revision duy trì CI/release và chuẩn hóa tiêu chí mở lại deferred capability. Không cần thêm feature nếu product vẫn dùng bounded Admin-scoped API.

```text
P0. Xác nhận CI workflow thực sự chạy đúng trong PR/push.
P0. Kiểm tra database service/health/readiness và secret-safe environment.
P0. Giữ failure propagation thật, không chỉ suy ra từ shell flags.
P1. Thêm CI artifact/report khi test fail nếu convention cho phép.
P1. Giữ release/deferred wording chính xác.
P2. Chỉ mở capability deferred khi có trigger cụ thể.
```

Không triển khai speculative:

```text
per-user membership
metrics backend
cursor pagination
cache
FULLTEXT
LLM/embedding
```

## 3. P0 — CI workflow runtime validation

Report R7 xác nhận workflow đã cấu hình, nhưng R8 cần kiểm tra workflow ở mức runtime/CI evidence nếu môi trường cho phép.

### 3.1. Workflow triggers

Xác nhận workflow chỉ chạy khi relevant files thay đổi:

```text
src/**
tests/**
migrations/**
scripts/validate-search-phase3.sh
Cargo.toml
Cargo.lock
workflow file
```

Nếu workflow sử dụng path filter, bảo đảm thay đổi search tool/repository/CLI/server cũng kích hoạt job.

### 3.2. MariaDB service

Workflow phải có:

```text
MariaDB version rõ ràng
healthcheck/readiness
DATABASE_URL test-only
migration/setup step
cleanup tự động của CI service
```

Không in credential hoặc full `DATABASE_URL` trong logs.

### 3.3. Runtime evidence

Nếu có GitHub Actions access, kiểm tra một run thật:

```text
workflow started
MariaDB healthy
migration/setup completed
validation script exit 0
fmt/check/test gates PASS
```

Nếu chưa có remote run evidence, report phải phân biệt:

```text
workflow configuration: PASS review
local script validation: PASS
remote CI runtime: PENDING/DEFERRED
```

Không gọi CI runtime PASS chỉ dựa trên việc file YAML parse được.

## 4. P0 — Failure propagation test

R7 kết luận failure propagation theo shell contract. R8 nên xác minh behavior có thể quan sát:

```text
fmt failure -> non-zero
cargo check failure -> non-zero
cargo test failure -> non-zero
```

Không cần phá source chính trong CI production. Có thể kiểm tra bằng:

```text
controlled shell stub/harness riêng
hoặc review + local isolated copy
```

Không dùng test giả khiến validation script báo PASS khi một gate fail.

Các điều kiện:

```text
set -euo pipefail
exit code giữ nguyên hoặc non-zero
stderr được giữ
không chạy gate sau khi fail nếu policy fail-fast
```

Nếu chỉ xác minh bằng shell contract, report ghi:

```text
Failure propagation: PASS by script contract
Runtime failure injection: DEFERRED
```

## 5. P0 — Secret-safe CI environment

Kiểm tra workflow/script:

```text
không echo DATABASE_URL
không echo password/token
không dump environment
không ghi credentials vào artifact
log chỉ ghi gate/result metadata
```

Nếu cần debug database failure:

```text
redact hostname/user/password/token
ghi error class, không ghi connection secret
```

Test/review phải bảo đảm test fixture không dùng production credential.

## 6. P1 — CI artifact và diagnostics

Chỉ thêm artifact nếu CI convention cho phép. Artifact có thể gồm:

```text
JUnit/test summary
cargo check output đã redact
benchmark summary không chứa secret
validation gate summary
```

Không upload:

```text
DATABASE_URL
source secret
full source snapshot không cần thiết
raw auth token
```

Artifact failure phải giúp chẩn đoán test fail nhưng không biến thành data exfiltration.

## 7. P1 — Release/deferred matrix maintenance

Mỗi deferred item phải giữ:

```text
Capability
Status
Reason
Reopen when
Scope impact
Evidence owner/test target nếu có
```

Matrix hiện tại:

```text
Per-user membership: DEFERRED — chưa có product requirement/schema
Runtime timeout injection: DEFERRED — chưa có controlled slow DB harness
Metrics backend: DEFERRED — chưa có telemetry convention
Production SLO/FULLTEXT: DEFERRED — chưa có bottleneck evidence
Cursor: DEFERRED — không có requirement
Cache: DEFERRED — không có requirement/revision-safe contract
Tests relation: DEFERRED — semantics chưa verified
Live graph revision: DEFERRED — chưa có E2E harness
LLM/embedding: Not implemented — ngoài bounded MVP
```

Không chuyển status thành PASS khi chỉ có plan/documentation.

## 8. P1 — Regression scope sau CI integration

Mọi thay đổi vào search/API/CI script phải chạy:

```bash
bash -n scripts/validate-search-phase3.sh
./scripts/validate-search-phase3.sh
cargo test --all-targets --no-fail-fast
```

Regression gates:

```text
401/403/Admin route
cross-project result/candidate isolation
CLI/HTTP parity
input/path/relation/limit bounds
empty result JSON
candidate evidence
publication/version/stale filtering
related deterministic ordering
worker watcher filesystem/index flow
```

Nếu workflow thay đổi nhưng không ảnh hưởng Rust code, vẫn kiểm tra shell syntax và local validation script.

## 9. P2 — Khi nào mở lại capability deferred

### Per-user membership

Chỉ mở khi product có requirement. Cần schema, policy, middleware/service và negative tests.

### Runtime timeout injection

Chỉ mở khi có controlled slow DB/search harness hoặc production SLO bắt buộc.

### Metrics backend

Chỉ mở khi application có metric registry/export convention.

### FULLTEXT

Chỉ mở khi có production-like SLO/load/query-plan evidence và invalidation/backfill/rollback design.

### Cursor/cache

Chỉ mở khi requirement hoặc performance degradation chứng minh bounded top-N không đủ.

### Tests relation

Chỉ mở khi resolution/publication/version semantics và `RelatedResult` direction được xác minh.

### Live graph revision

Chỉ mở khi có E2E watcher → worker → reconciliation → API/CLI search fixture.

## 10. Acceptance matrix Revision 8

| Capability | R7 | Điều kiện R8 |
|---|---|---|
| Workflow configuration | PASS | Runtime trigger/path review |
| CI MariaDB service | PASS configured | Health/readiness evidence |
| Release validation script | PASS | Root/fail-fast/secret-safe giữ PASS |
| Failure propagation | PASS by shell contract | Runtime injection hoặc ghi deferred |
| Full regression | PASS | CI và local không regression |
| Admin authorization | PASS | Giữ 401/403/policy lock |
| Per-user membership | DEFERRED | Requirement/schema-driven |
| Cross-project isolation | PASS | Regression bắt buộc |
| CLI/HTTP parity | PASS | Regression bắt buộc |
| Candidate/publication/stale | PASS | Regression bắt buộc |
| Structured observability | PASS MVP | Không secret |
| Metrics backend | DEFERRED | Convention-driven |
| Benchmark baseline | PASS fixture | Không production SLO |
| FULLTEXT | DEFERRED | Bottleneck/SLO-driven |
| Cursor/cache | DEFERRED | Requirement-driven |
| Tests relation | DEFERRED | Evidence-driven |
| Live graph revision | DEFERRED | E2E harness-driven |
| LLM/embedding | Not implemented | Ngoài bounded MVP |

## 11. Thứ tự thực hiện Revision 8

```text
1. Review workflow path filters/triggers.
2. Verify MariaDB health/readiness and test-only environment.
3. Verify bash syntax/root resolution/secret-safe output.
4. Run local validation script and full regression.
5. Obtain remote CI run evidence nếu có thể.
6. Verify failure propagation by controlled harness hoặc giữ contract-only wording.
7. Add safe CI summary/artifact nếu convention cho phép.
8. Update deferred decision matrix.
9. Keep all Phase 2/search regression gates.
10. Ghi docs/search-code/phase-3/revision-8-rp.md.
```

## 12. Release decision

R8 có thể nghiệm thu:

```text
Release validation: PASS
CI configuration: PASS nếu workflow/runtime evidence đủ
Authenticated HTTP Search MVP: PASS
Phase 3 bounded product API: PASS theo verified scope
```

Nếu chưa có remote CI run:

```text
CI workflow configuration: PASS
Remote CI runtime: PENDING/DEFERRED
```

Full Phase 3 vẫn:

```text
PARTIAL
```

vì các capability ngoài bounded MVP chưa có requirement/evidence.

## 13. Kết luận

Revision 7 đã đưa release validation vào CI và harden script. Revision 8 tập trung xác minh runtime CI, MariaDB readiness, failure propagation và secret safety; không mở feature speculative.

Nguyên tắc cuối:

```text
CI YAML tồn tại không đồng nghĩa CI runtime PASS.
Shell contract không đồng nghĩa runtime failure injection PASS.
Admin-only không phải per-user authorization.
Bounded Product API PASS không đồng nghĩa Full Phase 3 PASS.
Deferred phải có reason/reopen condition.
``` 
