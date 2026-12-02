# Revision 7 — Hướng dẫn duy trì release và mở lại capability Phase 3 có điều kiện

> Ngày: 2026-12-01
>
> Tài liệu đối chiếu: `docs/search-code/phase-3/revision-6-rp.md`, `docs/search-code/phase-3/revision-6.md`, `docs/search-code/phase-3/README.md`.
>
> Kết luận Revision 6: **RELEASE VALIDATION PASS / AUTHENTICATED HTTP MVP VÀ BOUNDED PRODUCT API PASS THEO VERIFIED SCOPE / FULL PHASE 3 PARTIAL**.

## 1. Đánh giá Revision 6

Revision 6 đã chuyển validation từ hướng dẫn thủ công thành script dùng chung:

```text
scripts/validate-search-phase3.sh
```

Script đã chạy thành công:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --all-targets --no-fail-fast: PASS
```

Một migration test bị `ignored` vì cần database isolated riêng. Đây không phải failure, nhưng phải tiếp tục được ghi rõ trong release report.

Các capability chính vẫn PASS:

```text
Admin-scoped project access
cross-project isolation
CLI/HTTP parity
candidate/publication/version/stale policy
worker watcher filesystem/index flow
```

Trạng thái chính xác:

```text
Authenticated HTTP Search MVP: PASS
Phase 3 bounded product API: PASS theo verified scope
Full Phase 3 product acceptance: PARTIAL
```

## 2. Mục tiêu Revision 7

R7 là release-maintenance milestone. Không cần thêm feature nếu bounded Admin-scoped API vẫn đáp ứng product scope.

Mục tiêu:

```text
1. Đưa script validation vào CI/release workflow.
2. Kiểm tra script chạy đúng từ repository root và báo lỗi trung thực.
3. Giữ deferred decision matrix có owner/trigger/reopen condition rõ.
4. Kiểm tra release documentation không gọi deferred capability là PASS.
5. Chỉ mở capability mới khi trigger thực tế xuất hiện.
```

Không triển khai speculative:

```text
metrics backend
cursor pagination
cache
FULLTEXT
per-user membership
LLM/embedding
```

## 3. P0 — Tích hợp release validation vào CI

### 3.1. Script contract

` scripts/validate-search-phase3.sh` phải:

```text
- fail-fast khi một gate thất bại;
- trả exit code khác 0 khi cargo command fail;
- chạy từ repository root hoặc tự xác định root an toàn;
- không che giấu stderr/test failure;
- không mutate source/index/database ngoài setup test đã được quy định;
- in rõ từng gate PASS/FAIL;
- không báo PASS nếu command bị skip ngoài ý muốn.
```

### 3.2. CI integration

Thêm script vào CI job hiện tại theo convention repository. Không tạo pipeline riêng nếu project đã có workflow chuẩn.

CI tối thiểu phải chạy:

```bash
./scripts/validate-search-phase3.sh
```

Nếu CI không có MariaDB/test database phù hợp:

```text
job phải fail với lý do rõ;
hoặc tách static gate và database gate thành hai job được đặt tên rõ;
không đánh dấu toàn bộ validation PASS khi database gate bị skip.
```

### 3.3. CI assertions

```text
fmt failure -> job fail
check failure -> job fail
test failure -> job fail
ignored migration test -> report rõ, không coi là failure
```

Nếu thêm cache CI cho Cargo, cache chỉ là build dependency cache; không cache kết quả search/index/graph test giữa các project hoặc revision không tương thích.

## 4. P0 — Release report trung thực

Mỗi report release phải tách rõ:

```text
implemented and tested
PASS theo verified scope
DEFERRED có lý do
ignored test
blocked/environment failure
```

Không dùng các câu mơ hồ:

```text
Phase 3 complete
project authorization PASS
full production ready
```

khi report chỉ chứng minh:

```text
Admin-scoped bounded API
```

Wording chuẩn:

```text
Admin-scoped project access: PASS
Per-user membership authorization: DEFERRED
```

## 5. P0 — Deferred decision matrix maintenance

Bảng deferred phải giữ các cột:

```text
Capability
Status
Reason
Reopen when
Evidence owner/test target nếu repository có convention
```

Các condition hiện tại:

| Capability | Trạng thái | Chỉ mở lại khi |
|---|---|---|
| Per-user project membership | DEFERRED | Có product requirement/schema membership |
| Runtime timeout injection | DEFERRED | Có controlled slow DB harness hoặc SLO bắt buộc |
| Metrics backend | DEFERRED | Có telemetry registry/export convention |
| Production SLO/FULLTEXT | DEFERRED | Có SLO và query-plan/load evidence |
| Cursor pagination | DEFERRED | Có requirement hoặc degradation evidence |
| Cache | DEFERRED | Có requirement và invalidation design |
| Tests relation | DEFERRED | Có authoritative semantics và fixture |
| Live graph revision | DEFERRED | Có E2E watcher/worker/reconcile/API harness |
| LLM/embedding | Not implemented | Có semantic phase được phê duyệt riêng |

Không chuyển status chỉ vì có tài liệu kế hoạch; phải có code/test/evidence tương ứng.

## 6. P1 — Release regression policy

Mọi thay đổi vào search/API/graph/repository/middleware phải chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast
```

Regression gates cần theo dõi:

```text
401 missing token
403 authenticated non-admin
Admin route scope
cross-project result/candidate isolation
CLI/HTTP domain parity
input/path/relation/limit bounds
empty result JSON
candidate evidence
publication/version guard
stale exact filtering
related deterministic ordering
worker watcher filesystem/index flow
```

