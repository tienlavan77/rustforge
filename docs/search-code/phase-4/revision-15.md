# Giai đoạn 4 — Revision 15
## Hướng dẫn code tiếp sau báo cáo Revision 14

> Ngày: 2026-12-02
>
> Phạm vi: triển khai **production lifecycle tạo và duy trì `code_index_tests` relation** để live worker mutation E2E có thể chạy thật.
>
> R14 đã thêm invalidation helper, nhưng report xác nhận relation fixture được tạo sau initial worker indexing nên worker không có lifecycle production để cập nhật. R15 phải xử lý nguyên nhân này, không chỉ sửa test để bỏ `ignored`.
>
> MCP không thuộc revision này. Không tạo `src/mcp`, không thêm MCP dependency/test và không sửa MCP plan.

## 1. Đánh giá R14

R14 đã đạt:

```text
current/stale/delete search semantics: PASS theo fixture
production endpoint invalidation helper: PASS implementation
existing graph modify/delete worker flow: PASS
project/checksum/index/publication guards: PASS
```

Nhưng capability chính vẫn chưa đóng:

```text
Live worker tests-relation mutation propagation: PARTIAL/DEFERRED
```

Root cause cụ thể:

```text
worker initial indexing không tự tạo code_index_tests relation từ test fixture
relation row chỉ được tạo trực tiếp sau initial indexing
mutation worker không có relation lifecycle production để update/invalidate E2E
```

Không được làm các việc sau:

```text
không bỏ `#[ignore]` để biến test thành PASS
không tạo relation trực tiếp trong test rồi claim worker propagation
không nới SearchRepository guard để làm test xanh
không gọi invalidation helper đơn lẻ là full lifecycle PASS
```

## 2. Mục tiêu R15

Bổ sung production path:

```text
Rust test source file được worker index
  -> parser/indexer nhận diện test source relation
  -> resolve test source target bằng evidence thật
  -> upsert code_index_tests
  -> snapshot checksum/version/project
  -> graph/search current relation
  -> mutation worker update hoặc invalidate relation
```

Sau đó E2E phải chạy được:

```text
initial worker indexing tạo relation current
modify test/source file
  -> watcher
  -> durable job
  -> worker
  -> code_index_files update
  -> code_index_tests snapshot update/invalidation
  -> publication/reconciliation
  -> search response
