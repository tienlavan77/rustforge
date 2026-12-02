# Revision 9 — Hướng dẫn chốt release Phase 3 theo verified scope

> Ngày: 2026-12-01
>
> Tài liệu đối chiếu: `docs/search-code/phase-3/revision-8-rp.md`, `docs/search-code/phase-3/revision-8.md`, `docs/search-code/phase-3/README.md`.
>
> Kết luận R8: **HẦU HẾT RELEASE GATES ĐÃ PASS; CHỈ CÒN REMOTE CI RUNTIME PENDING VÀ CÁC CAPABILITY NGOÀI BOUNDED MVP DEFERRED**.

## 1. Đánh giá R8

Đúng là R8 đã PASS nhiều hạng mục quan trọng. Không nên tiếp tục kéo dài Phase 3 bounded MVP chỉ vì các capability ngoài scope vẫn deferred.

Đã PASS:

```text
workflow path triggers: PASS review
MariaDB service configuration: PASS
MariaDB runtime readiness: PASS local/defined CI step
release validation script: PASS
failure propagation: PASS controlled harness
full local regression: PASS
Admin authorization: PASS
cross-project isolation: PASS
CLI/HTTP parity: PASS
candidate/publication/stale policy: PASS
structured observability MVP: PASS
benchmark baseline: PASS
```

Đang pending hoặc deferred:

```text
remote GitHub Actions runtime: PENDING
per-user membership: DEFERRED by product policy
metrics backend: DEFERRED by missing application convention
FULLTEXT: DEFERRED by no bottleneck evidence
cursor/cache: DEFERRED by no requirement
Tests relation: DEFERRED by missing semantics
live graph revision: DEFERRED by missing E2E watcher-to-API harness
LLM/embedding: not implemented by scope
```

## 2. Kết luận release phù hợp

Với scope hiện tại, có thể chốt:

```text
Release validation: PASS locally
CI workflow configuration: PASS
Failure propagation: PASS
Authenticated HTTP Search MVP: PASS
Phase 3 bounded product API: PASS theo verified scope
```

Không cần thêm code cho bounded MVP chỉ để chuyển toàn bộ tài liệu sang `Full Phase 3 PASS`.

Trạng thái tổng thể cần ghi chính xác:

```text
Phase 3 bounded product release: READY theo verified scope
Full Phase 3 extended capabilities: PARTIAL/DEFERRED
```

## 3. P0 — Xử lý remote CI runtime PENDING

Đây là gap còn lại của release engineering, không phải gap của search implementation.

### Nếu có quyền GitHub Actions

Chạy một workflow thật trên GitHub bằng:

```text
push hoặc pull request có thay đổi relevant;
```

Sau đó xác nhận:

```text
workflow được trigger;
MariaDB service healthy;
mysqladmin ping PASS;
DATABASE_URL test-only được cấp;
validation script exit 0;
fmt/check/test gates PASS;
không có credential trong log/artifact;
```

Report sau đó có thể đổi:

```text
Remote CI runtime: PASS
```

### Nếu không có quyền/chưa chạy remote

Giữ chính xác:

```text
Remote CI runtime: PENDING
Local CI-equivalent validation: PASS
```

Không coi đây là lỗi code. Chỉ không được tuyên bố remote CI đã PASS khi chưa có run thực tế.

## 4. P0 — Giữ release validation ổn định

Không thay đổi behavior đã PASS của:

```text
scripts/validate-search-phase3.sh
scripts/test-validate-search-phase3-contract.sh
```

Mỗi thay đổi vào script/workflow phải chạy:

```bash
bash -n scripts/validate-search-phase3.sh
bash -n scripts/test-validate-search-phase3-contract.sh
./scripts/test-validate-search-phase3-contract.sh
./scripts/validate-search-phase3.sh
```

Và xác nhận:

```text
fmt/check/test failure -> non-zero
fail-fast hoạt động
stderr/exit code được giữ
root resolution hoạt động
không dump DATABASE_URL/token/password
```

## 5. P1 — Chuẩn hóa release report

Report kế tiếp nên tách ba lớp:

### Bounded MVP

```text
PASS
```

Bao gồm:

```text
authenticated HTTP search
Admin-scoped authorization
CLI/HTTP parity
project/candidate isolation
publication/stale policy
bounded limits
CI/local validation
```

### Release infrastructure

```text
PASS local/configured
PENDING remote runtime nếu chưa có GitHub run
```

### Extended capabilities

