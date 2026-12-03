# Giai đoạn 4 — Revision 4
## Hướng dẫn chỉnh sửa sau báo cáo Revision 3

> Ngày hướng dẫn: 2026-12-02
>
> Đối chiếu: `revision-3.md`, `revision-3-rp.md`, `tests-relation-schema-audit.md`.
>
> Kết luận R3: **Live graph modify và delete đã PASS theo verified scope**; **tests relation semantics DEFERRED**; **rename graph publication chưa xác minh**; **remote CI report vẫn ghi BLOCKED/PENDING nhưng cần kiểm tra lại bằng access thực tế trên đúng commit**.

## 1. Đánh giá Revision 3

### Đã đạt

R3 đã đóng Case B — delete target bằng fixture production path:

```text
FileService delete_file với checksum thật
-> durable delete job
-> worker xử lý
-> target projection bị hard-delete theo contract hiện tại
-> current edge biến mất
-> graph version tăng
-> CodeSearchTool không trả target deleted như resolved/current
```

Các kết luận có thể giữ:

```text
Watcher filesystem/index flow: PASS
Live graph modify target: PASS
Live graph delete target: PASS
Tests relation direction/project scope: PASS audit
Tests relation semantics: DEFERRED
```

R3 cũng đã phân biệt đúng filesystem rename regression với graph rename publication. Không dùng rename test hiện có để claim graph lifecycle PASS.

### Chưa đủ để đóng phần còn lại

```text
Live graph rename publication chưa có E2E evidence
Tests relation semantics thiếu publication/version/checksum/RelatedResult contract
Remote CI Phase 4 chưa có run ID/URL/SHA trong report
Code changes vẫn còn working tree chưa commit/push
```

Không mở FULLTEXT, cursor/cache, embedding hoặc LLM trong R4.

## 2. P0 — Xác minh và cập nhật Remote CI đúng commit

### 2.1. Không giữ thông tin môi trường đã lỗi thời

Report R3 ghi:

```text
Môi trường hiện tại không có `gh` hoặc GitHub runtime access
```

Trước khi tiếp tục, phải kiểm tra lại trực tiếp:

```bash
gh auth status
gh workflow list --repo tienlavan77/rustforge
git remote -v
git status --short --branch
```

Session/repository đã từng có access và push-triggered workflow thành công, vì vậy không được lặp lại trạng thái cũ nếu môi trường hiện tại đã thay đổi.

### 2.2. Commit trước khi gọi remote PASS

Remote evidence phải trỏ tới commit chứa đúng thay đổi R3/R4:

```text
branch đúng
headSha đúng
run ID/URL thật
job URL thật
conclusion thật
```

Không dùng:

```text
run Phase 3
run của commit khác
local validation thay cho remote run
workflow YAML thay cho runtime evidence
```

Manual `workflow_dispatch` trả 403 không phải lý do để bỏ qua push-triggered run nếu push trigger hoạt động. Nếu chưa có run đúng SHA thì status vẫn là `PENDING/BLOCKED`.

### 2.3. Evidence tối thiểu

Remote report phải ghi:

```text
MariaDB readiness PASS
validation script PASS
fmt/check/test PASS
worker_watcher output
ignored migration test nếu có
run ID/URL/job URL
head SHA
conclusion
```

Nếu job PASS thì failure artifact bị skip là đúng; không ghi đó là thiếu evidence.

## 3. P0 — Commit boundary và kiểm tra thay đổi R3

Working tree hiện được report là có:

```text
src/modules/files/service.rs
tests/worker_watcher.rs
```

Trước commit phải đọc diff đầy đủ:

```bash
git diff -- src/modules/files/service.rs tests/worker_watcher.rs
git diff --check
cargo fmt --check
```

Xác minh diff chỉ gồm:

```text
FileService parent-directory behavior cần thiết cho production/test boundary
live modify/delete graph harness
fixture lifecycle và bounded polling
checksum/version/publication assertions
```

Kiểm tra riêng delete implementation:

```text
checksum thật được dùng để delete
project/path scope không bị bỏ
hard-delete behavior không làm leak edge cũ
current publication guard vẫn áp dụng
search không trả deleted target như resolved/current
```

Không commit toàn bộ working tree nếu có file ngoài phạm vi. Không push trực tiếp `main`.

Commit phải có attribution:

```text
Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
```

## 4. P1 — Quyết định có mở rename graph publication hay không

Rename là capability bổ sung, không được dùng để phủ nhận evidence modify/delete đã PASS.

### 4.1. Audit rename contract

Đọc code thật để xác định:

```text
notify rename phát ra create/remove hay event riêng
job queue deduplicate old/new path thế nào
worker cập nhật old path/new path thế nào
file projection hard-delete/stale ra sao
reconciliation target snapshot cập nhật thế nào
publication version có tăng không
SearchRepository lọc old/new edge thế nào
```

Nếu rename hiện chỉ được hỗ trợ như hai event filesystem độc lập, report phải ghi chính xác:

```text
filesystem rename: PASS
rename graph publication semantics: DEFERRED
```

Không gọi đó là atomic rename graph update nếu không có evidence.

### 4.2. Nếu mở Case C

Chỉ thêm test sau khi A/B và remote commit đã ổn định:

```text
1. Initial source -> target resolved current.
2. Ghi old path, old checksum, old graph version.
3. Rename target qua contract thật.
4. Chờ old/new job theo project/path.
5. Chờ worker xử lý cả hai trạng thái nếu contract yêu cầu.
6. Assert new path indexed/current.
7. Assert old path không còn current.
8. Assert graph publication version tăng.
9. Search trả new target path/version.
10. Search không trả old path như resolved/current.
```

