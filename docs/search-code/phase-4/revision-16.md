# Giai đoạn 4 — Revision 16
## Hướng dẫn code tiếp sau báo cáo Revision 15

> Ngày: 2026-12-02
>
> Phạm vi: sửa **production lifecycle resolve và duy trì `code_index_tests`** sau khi R15 đã bổ sung parser target hint nhưng live worker vẫn không tạo relation.
>
> R15 không PASS worker relation creation. Báo cáo xác nhận parser đã nhận `#[forgerust_test = "src/auth.rs"]`, nhưng relation không xuất hiện trong thời gian polling. R16 phải sửa ordering, persistence và retry/reconciliation trong production path.
>
> MCP không thuộc revision này. Không tạo `src/mcp`, không thêm MCP dependency/test và không sửa MCP plan.

## 1. Đánh giá R15

R15 đã đạt:

```text
Rust parser nhận #[forgerust_test = "..."]
TestCandidate giữ target_hint thật từ attribute
relation direction test_file_id -> source_file_id
project scope và checksum guard vẫn được giữ
endpoint invalidation helper vẫn hoạt động
search fixture current/stale/delete tiếp tục PASS
```

Nhưng capability chính chưa đóng:

```text
Worker initial tests relation creation: DEFERRED
Live worker tests-relation mutation propagation: DEFERRED
```

## 2. Root cause production đã xác định

### 2.1. Resolve chỉ xảy ra trong transaction của test-file job

Trong `src/modules/code_index/index_repository.rs`, flow hiện tại là:

```text
replace_file(test file)
  -> insert code_index_files(test)
  -> insert symbols/facts
  -> for TestCandidate:
       resolve_test_source(target_hint)
       nếu source row chưa tồn tại -> None
       không tạo relation
  -> facts_changed
  -> commit
```

`resolve_test_source` chỉ đọc `code_index_files` tại thời điểm transaction đó. Watcher/worker không bảo đảm source job luôn commit trước test job. Vì vậy nếu test job chạy trước source job:

```text
source row chưa tồn tại
-> relation không được insert
-> không có pending candidate để retry
-> source job hoàn tất sau cũng không tạo lại relation
```

Đây là race/order gap, không phải lỗi search query.

### 2.2. Insert hiện tại chưa idempotent

Flow hiện tại dùng `INSERT INTO code_index_tests` khi test candidate resolve được. R16 phải kiểm tra và sửa:

```text
re-index test cùng checksum không tạo duplicate
retry job không tạo duplicate
source re-index không tạo duplicate
old relation không giữ status resolved sau target thay đổi
```

Không dùng `INSERT` một cách đơn lẻ để che lifecycle. Phải chọn upsert hoặc delete/rebuild theo transaction contract thật của schema.

### 2.3. Candidate không được lưu để deferred resolution

`TestCandidate` chỉ tồn tại trong `ScannedFile.parse_result` và bị mất sau `replace_file`. Khi target chưa có, production path không còn evidence để thử lại sau source indexing.

R16 phải chọn một contract rõ ràng:

```text
A. persist test target evidence trong code_index_tests/edge-candidate table rồi reconcile sau
hoặc
B. sau mỗi source indexing, re-index/re-resolve test files có target hint phù hợp
hoặc
C. xây relation trong một reconciliation stage đọc evidence đã persisted
```

Không được chọn C nếu không có nơi lưu target hint. Không dùng filename/basename/symbol matching thay cho evidence.

## 3. Mục tiêu R16

Đóng vertical slice sau:

```text
source/test file watcher event
  -> durable jobs
  -> worker index file
  -> persist authoritative test target evidence
  -> deferred/ordered resolver
  -> idempotent code_index_tests upsert
  -> facts_changed/reconciliation
  -> graph/publication current
  -> search relation=tests
```

Acceptance tối thiểu phải chứng minh:

```text
initial worker indexing tự tạo relation dù source/test job order khác nhau
re-index cùng input không duplicate relation
modify test/source không để relation resolved với snapshot cũ
retry/reconcile sau target xuất hiện tạo relation
```

Sau khi initial lifecycle PASS mới tiếp tục bật live modify/delete. Nếu mutation vẫn chưa hoàn thiện, báo cáo phải tách rõ:

```text
worker initial relation creation: PASS
worker mutation propagation: PARTIAL/DEFERRED
```

## 4. Audit bắt buộc trước khi sửa

Đọc implementation thật và ghi kết quả trong report R16:

```text
src/modules/code_index/index_repository.rs
src/modules/code_index/graph_reconciliation.rs
src/modules/code_index/model.rs
src/modules/code_index/file_scanner.rs
src/worker/index_worker.rs
src/worker/file_watcher.rs
src/modules/code_index/job_queue.rs
migrations/20261202000100_add_tests_relation_evidence.*
tests/worker_watcher.rs
```

Xác minh bằng code/database:

| Stage | Câu hỏi |
|---|---|
| Job ordering | initial/rebuild jobs có thứ tự cố định không |
| Test evidence | target hint được lưu ở đâu sau `replace_file` |
| Source indexing | source job có gọi relation resolver không |
| Reconciliation | `reconcile_tables` có xử lý `code_index_tests` không |
| Upsert identity | schema có unique key cho project/test/source/name không |
| Publication | relation index/graph version được cập nhật cùng revision nào |
| Retry | job retry có chạy lại relation resolution không |
| Delete | relation bị stale/hard-delete trước endpoint delete thế nào |

Không suy ra behavior từ tên hàm. Mọi kết luận phải đối chiếu source code và row database.

## 5. Thiết kế production contract

### 5.1. Persist authoritative target evidence

Parser phải tiếp tục chỉ tạo candidate khi có attribute thật:

```rust
#[forgerust_test = "src/auth.rs"]
#[test]
fn register_test() {}
```

Target hint phải được lưu dưới dạng evidence project-scoped. Có thể dùng một trong các cách phù hợp schema hiện có:

```text
code_index_tests row unresolved với target path/evidence
bảng edge candidate hiện có nhưng edge_type tests phải được schema hỗ trợ
bổ sung cột/bảng migration nếu thực sự cần
```

Nếu cần migration:

```text
up/down đối xứng
project_id bắt buộc
target hint không tự biến thành resolved
row cũ thiếu evidence không backfill resolved
```

Không dùng `code_index_tests.source_file_id` giả hoặc `0` để giữ target hint.

### 5.2. Deferred resolution sau source indexing

Khi source file xuất hiện sau test file, production path phải có cách retry bounded:

```text
test job lưu target evidence unresolved
source job commit code_index_files
source job/reconciliation tìm test evidence cùng project có target hint exact
resolve đúng source file id
upsert relation resolved
facts_changed/publication
```

Query phải bind ít nhất:

```text
project_id
target hint/path
```

Không scan hoặc resolve sang project khác. Không chọn candidate đầu tiên nếu target evidence trùng/ambiguous.

### 5.3. Idempotent relation identity

Xác định identity thật trước khi code. Nếu schema không có unique key, thêm migration phù hợp hoặc dùng transaction-safe delete/upsert.

Contract cần đạt:

```text
same project + same test endpoint + same source endpoint + same test evidence
  -> một relation logical duy nhất
```

Khi test source thay đổi:

```text
old evidence không còn hợp lệ
-> stale/non-current hoặc relation bị xóa theo contract
new evidence chỉ được resolved sau target verification
```

Khi source checksum thay đổi:

```text
source_sha256_snapshot không được giữ current giả
```

## 6. Vị trí code nên sửa

### 6.1. `index_repository.rs`

Tách các bước rõ ràng, theo idiom hiện có:

```text
persist_test_candidates(...)
resolve_test_relations_for_target(...)
upsert_test_relation(...)
invalidate_test_relations(...)
```

Tên cuối cùng phải theo convention codebase; không cần public API nếu chỉ dùng nội bộ.

`replace_file` phải bảo đảm:

```text
file projection và test evidence cùng transaction
relation current chỉ sau source/test checksum đã tồn tại
facts_changed sau mọi mutation relation
```

Không return sớm trước khi xử lý candidate/evidence nếu checksum file unchanged nhưng pending unresolved relation vẫn cần retry. Nếu giữ fast path, phải chứng minh pending relation không bị bỏ qua.

### 6.2. `graph_reconciliation.rs`

Nếu reconciliation là nơi phù hợp để deferred resolve, thêm branch `tests` dựa trên evidence persisted:

```text
load project files
load unresolved/ambiguous test evidence
resolve exact target hint trong cùng project
0 candidate -> unresolved
1 candidate -> resolved
>1 candidate -> ambiguous + candidate evidence
update snapshots/version/status atomically
```

Không resolve tests relation bằng:

```text
basename
symbol name
path similarity
first candidate
```

`counts()` phải quyết định rõ có tính tests relation hay không; không làm thay đổi meaning của counters hiện có nếu API/report đang phụ thuộc vào chúng.

### 6.3. `index_worker.rs`

Sau `replace_file`, flow reconciliation hiện có phải thực sự chạy đủ để relation được publish. Kiểm tra:

```text
process_once -> replace_file -> queue complete
run_until_idle -> process_reconciliation_once
```

Nếu `process_once` chỉ complete file job còn reconciliation chỉ chạy khi queue rỗng, test phải chờ đúng graph job/publish state; không coi file row là relation PASS.

Nếu source indexing cần trigger deferred relation, gọi production helper trong transaction/flow phù hợp, không chèn SQL trong test.

## 7. E2E test R16

Sửa `tests/worker_watcher.rs` để không direct INSERT `code_index_tests`.

### Case A — Test job trước source job

Cố định hoặc tạo job order để chứng minh race thật:

```text
1. tạo project root
2. tạo test fixture có target hint exact
3. tạo source fixture
4. start worker hoặc enqueue order được kiểm soát
5. chờ cả hai code_index_files rows
6. chờ code_index_tests row do production path tự tạo
7. assert resolved/current/checksum/version/publication
```

