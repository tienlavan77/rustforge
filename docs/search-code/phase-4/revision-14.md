# Giai đoạn 4 — Revision 14
## Hướng dẫn code tiếp sau báo cáo Revision 13

> Ngày: 2026-12-02
>
> Phạm vi: triển khai **live worker mutation propagation cho tests relation**.
>
> R13 đã PASS current/stale/delete search semantics bằng database/index fixture, nhưng chưa chứng minh được watcher → job → worker → reconciliation cập nhật hoặc invalidate `code_index_tests`. R14 tập trung đúng gap này.
>
> MCP không thuộc revision này. Không tạo `src/mcp`, không thêm MCP dependency/test và không sửa MCP plan.

## 1. Đánh giá R13

R13 đã chứng minh bằng fixture thật:

```text
stale test checksum bị loại
stale source checksum bị loại
delete test endpoint không còn exact current relation
delete source endpoint không còn exact current relation
project scope và current publication guard hoạt động
```

Nhưng report cũng xác nhận:

```text
Live worker tests-relation mutation propagation: PARTIAL/DEFERRED
```

Lý do:

```text
worker production path chưa được chứng minh cập nhật snapshot tests relation sau mutation
chưa có E2E watcher -> worker -> tests relation snapshot/invalidation -> API assertion
```

Không sửa status này thành PASS bằng cách lặp lại các fixture database trực tiếp của R13.

## 2. Mục tiêu R14

Phải chứng minh ít nhất một mutation modify và một mutation delete đi qua production worker path:

```text
source/test file mutation
  -> watcher event
  -> code_index_jobs row
  -> worker claim/heartbeat/complete
  -> code_index_files update
  -> code_index_tests snapshot update hoặc invalidation
  -> reconciliation/publication metadata
  -> CodeSearchTool/HTTP/CLI search
```

Các case bắt buộc:

```text
A. live worker modify test file
B. live worker modify source file
C. live worker delete test file
D. live worker delete source file
```

Có thể triển khai A trước, sau đó B/C/D. Không claim toàn bộ live mutation nếu chỉ A chạy.

## 3. Audit production path trước khi code

Đọc implementation thật:

```text
src/worker/file_watcher.rs
src/modules/code_index/job_queue.rs
src/worker/*worker*.rs
src/modules/code_index/index_repository.rs
src/modules/code_index/graph_reconciliation.rs
src/modules/code_index/search_repository.rs
migrations/20261202000100_add_tests_relation_evidence.*
tests/worker_watcher.rs
tests/search_code.rs
```

Lập bảng stage:

| Stage | Cần xác minh |
|---|---|
| Watcher event | test/source path có được filter và enqueue không |
| Job | project/path/kind/status/lease |
| Worker parse | test file có parser/index path không |
| File row | checksum/index version mới |
| Tests relation | snapshot update hoặc invalidation được gọi ở đâu |
| Reconciliation | relation current/publication update |
| Search | stale/current result phản ánh mutation |

Nếu worker chỉ index Rust symbols/imports mà chưa gọi tests-relation update, phải thêm production path tối thiểu; không sửa test để bypass worker.

## 4. Thiết kế worker contract

### 4.1. Modify test file

Khi test file đổi:

```text
code_index_files(test_file).sha256 đổi
index_version/current metadata đổi
code_index_tests.test_sha256_snapshot được cập nhật
hoặc relation bị đánh dấu stale/non-current
publication/reconciliation hoàn tất
search không trả snapshot cũ
```

Nếu relation không cần resolve lại vì source không đổi, vẫn phải cập nhật snapshot/version hoặc invalidate relation rõ ràng.

### 4.2. Modify source file

Khi source file đổi:

```text
code_index_files(source_file).sha256 đổi
source_sha256_snapshot được cập nhật
hoặc relation bị invalidate
publication/reconciliation hoàn tất
search không trả source snapshot cũ
```

Không chỉ cập nhật test endpoint rồi bỏ qua source endpoint.