```text
DEFERRED/PARTIAL
```

Bao gồm:

```text
per-user membership
metrics backend
cursor/cache
FULLTEXT
Tests relation
live graph revision
LLM/embedding
```

Không trộn ba lớp này thành một trạng thái mơ hồ.

## 6. Không mở feature deferred khi chưa có trigger

### Per-user membership

Chỉ mở khi có product requirement/schema membership.

### Metrics backend

Chỉ mở khi application có telemetry registry/export convention.

### FULLTEXT

Chỉ mở khi có production SLO và query-plan/load bottleneck evidence.

### Cursor/cache

Chỉ mở khi bounded top-N không còn đáp ứng requirement hoặc performance.

### Tests relation

Chỉ mở khi có authoritative resolution/publication/version semantics và `RelatedResult` mapping.

### Live graph revision

Chỉ mở khi có E2E harness:

```text
watcher -> worker -> reconciliation -> API/CLI search
```

### LLM/embedding

Chỉ mở trong semantic phase riêng được phê duyệt; không đưa vào bounded API core.

## 7. Regression gates phải giữ nguyên

Mọi release/search change phải giữ:

```text
401 missing token
403 non-admin
Admin route scope
cross-project result/candidate isolation
CLI/HTTP domain parity
input/path/relation/limit validation
empty result JSON
candidate evidence
publication/version/stale filtering
related deterministic ordering
worker watcher filesystem/index regression
CI failure propagation
secret-safe diagnostics
```

## 8. Acceptance matrix Revision 9

| Capability | R8 | Quyết định R9 |
|---|---|---|
| Release validation script | PASS | Giữ PASS |
| Failure propagation | PASS | Giữ controlled harness |
| CI workflow configuration | PASS | Giữ path/service/readiness review |
| Remote CI runtime | PENDING | PASS sau GitHub run thật; nếu chưa có thì giữ PENDING |
| Authenticated HTTP search | PASS | Release-ready theo scope |
| Admin authorization | PASS | Policy lock |
| Per-user membership | DEFERRED | Ngoài bounded MVP |
| Cross-project isolation | PASS | Regression bắt buộc |
| CLI/HTTP parity | PASS | Regression bắt buộc |
| Candidate/publication/stale policy | PASS | Regression bắt buộc |
| Structured observability | PASS MVP | Không secret |
| Benchmark baseline | PASS fixture | Không gọi production SLO |
| Metrics backend | DEFERRED | Convention-driven |
| FULLTEXT | DEFERRED | Bottleneck/SLO-driven |
| Cursor/cache | DEFERRED | Requirement-driven |
| Tests relation | DEFERRED | Semantics-driven |
| Live graph revision | DEFERRED | E2E-harness-driven |
| LLM/embedding | Not implemented | Ngoài bounded MVP |

## 9. Release decision R9

Nếu chỉ xét bounded MVP và local/controlled evidence:

```text
Phase 3 bounded product release: PASS
```

Nếu release policy bắt buộc GitHub Actions run thật:

```text
Phase 3 bounded product release: PASS code/configuration
Remote CI release gate: PENDING
```

Không gọi Full Phase 3 extended capabilities PASS vì các capability deferred vẫn chưa có requirement/evidence.

## 10. Thứ tự thực hiện R9

```text
1. Không sửa lại bounded search code đã PASS.
2. Giữ validation scripts và controlled harness.
3. Nếu có quyền, chạy một GitHub Actions workflow thật.
4. Kiểm tra MariaDB/readiness/log/artifact trong remote run.
5. Cập nhật report remote CI thành PASS hoặc giữ PENDING trung thực.
6. Giữ deferred matrix và reopen conditions.
7. Chạy local validation sau mọi thay đổi.
8. Chốt bounded Phase 3 release theo verified scope.
9. Chỉ mở capability deferred khi trigger product/technical xuất hiện.
```

## 11. Kết luận

R8 đã PASS phần lớn các gate cần thiết. Bước tiếp theo không phải viết thêm feature search, mà là chốt release đúng phạm vi:

```text
Bounded Admin-scoped HTTP Search: PASS
CI configuration/local validation: PASS
Remote CI runtime: PENDING nếu chưa có run thật
Extended capabilities: DEFERRED có lý do
```

Điều này đủ để phát hành bounded Phase 3 theo verified scope. Không cần tiếp tục tạo revision chỉ để biến các capability ngoài MVP thành PASS khi product chưa yêu cầu và ForgeRust chưa có evidence tương ứng.
