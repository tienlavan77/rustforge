# Revision 10 — Hướng dẫn chốt Phase 3 Bounded Release

> Ngày: 2026-12-02
>
> Tài liệu đối chiếu: `docs/search-code/phase-3/revision-9-rp.md`, `docs/search-code/phase-3/revision-9.md`, `docs/search-code/phase-3/README.md`.
>
> Kết luận R9: **BOUNDED MVP VÀ LOCAL RELEASE VALIDATION PASS / FULL PHASE 3 EXTENDED CAPABILITIES PARTIAL/DEFERRED**.

## 1. Đánh giá R9

R9 đã kiểm tra đầy đủ các gate local và controlled failure:

```text
validation script syntax: PASS
controlled failure propagation: PASS
root resolution from /tmp: PASS
secret-safe output: PASS
git diff --check: PASS
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --all-targets --no-fail-fast: PASS
```

Bounded MVP đã PASS:

```text
Authenticated HTTP search
Admin-scoped authorization
CLI/HTTP domain parity
Cross-project result/candidate isolation
Candidate/publication/version/stale policy
Bounded query/limit/relation/path validation
Structured observability không log secret
Local release validation
```

## 2. Agent phải xử lý Remote GitHub Actions

Remote GitHub Actions là trách nhiệm xử lý của agent trong release workflow, không phải việc đẩy ngược cho người dùng tự đoán hoặc tự chạy. Repository public và đã push chỉ là điều kiện cần; agent vẫn phải kiểm tra và trigger workflow thật khi môi trường có quyền GitHub phù hợp.

Phân biệt rõ:

```text
Public repository
  -> source/workflow có thể xem theo visibility policy

CI workflow configuration
  -> file YAML được review/cấu hình đúng

Local CI-equivalent validation
  -> script và cargo gates chạy trên môi trường hiện tại

Remote GitHub Actions runtime
  -> GitHub-hosted runner thực thi workflow và có run ID/URL/log
```

### Quy trình agent phải thực hiện

```text
1. Đọc workflow và xác định trigger/path filter.
2. Kiểm tra git remote đang trỏ đúng repository.
3. Kiểm tra GitHub CLI authentication/read access.
4. Nếu workflow có workflow_dispatch, trigger bằng gh workflow run.
5. Nếu chưa có workflow_dispatch, trigger bằng một commit/push phù hợp
   hoặc bổ sung workflow_dispatch trước khi trigger.
6. Theo dõi run tới khi completed, không chỉ tạo run.
7. Đọc job/log và xác nhận MariaDB, validation, fmt/check/test.
8. Ghi run ID/URL, conclusion và mọi test bị ignored/failure vào report.
```

Lệnh kiểm tra/trigger tùy workflow hiện tại:

```bash
gh auth status
gh workflow list
gh run list --workflow phase3-search.yml --limit 5
```

Nếu workflow đã có `workflow_dispatch`:

```bash
gh workflow run phase3-search.yml --ref main
gh run watch <run-id> --exit-status
```

Nếu workflow chưa có `workflow_dispatch`, agent phải dùng push/PR có thay đổi khớp `paths`, hoặc chỉnh workflow để thêm trigger thủ công rồi mới trigger. Không được tuyên bố remote runtime PASS chỉ vì YAML tồn tại hoặc vì local script PASS.

### Bằng chứng bắt buộc

Chỉ đổi `Remote GitHub Actions runtime` thành `PASS` khi có:

```text
workflow run thật
MariaDB service healthy
validation script exit 0
fmt/check/test output
run ID hoặc URL/log tương ứng
```

Nếu agent không có GitHub credential/quyền trigger hoặc không thể truy cập remote run, phải báo đúng:

```text
Remote runtime: BLOCKED/PENDING — GitHub access unavailable
Local/configuration evidence: PASS
```

Không yêu cầu người dùng tự thực hiện thay cho việc ghi nhận rõ giới hạn môi trường.

## 3. Quyết định release R10

Có thể chốt ngay theo verified scope:

```text
Authenticated HTTP Search MVP: PASS
Phase 3 bounded product release: PASS theo verified scope
Local release validation: PASS
CI workflow configuration: PASS
```

Remote CI chỉ là một lớp xác nhận hạ tầng:

```text
Remote GitHub Actions runtime: PENDING nếu chưa có run thật
```

Nếu product release policy không bắt buộc phải có remote run trước khi phát hành, trạng thái này không chặn bounded release. Nếu release policy bắt buộc, chỉ phần remote gate còn pending; không cần mở thêm code search feature.

## 4. P0 — Giữ bounded release không regression

Mọi thay đổi sau R9 phải chạy:

```bash
bash -n scripts/validate-search-phase3.sh
bash -n scripts/test-validate-search-phase3-contract.sh
./scripts/test-validate-search-phase3-contract.sh
./scripts/validate-search-phase3.sh
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast
```

Regression gates:

```text
401 missing token
403 authenticated non-admin
Admin route/project scope
cross-project result/candidate isolation
CLI/HTTP domain parity
input/path/relation/limit validation
empty result JSON
candidate evidence
publication/version/stale filtering
related deterministic ordering
worker watcher filesystem/index flow
CI failure propagation
secret-safe diagnostic output
```

Không cần viết lại bounded search/API behavior đã PASS.