### 4.3. Delete

Theo delete contract thật của worker:

```text
file projection hard-delete hoặc current=false/stale
code_index_tests relation bị xóa/invalidate/non-current
publication metadata phản ánh mutation
search không trả deleted file như resolved/current
```

Không áp đặt tombstone nếu schema không dùng tombstone. Assertion phải theo row/status thật.

## 5. Production implementation guidance

### 5.1. Tách update/invalidation helper

Nếu logic đang rải rác, tạo helper trong code-index repository/service theo idiom hiện có, ví dụ:

```text
refresh_test_relation_evidence(project_id, file_id, checksum, index_version)
invalidate_test_relations_for_file(project_id, file_id, reason)
```

Tên hàm phải theo convention thật của codebase; không tạo API công khai không cần thiết.

Helper phải:

```text
bind project_id
bind file_id/path theo row thật
update snapshot hai phía đúng chiều
update index/publication version
xử lý modify/delete idempotent
nằm trong transaction phù hợp với index update
```

Không update `code_index_tests` bằng project/path global scan.

### 5.2. Transaction và retry

Xác định transaction boundary hiện có:

```text
file row update
symbol/index update
code_index_tests update/invalidation
graph/reconciliation metadata
```

Nếu worker retry:

```text
cùng job chạy lại không tạo duplicate relation
checksum/version update idempotent
partial failure không publication relation current
lease/retry status được giữ nguyên
```

Không publish relation current trước khi snapshot/file row update thành công.

### 5.3. Reconciliation

Trong `graph_reconciliation.rs` hoặc service được codebase dùng:

```text
relation chỉ current khi hai endpoint tồn tại/current
snapshot checksum khớp
index/publication version hợp lệ
project_id khớp
```

Không resolve tests relation bằng filename/symbol matching. Nếu test source hint ambiguous hoặc thiếu evidence:

```text
unresolved/ambiguous/stale theo contract
không chọn candidate đầu tiên
```

## 6. E2E test implementation

Mở rộng `tests/worker_watcher.rs` hoặc tạo test file riêng nếu convention phù hợp:

```text
live_worker_updates_tests_relation_after_test_modify
live_worker_updates_tests_relation_after_source_modify
live_worker_invalidates_tests_relation_after_test_delete
live_worker_invalidates_tests_relation_after_source_delete
```

Mỗi test phải:

```text
1. Tạo disposable project root qua FileService.
2. Tạo source/test fixture có relation thật.
3. Start watcher/worker production fixture.
4. Chờ initial code_index_tests relation current.
5. Ghi old checksum/index/graph version.
6. Mutate đúng một file qua FileService boundary.
7. Poll code_index_jobs theo project/path.
8. Poll worker claim/complete.
9. Poll file checksum và tests snapshot/invalidation.
10. Poll publication/reconciliation metadata.
11. Gọi CodeSearchTool hoặc HTTP/CLI.
12. Assert old evidence không còn current.
13. Assert new relation/empty result đúng contract.
```

Không dùng `sleep` cố định để kết luận thành công. Timeout diagnostic chỉ ghi:

```text
project_id
relative path
job id/status
expected/observed checksum
expected/observed index/graph version
stage name
```

Không ghi secret, DATABASE_URL, token hoặc full source.

## 7. Tách test stage để debug

Ngoài E2E tổng hợp, thêm stage assertions hoặc helper có thể xác định failure tại:

```text
watcher_enqueues_test_mutation_job
worker_updates_test_file_evidence
worker_updates_source_file_evidence
worker_invalidates_deleted_test_relation
worker_invalidates_deleted_source_relation
search_reads_current_tests_relation
```

Stage test không thay thế E2E acceptance, nhưng phải giúp phân biệt:

```text
watcher không enqueue
worker không claim
index update thiếu
relation snapshot không update
publication không tăng
search guard sai
```

## 8. Repository/search regression

Giữ các guard R13 trong `search_repository.rs`:

```text
project_id ở seed và related query
hai endpoint current
hai checksum snapshot khớp
index/publication version hợp lệ
relation row không stale/deleted
```

Không nới query để làm E2E pass. Nếu worker tạo row nhưng query loại vì version không hợp lệ, sửa publication/version transaction đúng chỗ.

`CodeSearchTool`, CLI và HTTP phải tiếp tục dùng chung domain path; không thêm SQL riêng vào adapter.

## 9. Acceptance R14

### PASS

```text
watcher event được chứng minh
job row đúng project/path
worker claim/complete PASS
file checksum mới được persist
code_index_tests snapshot update hoặc invalidation được persist
publication/reconciliation state hợp lệ
search loại old stale evidence
search trả new current relation hoặc empty result đúng contract
project isolation PASS
local full regression PASS
remote CI đúng commit PASS
```

### PARTIAL/DEFERRED

```text
fixture current/stale/delete semantics: PASS
live worker tests-relation propagation: PARTIAL/DEFERRED
```

Nếu chỉ A modify test file chạy, ghi riêng:

```text
live worker test-file modify: PASS
source modify/delete propagation: DEFERRED
```

### BLOCKED

```text
job complete nhưng tests relation snapshot không update/invalidate mà search vẫn claim current
stale/deleted relation trả resolved/current
worker path chỉ được bypass bằng direct DB update
cross-project relation leak
retry tạo duplicate relation
publication current trước index/snapshot commit
MCP bị trộn vào R14
secret xuất hiện trong diagnostic
```

## 10. Validation bắt buộc

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher --no-fail-fast -- --nocapture
cargo test --test search_code --no-fail-fast -- --nocapture
cargo test --test search_api --no-fail-fast -- --nocapture
cargo test --all-targets --no-fail-fast
./scripts/validate-search-phase3.sh
```

Nếu thêm migration/model change:

```text
chạy migration-specific test theo database convention
ghi ignored test và lý do nếu thiếu R6_ISOLATED_DATABASE_URL
```

Sau code commit:

```text
push branch riêng
xác nhận remote run headSha đúng commit R14
kiểm tra MariaDB readiness
kiểm tra worker/search/API output
ghi run ID/URL/job/conclusion
```

## 11. Deliverables

```text
docs/search-code/giai-doan-4/revision-14.md
src/modules/code_index/index_repository.rs hoặc worker update path
src/modules/code_index/graph_reconciliation.rs nếu cần
tests/worker_watcher.rs hoặc test live relation riêng
tests/search_code.rs nếu cần parity fixture
tests/search_api.rs nếu cần HTTP assertion
docs/search-code/giai-doan-4/revision-14-rp.md
```

Không tạo hoặc sửa:

```text
src/mcp/*
MCP dependency
MCP tests/acceptance
```

## 12. Thứ tự code R14

```text
1. Audit worker/index/reconciliation path hiện tại.
2. Chọn Case A modify test file làm vertical slice đầu tiên.
3. Implement snapshot update/invalidation trong production path.
4. Chạy E2E watcher -> worker -> search.
5. Thêm Case B modify source file.
6. Thêm Case C/D delete theo delete contract thật.
7. Thêm stage diagnostics và bounded polling.
8. Giữ/siết search guards nếu cần, không nới để che lỗi.
9. Chạy targeted + full local validation.
10. Commit riêng, không trộn MCP.
11. Push và xác nhận remote CI đúng SHA.
12. Viết revision-14-rp.md bằng evidence thật.
```

## 13. Kết luận

R13 đã đóng search semantics bằng fixture nhưng chưa đóng live worker propagation. R14 phải tiếp tục code đúng gap này:

```text
watcher
 -> durable job
 -> worker
 -> code_index_tests snapshot/invalidation
 -> reconciliation/publication
 -> CodeSearchTool/API/CLI
```

Chỉ claim `Live worker tests-relation mutation propagation: PASS` khi chain trên được assert bằng runtime/database evidence thật. MCP vẫn hoàn toàn ngoài phạm vi.