```

R15 có thể triển khai theo vertical slice:

```text
1. initial test relation creation
2. modify test endpoint
3. modify source endpoint
4. delete test endpoint
5. delete source endpoint
```

Không claim toàn bộ lifecycle nếu chỉ hoàn thành slice đầu tiên.

## 3. Audit production test-relation creation trước khi code

Đọc code thật để xác định parser và index pipeline hiện có:

```text
src/modules/code_index/*
src/modules/code_index/index_repository.rs
src/modules/code_index/graph_reconciliation.rs
src/worker/*
src/worker/file_watcher.rs
migrations/20261202000100_add_tests_relation_evidence.*
tests/worker_watcher.rs
tests/search_code.rs
```

Tìm production path hiện tại cho:

```text
file language/kind detection
Rust test module/function detection
#[test], #[tokio::test], integration test path detection
source file/test file classification
resolve_test_source
code_index_tests INSERT/UPSERT
re-index/delete transaction
```

Lập bảng evidence:

| Stage | Câu hỏi phải trả lời |
|---|---|
| Parser | parser có nhận test function/attribute không |
| File classifier | test file được phân biệt thế nào |
| Resolver | test target source resolve từ annotation/path/module thế nào |
| Index transaction | insert test relation ở repository nào |
| Worker | initial indexing gọi repository nào |
| Delete | relation cleanup/invalidation nằm ở đâu |
| Publication | relation current/version publish thế nào |

Nếu ForgeRust hiện chỉ có schema/helper nhưng chưa có parser production cho test relation, phải implement production classifier/resolver tối thiểu từ code thật; không dùng filename convention không có evidence.

## 4. Contract tạo relation

### 4.1. Evidence source

`code_index_tests` chỉ được tạo khi có evidence thật:

```text
test_file_id tồn tại trong cùng project
source_file_id tồn tại trong cùng project
resolver có target hint rõ
relation direction = test_file_id -> source_file_id
```

Không tạo relation dựa riêng vào:

```text
same basename
same symbol name
path similarity
first matching source candidate
```

Nếu có nhiều candidate:

```text
ambiguous/unresolved theo contract
không insert resolved relation
```

### 4.2. Initial indexing

Khi worker index test file lần đầu:

```text
upsert code_index_files(test file)
resolve authoritative source target
upsert code_index_tests
snapshot test/source checksum
write index_version
write graph/publication version theo transaction contract
```

Upsert phải idempotent:

```text
re-index cùng checksum không tạo duplicate
re-index checksum mới cập nhật snapshot/version
project khác không bị ảnh hưởng
```

### 4.3. Relation status

Dùng status/reason từ migration contract R12/R14:

```text
resolved chỉ khi target và evidence current
unresolved/ambiguous/stale nếu thiếu hoặc mâu thuẫn evidence
resolution_reason phải giải thích được transition
```

Không dùng `resolved` mặc định cho mọi row do parser tạo.

## 5. Integrate vào worker/index transaction

### 5.1. Initial/re-index path

Trong repository/service được worker dùng thật:

```text
1. Đọc file/project row hiện tại.
2. Parse/index symbols như flow hiện có.
3. Phát hiện test relation evidence.
4. Resolve source target bằng resolver hiện tại.
5. Upsert hoặc invalidate code_index_tests.
6. Cập nhật checksum/version snapshot.
7. Chỉ publish current sau khi transaction thành công.
```

Không gọi helper sau transaction rồi để khoảng thời gian relation current nhưng snapshot chưa commit.

### 5.2. Re-index test endpoint

Khi test file thay đổi:

```text
code_index_files.test checksum mới
code_index_tests.test_sha256_snapshot mới
source snapshot/version được kiểm tra lại
relation current hoặc stale theo evidence
```

Nếu test content không còn evidence target cũ:

```text
old relation bị stale/non-current hoặc bị xóa theo contract
new relation chỉ được upsert nếu resolver xác minh được
```

### 5.3. Re-index source endpoint

Khi source file thay đổi:

```text
source checksum/index version mới
mọi code_index_tests cùng project trỏ source file được revalidate
source snapshot cập nhật hoặc relation stale
```

Không scan global toàn database; query phải bind:

```text
project_id
source_file_id
```

### 5.4. Delete endpoint

Khi worker xử lý delete:

```text
invalidate code_index_tests trước hoặc trong cùng transaction hard-delete projection
resolution_reason rõ nếu giữ stale row
search current guard không trả relation tới endpoint deleted
```

Xử lý idempotent khi delete job retry.

## 6. Implement parser/resolver tối thiểu bằng evidence thật

Không tự đoán framework test. Audit fixture và code ForgeRust để xác định pattern được hỗ trợ.

Chỉ implement pattern có production evidence, ví dụ:

```text
Rust test module/function có attribute thật
integration test path thật
source hint/metadata thật được resolver đọc
```

Mỗi supported pattern cần:

```text
real source fixture
parser output
resolver target
code_index_tests row
checksum/version/publication evidence
integration test
```

Nếu chưa có target hint authoritative cho test source relation:

```text
giữ unresolved/deferred
không tạo resolved row bằng basename
```

## 7. Test fixture phải tạo relation qua production path

Sửa live harness trong `tests/worker_watcher.rs` để thứ tự là:

```text
1. Tạo disposable project root.
2. Tạo source file và test file có pattern parser/resolver hỗ trợ.
3. Start watcher/worker production fixture.
4. Chờ initial code_index_files rows.
5. Chờ code_index_tests row do worker tự tạo.
6. Assert relation current/checksum/version/publication.
7. Chỉ sau đó mutate file.
```

Không làm:

```text
initial worker index
-> direct INSERT code_index_tests trong test
-> claim production relation lifecycle
```

Nếu cần direct DB fixture cho unit search tests, giữ test đó riêng và đặt tên rõ là fixture search, không dùng làm live worker acceptance.

## 8. E2E cases R15

### Case A — Initial relation creation

```text
worker index test/source fixture
assert code_index_tests row tự sinh
assert direction test -> source
assert project_id
assert both checksums
assert index/graph publication current
search relation=tests trả row
```

### Case B — Modify test file

```text
modify test file qua FileService
wait watcher job
wait worker complete
assert test checksum mới
assert relation snapshot update hoặc stale/invalidation
assert search không trả snapshot cũ
assert relation current mới nếu evidence vẫn hợp lệ
```

### Case C — Modify source file

```text
modify source file
wait job/worker
assert source checksum mới
assert relation revalidated/update hoặc stale
assert search không trả source snapshot cũ
```

### Case D — Delete test/source

```text
delete endpoint qua contract thật
wait delete job/worker
assert file projection/delete state
assert relation invalidate/hard-delete/current guard
assert search không trả deleted endpoint resolved/current
```

Mỗi case phải ghi:

```text
job id/status
project_id/path
old/new checksum
old/new index/graph version
relation status/reason
search response
```

## 9. Repository/search hardening

Giữ R13/R14 guards trong `search_repository.rs`:

```text
project_id ở seed và relation query
test/source endpoint current
snapshot checksum hai phía khớp
index/publication version hợp lệ
resolution_status/reason đúng
relation row không stale/deleted
```

Không nới query vì relation chưa tự sinh. Sửa production creation lifecycle ở indexer/reconciler trước.

`CodeSearchTool`, CLI và HTTP tiếp tục dùng chung `SearchRequest/SearchResponse`; không thêm SQL riêng vào API/CLI.

## 10. Idempotency/retry tests

Vì worker có lease/retry, thêm test hoặc assertion cho:

```text
re-index cùng file không duplicate code_index_tests
retry cùng job giữ stable relation identity
partial index không publish resolved relation
expired lease retry không làm snapshot quay về cũ
project A retry không sửa relation project B
```

Nếu chưa có transaction/error injection harness:

```text
ghi capability retry atomicity là PARTIAL/DEFERRED
không claim PASS từ happy path בלבד
```

## 11. Acceptance R15

### PASS

```text
worker initial indexing tự tạo authoritative code_index_tests relation
modify test file đi qua watcher/job/worker và cập nhật/invalidate relation
modify source file đi qua watcher/job/worker và cập nhật/invalidate relation
delete test/source không trả relation resolved/current
checksums/index/publication evidence thật
project isolation PASS
retry/idempotency không duplicate relation
CLI/HTTP parity PASS
local full regression PASS
remote CI đúng commit PASS
```

### PARTIAL/DEFERRED

```text
search fixture current/stale/delete: PASS
invalidation helper: PASS
worker relation creation lifecycle: PASS hoặc PARTIAL tùy evidence
worker mutation propagation: DEFERRED nếu initial relation vẫn phải direct INSERT
```

Nếu chỉ initial creation PASS nhưng modify/delete chưa chạy:

```text
worker initial relation creation: PASS
worker live mutation propagation: PARTIAL/DEFERRED
```

### BLOCKED

```text
relation chỉ được tạo bằng direct DB INSERT trong test nhưng claim worker PASS
resolved row không có authoritative target evidence
stale/deleted relation trả current
retry tạo duplicate
cross-project leak
partial transaction publish current relation
MCP bị trộn vào R15
secret xuất hiện trong diagnostic
```

## 12. Validation bắt buộc

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher --no-fail-fast -- --nocapture
cargo test --test search_code --no-fail-fast -- --nocapture
cargo test --test search_api --no-fail-fast -- --nocapture
cargo test --all-targets --no-fail-fast
./scripts/validate-search-phase3.sh
```

Sau code commit:

```text
push branch riêng
xác nhận remote run headSha đúng commit R15
kiểm tra MariaDB readiness
kiểm tra initial relation creation và mutation output
ghi run ID/URL/job/conclusion
```

## 13. Deliverables

```text
docs/search-code/giai-doan-4/revision-15.md
src/modules/code_index/index_repository.rs
src/modules/code_index/graph_reconciliation.rs hoặc production index path
src/worker/* nếu cần nối lifecycle
tests/worker_watcher.rs
tests/search_code.rs nếu cần shared relation assertions
docs/search-code/giai-doan-4/revision-15-rp.md
```

Không tạo hoặc sửa:

```text
src/mcp/*
MCP dependency
MCP tests/acceptance
```

## 14. Thứ tự code R15

```text
1. Audit vì sao worker initial indexing không tạo code_index_tests.
2. Xác định parser/resolver pattern test relation có evidence thật.
3. Implement initial relation upsert trong production index path.
4. Thêm Case A initial worker relation creation.
5. Nối modify test/source vào snapshot update/invalidation.
6. Nối delete test/source vào invalidation/hard-delete contract.
7. Thêm idempotency/retry/project isolation assertions.
8. Chạy E2E worker -> relation -> search.
9. Chạy targeted + full local validation.
10. Commit riêng, không trộn MCP.
11. Push và xác nhận remote CI đúng SHA.
12. Viết revision-15-rp.md bằng evidence thật.
```

## 15. Kết luận

R14 đã phát hiện đúng gap: invalidation helper tồn tại nhưng production worker chưa tự tạo relation lifecycle. R15 phải sửa production path để relation được sinh từ initial indexing, sau đó mới có thể chứng minh mutation propagation:

```text
initial worker indexing
 -> authoritative code_index_tests row
 -> modify/delete worker mutation
 -> snapshot update/invalidation
 -> publication/current guard
 -> CodeSearchTool/API/CLI
```

Không bỏ qua `ignored`, không direct INSERT trong live acceptance và không mở MCP.