## 5. P0 — CI workflow evidence nếu cần đóng remote gate

Nếu cần đóng riêng remote gate, phải có một GitHub Actions run thực tế từ:

```text
push/PR khớp path trigger
hoặc workflow_dispatch nếu workflow hỗ trợ
```

Kiểm tra trong run:

```text
MariaDB service healthy
mysqladmin ping PASS
migration/setup PASS
DATABASE_URL chỉ là test environment
validation script PASS
fmt/check/test PASS
failure không bị che
log/artifact không chứa credential
```

Nếu chưa có quyền/không có run trong session:

```text
Remote runtime: PENDING
Local/configuration evidence: PASS
```

Không cần đưa GitHub token vào source hoặc trao token cho search tool để hoàn thiện code.

## 6. Extended capabilities không mở tự động

Giữ nguyên deferred matrix:

| Capability | Status | Chỉ mở lại khi |
|---|---|---|
| Per-user membership | DEFERRED | Có product requirement/schema và negative tests |
| Runtime timeout injection | DEFERRED | Có controlled slow DB harness hoặc SLO bắt buộc |
| Metrics backend | DEFERRED | Có telemetry registry/export convention |
| Production SLO/FULLTEXT | DEFERRED | Có SLO, load và query-plan bottleneck evidence |
| Cursor pagination | DEFERRED | Có requirement hoặc bounded top-N degradation |
| Cache | DEFERRED | Có requirement và revision-safe invalidation design |
| Tests relation | DEFERRED | Có authoritative resolution/publication semantics và fixture |
| Live graph revision | DEFERRED | Có E2E watcher → worker → reconcile → API/CLI harness |
| LLM/embedding | Not implemented | Semantic phase riêng được phê duyệt |

Không chuyển status thành PASS chỉ vì đã có kế hoạch hoặc report mô tả capability.

## 7. Không làm trong R10

```text
- không thêm FULLTEXT speculative;
- không thêm cursor/cache speculative;
- không thêm per-user membership khi chưa có requirement;
- không biến local validation thành remote runtime claim;
- không biến watcher filesystem/index PASS thành live graph publication PASS;
- không mở LLM/embedding;
- không thay đổi graph resolution policy.
```

## 8. Acceptance matrix R10

| Capability | R9 status | Quyết định R10 |
|---|---|---|
| Bounded HTTP Search MVP | PASS | Release-ready theo verified scope |
| Local release validation | PASS | Giữ regression |
| CI workflow configuration | PASS | Giữ configuration review |
| Controlled failure propagation | PASS | Giữ harness |
| Remote GitHub Actions runtime | PENDING | Chỉ PASS sau run thật |
| Admin-scoped authorization | PASS | Policy lock |
| Cross-project isolation | PASS | Regression bắt buộc |
| CLI/HTTP parity | PASS | Regression bắt buộc |
| Candidate/publication/stale policy | PASS | Regression bắt buộc |
| Structured observability | PASS MVP | Không log secret |
| Per-user membership | DEFERRED | Product-driven |
| Metrics backend | DEFERRED | Convention-driven |
| FULLTEXT | DEFERRED | SLO/bottleneck-driven |
| Cursor/cache | DEFERRED | Requirement-driven |
| Tests relation | DEFERRED | Semantics-driven |
| Live graph revision | DEFERRED | E2E-harness-driven |
| LLM/embedding | Not implemented | Ngoài bounded MVP |

## 9. Thứ tự thực hiện R10

```text
1. Không sửa bounded search/API code đã PASS.
2. Giữ validation scripts và controlled harness.
3. Nếu release policy bắt buộc remote CI, chạy một GitHub Actions run thật.
4. Ghi run ID/URL/log evidence khi có.
5. Nếu chưa có run thật, giữ Remote CI PENDING trung thực.
6. Chạy local validation sau mọi thay đổi.
7. Giữ deferred matrix và reopen conditions.
8. Chốt Phase 3 bounded release theo verified scope.
9. Chỉ mở capability deferred khi có requirement/evidence riêng.
```

## 10. Release decision

R10 được nghiệm thu theo scope hiện tại khi ghi:

```text
Release validation: PASS locally
CI workflow configuration: PASS
Controlled failure propagation: PASS
Authenticated HTTP Search MVP: PASS
Phase 3 bounded product release: PASS theo verified scope
Remote GitHub Actions runtime: PENDING nếu chưa có run thực tế
Full Phase 3 extended capabilities: PARTIAL/DEFERRED
```

Nếu một run GitHub Actions thật đã được tạo và toàn bộ gate pass, chỉ cập nhật:

```text
Remote GitHub Actions runtime: PASS
```

Không cần thay đổi kết luận bounded MVP.

## 11. Kết luận

R9 đã pass đủ nhiều để chốt bounded Phase 3. R10 không phải vòng viết thêm search feature; đây là vòng chốt release và phân biệt chính xác:

```text
code/search capability: PASS
local/configured CI: PASS
remote CI runtime: chỉ PASS khi có run GitHub thật
extended capabilities: DEFERRED có lý do
```

Bản public của repository không làm remote runtime tự động trở thành bằng chứng trong session hiện tại. Nhưng điều đó cũng không ngăn việc nghiệm thu và phát hành **Phase 3 bounded product API theo verified scope**.