Nếu rename tạo hai job riêng, phải ghi cả hai job/status. Nếu event bị gộp/deduplicate, phải ghi observed contract, không áp đặt sequence giả định.

### 4.3. Acceptance Case C

Case C chỉ PASS khi có:

```text
old/new path state được xác minh
old edge/path không còn current
new edge/path current có checksum/version thật
graph publication mutation được xác minh
search response phản ánh new path
project isolation vẫn đúng
```

Nếu một stage thiếu, giữ `DEFERRED` riêng cho rename; không hạ status modify/delete.

## 5. P1 — Tests relation tiếp tục DEFERRED

R3 không có evidence mới để mở tests relation. Giữ nguyên:

```text
Direction: test_file_id -> source_file_id — PASS audit
Project scope — PASS audit
Resolution/publication/version/checksum semantics — DEFERRED
RelatedResult/API/CLI mapping — DEFERRED
```

Không thực hiện trong R4:

```text
không thêm relation `tests` vào SearchRequest mặc định
không thêm SQL RelatedResult cho code_index_tests dựa trên FK בלבד
không tạo graph edge current từ code_index_tests
không tạo checksum/version giả
không dùng filename/symbol match thay cho authoritative relation
```

Nếu muốn mở tests relation, cần file kế hoạch riêng gồm migration/contract và được product chấp thuận trước khi code.

## 6. Validation bắt buộc

### Local regression

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher -- --nocapture
cargo test --test search_code -- --nocapture
cargo test --test search_api -- --nocapture
cargo test --all-targets --no-fail-fast
./scripts/validate-search-phase3.sh
```

Expected current baseline:

```text
worker_watcher: 4 passed sau modify/delete additions
search_code: 10 passed
search_api: 4 passed
migration isolated test có thể ignored theo contract
```

Nếu thêm rename:

```text
worker_watcher phải ghi rõ số test mới
rename graph test PASS hoặc DEFERRED
filesystem rename regression không được tính thay graph publication evidence
```

### Diagnostic policy

Failure/timeout chỉ được ghi:

```text
project_id
relative path
job id/status
expected/observed checksum
expected/observed graph version
stage name
```

Không ghi:

```text
DATABASE_URL
JWT secret
password/token
credential URI
full source content
```

## 7. Report R4

Sau chỉnh sửa tạo:

```text
docs/search-code/giai-doan-4/revision-4-rp.md
```

Report phải tách các status:

```text
Live graph modify: PASS
Live graph delete: PASS
Live graph rename: PASS hoặc DEFERRED
Tests relation direction: PASS audit
Tests relation semantics: DEFERRED
Remote CI đúng commit: PASS hoặc PENDING/BLOCKED
```

Nếu remote run được xác minh sau khi report R3 đã ghi BLOCKED, không xóa evidence cũ. Ghi correction/erratum rõ:

```text
R3 local implementation report: giữ nguyên
R4 remote verification: run đúng SHA
```

## 8. Acceptance matrix R4

| Capability | R3 status | R4 decision |
|---|---|---|
| Watcher filesystem/index | PASS | Giữ PASS |
| Live graph modify | PASS | Regression bắt buộc |
| Live graph delete | PASS | Regression bắt buộc |
| Live graph rename | DEFERRED | PASS chỉ sau E2E; nếu không giữ DEFERRED |
| Tests relation direction | PASS audit | Giữ PASS audit |
| Tests relation semantics | DEFERRED | Không mở nếu thiếu contract |
| CLI/HTTP parity | PASS existing | Không regression |
| Candidate/publication/stale policy | PASS existing | Không regression |
| Remote CI Phase 4 SHA | BLOCKED/PENDING | PASS chỉ khi run đúng commit |

## 9. Release decision rules

### R4 bounded Workstream A PASS

Có thể ghi:

```text
Live graph modify: PASS
Live graph delete: PASS
Live graph rename: PASS hoặc DEFERRED rõ lý do
Tests relation semantics: DEFERRED có schema evidence
Remote CI: PASS nếu đúng SHA
```

### R4 PARTIAL

Nếu rename hoặc remote chưa đóng:

```text
Workstream A modify/delete: PASS
Workstream A rename: DEFERRED
Tests relation: DEFERRED
Phase 4 overall: PARTIAL theo verified scope
```

Đây là kết luận hợp lệ; không cần mở semantic feature để gọi Phase 4 bounded workstream thất bại.

### BLOCKED

```text
remote run trỏ sai SHA
old rename path vẫn trả current sau rename
new path không có checksum/version evidence nhưng claim PASS
delete target trả resolved/current
cross-project leak
secret trong diagnostic
```

## 10. Thứ tự thực hiện R4

```text
1. Kiểm tra access/remote và review diff R3.
2. Commit/push đúng thay đổi modify/delete nếu chưa commit.
3. Chạy local validation.
4. Xác minh remote CI đúng SHA.
5. Audit rename contract.
6. Nếu contract đủ ổn định, thêm Case C rename; nếu không, ghi DEFERRED.
7. Chạy lại full regression.
8. Xác minh remote CI cho commit có rename nếu rename được implement.
9. Viết revision-4-rp.md với từng status riêng.
```

## 11. Kết luận

R3 đã chứng minh được hai mutation quan trọng trên ForgeRust:

```text
modify target -> graph publication mới: PASS
 delete target -> current graph loại target: PASS
```

R4 không được mở rộng claim quá evidence. Việc cần làm tiếp là xác minh remote CI đúng commit và quyết định rename graph publication có đủ contract để triển khai hay nên giữ `DEFERRED`. Tests relation vẫn chưa đủ semantics authoritative và phải tiếp tục giữ `DEFERRED`.