Nếu watcher luôn enqueue source trước test một cách bất biến, thêm test unit/integration cho deferred resolution bằng job order controlled; không claim race coverage từ timing ngẫu nhiên.

### Case B — Idempotent retry

```text
requeue/re-index cùng test fixture
chờ job complete
SELECT COUNT(*) relation logical identity
assert count = 1
assert snapshot không quay về revision cũ
```

Nếu không có failure injection, ghi retry atomicity là `PARTIAL`, nhưng happy-path duplicate prevention vẫn phải test.

### Case C — Modify test/source

Chỉ bật test live sau khi Case A PASS:

```text
modify test file
-> old relation stale hoặc new current evidence

modify source file
-> source snapshot mới hoặc relation non-current
```

Mỗi assertion phải kiểm tra:

```text
job id/status
old/new checksum
resolution_status/reason
test/source snapshot
index_version/graph_version
search relation=tests
```

### Case D — Delete

Giữ delete contract thật của repository:

```text
delete test/source qua FileService
-> invalidate trước hard-delete projection
-> search không trả resolved/current tới endpoint đã xóa
```

Không yêu cầu tombstone nếu schema không dùng tombstone.

## 8. Search/API hardening

Giữ nguyên guard R13/R14 trong `search_repository.rs`:

```text
project_id ở mọi query
hai endpoint current
snapshot checksum hai phía
index/publication version
resolution_status/reason
```

Không nới search query để relation unresolved được trả như resolved.

`CodeSearchTool`, CLI và HTTP tiếp tục dùng chung `SearchRequest/SearchResponse`; không thêm SQL riêng cho R16.

## 9. Validation và evidence

Chạy tối thiểu:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher --no-fail-fast -- --nocapture
cargo test --test search_code --no-fail-fast -- --nocapture
cargo test --test search_api --no-fail-fast -- --nocapture
cargo test --all-targets --no-fail-fast
./scripts/validate-search-phase3.sh
```

R16 report phải ghi riêng:

```text
parser target hint
source-before-test/test-before-source order
initial relation auto-creation
relation logical count after retry
modify test
modify source
delete test/source
CLI/HTTP parity
ignored tests và lý do
remote CI exact head SHA/run/job/conclusion
```

Không ghi:

```text
DATABASE_URL
JWT secret
password/token
credential URI
full source fixture không cần thiết
```

## 10. Acceptance R16

### PASS

```text
worker tự tạo code_index_tests từ authoritative target evidence
relation tạo được bất kể source/test job order hợp lệ
không duplicate sau re-index/retry
checksums hai endpoint current
publication/index/graph version hợp lệ
project isolation PASS
modify/delete behavior đúng contract
search/API/CLI parity PASS
local regression PASS
remote CI đúng commit PASS
```

### PARTIAL/DEFERRED

```text
parser target hint: PASS
search fixture semantics: PASS
initial worker relation creation: PASS nếu E2E không direct INSERT
initial relation creation: PARTIAL nếu chỉ chạy khi source order thuận lợi
retry atomicity: PARTIAL nếu chưa có failure injection
modify/delete propagation: DEFERRED nếu initial lifecycle chưa PASS
rename graph publication: DEFERRED
MCP: OUT OF SCOPE
```

### BLOCKED

```text
direct INSERT trong live acceptance
relation mất vĩnh viễn khi test job chạy trước source job
duplicate relation sau retry
resolved relation không có exact target evidence
stale/deleted endpoint vẫn current
cross-project leak
publication current trước relation/file commit
MCP bị trộn vào R16
secret xuất hiện trong diagnostic
```

## 11. Thứ tự code R16

```text
1. Xác nhận bằng code/schema identity và race order.
2. Quyết định nơi persist target evidence.
3. Implement deferred resolver hoặc source-triggered retry trong production path.
4. Implement idempotent upsert/unique identity.
5. Thêm test controlled source-before/test-before ordering.
6. Thêm retry/re-index duplicate assertion.
7. Chạy lại modify/delete live sau initial creation PASS.
8. Giữ nguyên search guards và CLI/HTTP domain path.
9. Chạy targeted + full validation.
10. Commit scope R16 riêng, không trộn MCP.
11. Push branch riêng và xác nhận remote CI đúng SHA.
12. Viết `revision-16-rp.md` bằng evidence thật.
```

## 12. Kết luận

R15 đã chứng minh parser có target hint nhưng chưa chứng minh production relation lifecycle. R16 phải sửa gap ordering/persistence/idempotency:

```text
persist authoritative test evidence
 -> deferred exact target resolution
 -> idempotent code_index_tests upsert
 -> worker/reconciliation publication
 -> current search relation
```

Không sửa bằng cách bỏ `#[ignore]`, direct INSERT trong live test, hoặc nới current guard. MCP vẫn hoàn toàn ngoài phạm vi.
