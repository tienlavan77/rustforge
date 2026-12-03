# Giai đoạn 4 — Revision 3
## Hướng dẫn chỉnh sửa sau báo cáo Revision 2

> Ngày hướng dẫn: 2026-12-02
>
> Đối chiếu: `revision-2.md`, `revision-2-rp.md`, `tests-relation-schema-audit.md`.
>
> Kết luận R2: **Live graph publication E2E PASS cho Case A — modify target**; **tests relation semantics DEFERRED**; **Case B — delete target DEFERRED**; remote CI trong report R2 ghi `BLOCKED/PENDING` nhưng phải kiểm tra lại trên đúng commit Phase 4.

## 1. Đánh giá Revision 2

### Đã đạt

R2 đã xử lý đúng root cause của harness:

```text
FileService::write_file resolve parent trước khi `src/` tồn tại
```

Đã có các chỉnh sửa hợp lý:

```text
FileService tạo parent directory qua boundary chính thức
fixture tạo project root trước khi spawn worker
fixture có module graph evidence rõ
checksum mutation dùng expected_sha
publication poll đọc graph_version thật
diagnostic không in secret
```

Case A đã có runtime evidence thật:

```text
initial resolved import current
modify target qua FileService
watcher event
code_index_jobs
worker claim/index/complete
reconciliation
publication current
new checksum
new graph_version
CodeSearchTool trả target mới
```

Vì vậy có thể ghi:

```text
Live graph revision E2E — Case A modify: PASS
```

Không được mở rộng kết luận này thành delete/rename hoặc toàn bộ lifecycle khi chưa chạy các case tương ứng.

### Chưa đủ để đóng Revision 1–2 hoàn chỉnh

```text
Case B delete target chưa có evidence
Tests relation semantics vẫn thiếu publication/version/checksum/RelatedResult contract
Remote CI report R2 chưa trỏ tới run thật của commit Phase 4
Các thay đổi code R2 hiện còn working tree chưa commit/push
```

## 2. P0 — Hoàn thiện Case B delete target

### 2.1. Không giả định delete behavior

Trước khi viết assertion, đọc code thật để xác định delete contract:

```text
watcher tạo job status nào cho remove
worker đánh dấu file deleted/stale hay hard-delete
symbol/import rows bị xóa, tombstone hay giữ snapshot
reconciliation tạo edge non-current/stale hay loại bỏ edge
SearchRepository lọc theo current/publication như thế nào
```

Không yêu cầu một status cụ thể nếu code/schema chưa quy định. Assertion phải khớp behavior thật và ghi evidence row.

### 2.2. Kịch bản delete bắt buộc

Dùng fixture đã PASS ở Case A hoặc tạo fixture tương đương:

```text
1. Có resolved current import từ source đến target.
2. Ghi target path, old checksum, old graph/index publication.
3. Delete target qua FileService boundary hoặc filesystem path được test contract cho phép.
4. Chờ đúng durable delete job của project/path.
5. Chờ worker claim và complete/fail theo contract.
6. Assert target file/index state sau delete.
7. Assert reconciliation/publication state sau delete.
8. Gọi CodeSearchTool/HTTP/CLI search.
9. Assert target deleted không trả như resolved/current.
10. Nếu có stale/tombstone/candidate, assert status/reason thật.
```

### 2.3. Acceptance Case B

Case B chỉ PASS khi có đủ:

```text
delete event/job được ghi nhận
worker xử lý delete
index/file state phản ánh delete
publication hoặc current guard phản ánh mutation
search không trả target deleted như current/resolved
project scope vẫn đúng
```

Nếu delete event không đi qua watcher nhưng explicit enqueue là contract chính thức, report phải ghi rõ:

```text
explicit delete path: PASS
watcher delete path: DEFERRED
```

Không trộn hai loại evidence.

## 3. P1 — Giữ tests relation ở DEFERRED, không mở migration tùy tiện

Schema audit R2 tiếp tục xác nhận:

```text
Direction: test_file_id -> source_file_id — PASS audit
Project scope — PASS audit
Resolution/publication/version/checksum semantics — chưa có
RelatedResult direction/API mapping — chưa có
```

Do đó không thực hiện các thay đổi sau trong R3:

```text
không thêm `tests` vào relation filter mặc định
không trả tests trong `related` như current/resolved
không tạo graph publication giả cho code_index_tests
không tạo checksum snapshot giả
không map test relation vào RelatedResult bằng tên file/symbol
không dùng FK tồn tại để claim graph semantics đã hoàn chỉnh
```

Nếu product bắt buộc tests relation, cần một plan riêng trước migration:

```text
contract direction
publication/version model
checksum snapshot
stale/delete semantics
RelatedResult shape
CLI/HTTP parity
authorization/project isolation
```

R3 chỉ ghi decision `DEFERRED` có căn cứ; không mở scope.

## 4. P0 — Đối chiếu và sửa trạng thái Remote CI

Report R2 ghi:

```text
`gh` không được cài và không có runtime credential/access
```

Trạng thái này phải được kiểm tra lại trước khi chấp nhận report, vì repository/session hiện đã có GitHub CLI authentication và Phase 3 từng có push-triggered run thành công.

Không dùng run Phase 3 để chứng minh Phase 4. Sau khi commit code/test R2/R3:

```text
1. Push đúng branch/commit Phase 4.
2. Xác nhận workflow run có `headSha` đúng commit.
3. Chờ job completed.
4. Kiểm tra MariaDB readiness.
5. Kiểm tra fmt/check/test và worker watcher output.
6. Ghi run ID/URL/job URL/conclusion.
7. Ghi test ignored, nếu có.
```

Manual dispatch HTTP 403 không phủ định push-triggered evidence. Nhưng nếu chưa có run đúng SHA thì status phải là:

```text
Remote CI runtime: PENDING/BLOCKED
```

Không ghi PASS chỉ từ local test.

## 5. P0 — Commit boundary và working tree

Tại thời điểm lập hướng dẫn, working tree có thay đổi:

```text
src/modules/files/service.rs
tests/worker_watcher.rs
```

Trước khi commit:

```bash
git diff -- src/modules/files/service.rs tests/worker_watcher.rs
git diff --check
cargo fmt --check
```

Xác nhận diff chỉ chứa:

```text
FileService parent-directory fix cần thiết cho fixture/production boundary
live graph harness và assertions
fixture lifecycle/polling/diagnostic liên quan
```

Không commit các thay đổi ngoài scope chỉ vì đang nằm trong working tree. Không push trực tiếp `main`; dùng branch Phase 4 riêng hoặc branch được user cho phép.

Commit message phải kết thúc bằng:

```text
Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
```

## 6. Validation sau Case B

### Targeted tests

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher -- --nocapture
cargo test --test search_code -- --nocapture
cargo test --test search_api -- --nocapture
```

### Full regression

```bash
cargo test --all-targets --no-fail-fast
./scripts/validate-search-phase3.sh
```

Expected minimum evidence:

```text
worker_watcher: 4 tests nếu Case B được thêm và rename regression vẫn giữ
search_code: existing suite không regression
search_api: existing suite không regression
migration isolated test có thể ignored theo contract
```

Nếu Case B bị ignored hoặc fail:

```text
ghi root cause và stage
không gọi delete graph revision PASS
giữ Case A PASS độc lập
```

## 7. Cập nhật report R2 và tạo report R3

Không sửa status R2ย้อนหลัง bằng cách xóa evidence cũ. Có thể thêm một erratum rõ ràng nếu remote status đã được xác minh sau đó:

```text
R2 local implementation evidence
R3 remote verification evidence
```

Tạo report:

```text
docs/search-code/giai-doan-4/revision-3-rp.md
```

Report R3 phải có:

```text
Case A modify status và old/new checksum/version
Case B delete status và observed file/edge/publication state
Tests relation vẫn DEFERRED với schema audit
branch/commit/SHA
local validation commands/results
remote run ID/URL/job/SHA/conclusion
ignored/failing tests
final Phase 4 status
```

## 8. Acceptance matrix R3

| Capability | R2 status | R3 target | Điều kiện |
|---|---|---|---|
| Watcher filesystem/index | PASS | PASS | Regression giữ nguyên |
| Live graph — modify target | PASS | PASS | Không regression |
| Live graph — delete target | DEFERRED | PASS hoặc DEFERRED | Evidence delete thật |
| Live graph — rename target | Existing watcher PASS | Chưa mặc định mở | Chỉ mở sau A/B |
| Tests relation direction | PASS audit | PASS audit | Migration/repository evidence |
| Tests relation semantics | DEFERRED | DEFERRED | Thiếu publication/version/checksum/response contract |
| CLI/HTTP parity | PASS existing | PASS | Không thay đổi contract |
| Remote CI runtime | BLOCKED/PENDING in R2 | PASS hoặc PENDING | Run đúng Phase 4 SHA |

## 9. Release decision rules

### R3 PASS theo bounded workstream

Có thể ghi:

```text
Live graph modify: PASS
Live graph delete: PASS
Tests relation semantics: DEFERRED có lý do
Remote CI Phase 4 commit: PASS
```

### R3 PARTIAL/DEFERRED

Nếu delete hoặc remote chưa có evidence:

```text
Live graph modify: PASS
Live graph delete: DEFERRED/PARTIAL
Tests relation semantics: DEFERRED
Remote CI: PENDING/BLOCKED
Phase 4 Workstream A: PARTIAL
```

### BLOCKED

```text
delete target vẫn trả resolved/current
old stale edge không bị lọc
remote run trỏ sai SHA
cross-project leak
secret trong diagnostic
report claim full live lifecycle PASS khi chỉ Case A chạy
```

## 10. Thứ tự thực hiện R3

```text
1. Đọc delete contract trong watcher/worker/index/reconciliation/repository.
2. Implement Case B delete bằng fixture thật và bounded polling.
3. Assert file/index/edge/publication/search state.
4. Giữ tests relation DEFERRED; không thêm migration.
5. Kiểm tra diff và commit boundary.
6. Chạy targeted + full local validation.
7. Push đúng branch/commit Phase 4.
8. Theo dõi remote GitHub Actions tới completed.
9. Ghi run ID/URL/SHA và ignored tests.
10. Viết revision-3-rp.md bằng evidence thật.
```

## 11. Kết luận

R2 đã đạt một mốc quan trọng: **live graph publication sau modify target đã được chứng minh trên ForgeRust thật**. R3 không cần mở semantic feature mới; chỉ cần hoàn thiện delete lifecycle, xác minh remote CI đúng commit và giữ tests relation ở trạng thái `DEFERRED` cho đến khi có contract authoritative.