Nếu thay đổi chỉ ở docs/script, vẫn chạy shell syntax check và kiểm tra script không bị lỗi path/permission:

```bash
bash -n scripts/validate-search-phase3.sh
```

Không chạy script bằng `sh` nếu script yêu cầu Bash-specific behavior; documentation phải ghi interpreter chính xác.

## 7. P1 — Script safety và môi trường

Script validation không được:

```text
xóa database tùy ý
reset source/index ngoài test setup
restart production worker
ghi credential vào log
in DATABASE_URL đầy đủ
```

Nếu cần database test:

```text
dùng environment test rõ ràng;
redact connection string trong output;
ghi dependency MariaDB/schema trong CI docs;
cleanup test resources theo convention hiện có.
```

Không coi việc một test bị `ignored` là pass toàn bộ capability mà test đó phải chứng minh.

## 8. P2 — Quy trình mở lại deferred capability

Mỗi capability khi được mở lại phải có một kế hoạch riêng:

```text
requirement/product decision
code boundary
schema/evidence review
fixture production-path
negative/security tests
validation command
acceptance report
```

### Per-user membership

Cần:

```text
membership schema/policy
authorization service/middleware
project A/B negative tests
candidate/debug permission tests
audit update
```

### Runtime timeout

Cần:

```text
controlled slow DB/search harness
standard timeout error
cancellation/no-mutation assertion
no infinite retry test
```

### Metrics backend

Cần:

```text
application telemetry convention
bounded labels
registry/export path
counter/histogram tests
```

### FULLTEXT

Cần:

```text
production-like SLO/load evidence
query plan/rows scanned
projection checksum/index invalidation
backfill/rollback plan
CLI/HTTP parity regression
```

### Cursor/cache

Cần:

```text
product requirement
revision/authentication-bound key design
cross-project/tamper/revision tests
```

### Tests relation/live graph revision

Cần:

```text
authoritative schema/publication semantics
production-path fixture
watcher -> worker -> reconcile -> API/CLI evidence nếu live revision
```

## 9. Không thay đổi Phase 2 policy

R7 của Phase 3 không được hạ thấp verified graph policy:

```text
resolved exact cần publication/version guard
ambiguous không thành resolved
unresolved không thành resolved
stale không thành current
candidate chỉ là evidence
mọi graph/candidate query bind project_id
```

Worker watcher filesystem/index PASS vẫn không đồng nghĩa live graph publication N -> N+1 PASS.

## 10. Acceptance matrix Revision 7

| Capability | R6 | Điều kiện R7 |
|---|---|---|
| Release validation script | PASS | CI gọi script và failure propagates |
| Full regression | PASS | Giữ xanh sau mọi thay đổi |
| Authenticated HTTP search | PASS | Không regression |
| Admin authorization | PASS | Giữ wording/policy lock |
| Per-user membership | DEFERRED | Chỉ mở khi requirement/schema có |
| Cross-project isolation | PASS | Regression bắt buộc |
| CLI/HTTP parity | PASS | Regression bắt buộc |
| Input/error boundaries | PASS | Regression bắt buộc |
| Candidate/publication/stale policy | PASS | Regression bắt buộc |
| Structured observability | PASS MVP | Không log secret |
| Metrics backend | DEFERRED | Convention-driven |
| Benchmark baseline | PASS fixture | Không gọi production SLO |
| FULLTEXT | DEFERRED | Bottleneck-driven |
| Cursor pagination | DEFERRED | Requirement-driven |
| Cache | DEFERRED | Revision-safe/requirement-driven |
| Tests relation | DEFERRED | Evidence-driven |
| Live graph revision | DEFERRED | E2E harness-driven |
| LLM/embedding | Not implemented | Ngoài bounded MVP |

## 11. Thứ tự thực hiện Revision 7

```text
1. Kiểm tra `bash -n scripts/validate-search-phase3.sh`.
2. Chạy script từ repository root.
3. Tích hợp script vào CI/release workflow hiện có.
4. Xác nhận CI fail khi fmt/check/test fail.
5. Giữ deferred matrix và release wording chính xác.
6. Chạy full regression sau CI integration.
7. Kiểm tra không có secret/credential trong script output.
8. Không mở capability deferred nếu chưa có trigger.
9. Khi có trigger, tạo plan/test/evidence riêng.
10. Ghi `docs/search-code/phase-3/revision-7-rp.md`.
```

## 12. Release decision

R7 có thể nghiệm thu:

```text
Release validation: PASS
Authenticated HTTP Search MVP: PASS
Phase 3 bounded product API: PASS theo verified scope
```

Nếu script chưa được CI gọi hoặc chưa chứng minh failure propagation:

```text
Release validation script: PASS local only
CI release gate: PENDING
```

Full Phase 3 vẫn:

```text
PARTIAL
```

cho tới khi các capability product-required ngoài bounded MVP có evidence.

## 13. Kết luận

Revision 6 đã tạo release validation script và chứng minh full suite PASS. Revision 7 nên hoàn thiện release engineering, không thêm feature speculative:

```text
CI integration
failure propagation
script safety
release wording
explicit deferred matrix
regression preservation
```

Nguyên tắc cuối:

```text
PASS phải có command/evidence.
DEFERRED phải có reason/reopen condition.
Ignored test phải được ghi rõ.
Admin-only không phải per-user authorization.
Bounded product API PASS không đồng nghĩa Full Phase 3 PASS.
```
