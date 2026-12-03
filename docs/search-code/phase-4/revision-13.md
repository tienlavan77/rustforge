# Giai đoạn 4 — Revision 13
## Hướng dẫn code tiếp sau báo cáo Revision 12

> Ngày: 2026-12-02
>
> Phạm vi: hardening **Tests Relation stale/delete semantics** sau khi R12 đã mở current published relation.
>
> MCP không thuộc revision này. Không tạo `src/mcp`, không thêm MCP dependency/test và không sửa MCP plan.

## 1. Đánh giá R12

R12 đã triển khai được nền tảng tests relation bằng code và migration thật:

```text
migration có rollback
resolution_status/reason
source/test checksum snapshots
index_version/graph_version
production insert direction test_file_id -> source_file_id
project_id binding
SearchRequest/Repository relation=tests
RelatedResult mapping
current published relation fixture
```

R12 đã có evidence:

```text
source file -> related test file
resolution_status = resolved
checksum snapshot current
index_version current
graph_version published
project scope bound
```

Tuy nhiên report R12 ghi rõ:

```text
Stale/delete semantics: PARTIAL
Dedicated mutation tests: chưa có
```

Không đổi `PARTIAL` thành `PASS` chỉ vì current checksum guard đã PASS.

## 2. Mục tiêu R13

R13 phải chứng minh relation `tests` không trả dữ liệu cũ như current sau mutation thật:

```text
test/source mutation
  -> watcher/job/worker hoặc production update path
  -> code_index_files checksum/version đổi
  -> code_index_tests snapshot/relation update hoặc invalidation
  -> graph/publication current guard
  -> SearchRepository
  -> CodeSearchTool/HTTP/CLI
  -> stale/deleted relation bị loại
```

Các case bắt buộc:

```text
A. modify test file
B. modify source file
C. delete test file
D. delete source file
```

Rename graph publication vẫn `DEFERRED`; không mở trong R13 trừ khi có requirement riêng.

## 3. Audit code trước khi sửa

Đọc code thật hiện có trong diff R12 và các production path:

```text
migrations/20261202000100_add_tests_relation_evidence.*
src/modules/code_index/index_repository.rs
src/modules/code_index/search_repository.rs
src/modules/tools/code_search.rs
src/modules/code_index/graph_reconciliation.rs
src/worker/file_watcher.rs
src/modules/code_index/job_queue.rs
tests/search_code.rs
tests/worker_watcher.rs
```

Xác minh:

```text
code_index_tests update được gọi ở stage nào
source/test checksum lấy từ row nào
index_version tăng khi modify/delete ra sao
graph_version/publication metadata có được update không
query current guard dùng điều kiện nào
hard-delete file projection có xóa/invalidate tests relation không
```

Không viết test chỉ update trực tiếp `code_index_tests` nếu production path phải đi qua index/reconciliation. Nếu fixture database trực tiếp là convention của search tests, phải ghi rõ đó là contract fixture, không gọi là watcher E2E.

## 4. Contract mutation phải chốt trước test

### 4.1. Modify test file

Sau modify test file:

```text
test file row có checksum mới
index_version/current metadata phản ánh file mới
code_index_tests.test_sha256_snapshot được cập nhật hoặc relation bị invalidated
search không trả snapshot cũ như current
```

Nếu source target không đổi thì relation có thể giữ cùng edge identity, nhưng evidence phải có checksum/version mới.

### 4.2. Modify source file

Sau modify source file:

```text
source file row có checksum mới
source_sha256_snapshot được cập nhật hoặc relation bị invalidated
old relation không còn exact/current
new relation chỉ trả sau current publication
```

Không chấp nhận việc chỉ test checksum của test file mà bỏ qua source checksum.

### 4.3. Delete test file

Phải đọc delete contract thật trước assertion. Các behavior hợp lệ có thể là:

```text
hard-delete test file projection và relation
relation bị stale/non-current
relation giữ tombstone với reason rõ
```

Dù behavior nào, exact search cũng không được trả test file đã xóa như `resolved/current`.

### 4.4. Delete source file

Sau source deletion:

```text
source relation không còn current
related test không được trả như relation hợp lệ tới source đã xóa
publication/current guard phản ánh mutation
```

Không xóa mù toàn bộ test rows của project khác; mọi delete phải project/path scoped.

## 5. Test implementation

Mở rộng `tests/search_code.rs` bằng các test riêng, không gộp mọi failure vào một assertion lớn:

```text
tests_relation_rejects_stale_test_checksum
tests_relation_rejects_stale_source_checksum
tests_relation_disappears_after_test_delete
tests_relation_disappears_after_source_delete
tests_relation_requires_new_current_version_after_modify
```

Mỗi test phải:

```text
1. Tạo project fixture thật.
2. Tạo test/source file rows qua production index path hoặc fixture convention đã xác minh.
3. Tạo current published code_index_tests relation.
4. Gọi search và ghi baseline checksum/version.
5. Mutate đúng một file.
6. Chạy update/reconcile path tương ứng.
7. Gọi search lại.
8. Assert old relation không còn current/resolved.
9. Assert new relation hoặc empty result đúng contract.
10. Assert project isolation.
```

Không dùng `sleep` cố định cho worker flow; dùng bounded polling theo job/checksum/version/publication.

## 6. Watcher/worker E2E nếu production path hỗ trợ

Nếu R12 code đã nối tests relation vào worker/reconciliation, thêm coverage vào `tests/worker_watcher.rs` hoặc test fixture phù hợp:

```text
live_worker_updates_test_relation_after_test_modify
live_worker_invalidates_test_relation_after_test_delete
live_worker_updates_test_relation_after_source_modify
live_worker_invalidates_test_relation_after_source_delete
```

Acceptance chain phải phân biệt:

```text
watcher event
job row
worker claim/complete
file checksum update
code_index_tests snapshot/update/invalidation
graph/publication version
CodeSearchTool response
```

Nếu production worker hiện chưa xử lý `code_index_tests`, không giả vờ E2E. Ghi:

```text
current relation fixture: PASS
live mutation propagation: DEFERRED/PARTIAL
```

Sau đó phải chọn một trong hai hướng rõ ràng:

```text
implement worker/reconciliation update path
hoặc giữ capability mutation semantics PARTIAL với gap cụ thể
```

## 7. Repository/query hardening

Trong `src/modules/code_index/search_repository.rs`:

- Giữ `project_id` ở seed query và related query.
- Kiểm tra cả test/source current file rows.
- Kiểm tra snapshot checksum hai phía.
- Kiểm tra index/publication version theo migration contract.
- Không coi `resolution_status=resolved` là đủ nếu checksum/version stale.
- Không để `LEFT JOIN` làm relation thiếu file trở thành current.
- Không trả deleted target chỉ vì `code_index_tests` row còn tồn tại.
- Giữ deterministic ordering.

Trong `src/modules/tools/code_search.rs`:

```text
relation=tests
  -> repository current/stale guard
  -> RelatedResult
  -> SearchResponse
```

Không thêm logic riêng vào CLI hoặc HTTP handler.

## 8. CLI/HTTP parity tests

Bổ sung parity cho mutation states:

```text
CLI current tests relation == HTTP current tests relation
CLI stale tests relation == HTTP stale filtering
CLI deleted test relation == HTTP deleted filtering
CLI deleted source relation == HTTP deleted filtering
```

Assert cùng:

```text
path
symbol_key
relation
resolution_status/reason
sha256
index_version
graph_version
related candidates nếu có
```

Nếu HTTP fixture chưa có relation `tests`, bổ sung test qua shared domain path; không tạo HTTP SQL riêng.

## 9. Migration và data safety

Không thêm migration mới nếu field R12 đã đủ. Chỉ sửa migration/model khi test chứng minh gap thật.

Nếu cần migration bổ sung:

```text
up/down đối xứng
nullable/backfill policy rõ
row cũ thiếu snapshot không được đánh dấu resolved tự động
project scope giữ nguyên
không làm hỏng imports/calls/references/dependencies
```

Kiểm tra migration isolated test đúng convention. `ignored` vì thiếu database riêng không phải migration PASS.

## 10. Acceptance R13

### PASS

```text
stale test checksum bị loại
stale source checksum bị loại
modify test/source trả current evidence mới hoặc empty đúng contract
delete test/source không trả resolved/current
project isolation PASS
current index/publication guard PASS
CLI/HTTP parity PASS
local full regression PASS
remote CI đúng commit PASS
```

### PARTIAL/DEFERRED

```text
current published relation PASS
stale/delete mutation propagation chưa chạy qua production worker/reconciliation
```

Khi đó ghi tách:

```text
Tests relation current semantics: PASS
Tests relation live mutation semantics: PARTIAL/DEFERRED
```

### BLOCKED

```text
stale snapshot vẫn trả resolved/current
deleted file vẫn xuất hiện như current
cross-project relation leak
CLI/HTTP domain result khác nhau
relation chỉ được resolve bằng path/name matching
migration làm mất relation khác
MCP bị trộn vào R13
secret xuất hiện trong diagnostic
```

## 11. Validation bắt buộc

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test search_code --no-fail-fast -- --nocapture
cargo test --test search_api --no-fail-fast -- --nocapture
cargo test --test worker_watcher --no-fail-fast -- --nocapture
cargo test --all-targets --no-fail-fast
./scripts/validate-search-phase3.sh
```

Sau commit R13 có code:

```text
push branch riêng
xác nhận run headSha đúng commit
kiểm tra MariaDB readiness
kiểm tra migration/search/API/worker output
ghi run ID/URL/job/conclusion
```

## 12. Deliverables

```text
docs/search-code/giai-doan-4/revision-13.md
src/modules/code_index/index_repository.rs nếu cần update path
src/modules/code_index/search_repository.rs
tests/search_code.rs
tests/search_api.rs
tests/worker_watcher.rs nếu có live worker path
docs/search-code/giai-doan-4/revision-13-rp.md
```

Không tạo hoặc sửa:

```text
src/mcp/*
MCP dependency
MCP tests/acceptance
```

## 13. Thứ tự code R13

```text
1. Audit R12 mutation/update/delete path.
2. Viết test stale test checksum trước.
3. Viết test stale source checksum.
4. Viết test delete test file.
5. Viết test delete source file.
6. Sửa production index/reconciliation path tối thiểu để test pass.
7. Hardening SearchRepository current/version/checksum guards.
8. Thêm CLI/HTTP parity cho current/stale/delete states.
9. Chạy targeted và full local validation.
10. Commit riêng, không trộn MCP.
11. Push và xác nhận remote CI đúng SHA.
12. Viết revision-13-rp.md bằng evidence thật.
```

## 14. Kết luận

R12 đã đóng current published tests relation. R13 phải đóng hoặc phân loại chính xác phần còn thiếu:

```text
current relation: PASS
stale checksum: cần test
modify propagation: cần test
file delete propagation: cần test
CLI/HTTP mutation parity: cần test
```

Không lặp lại closure documentation và không mở MCP. R13 là revision code hardening cho stale/delete semantics của tests relation trên ForgeRust thật.
