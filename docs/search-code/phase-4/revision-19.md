# Giai đoạn 4 — Revision 19
## Hướng dẫn code tiếp sau báo cáo Revision 18

> Ngày: 2026-12-02
>
> Phạm vi: sửa blocker duy nhất được R18 xác định: **`TestCandidate` không đi tới production `code_index_tests` insert stage khi worker chạy**.
>
> R18 đã chứng minh parser boundary PASS và file/job PASS, nhưng worker hoàn tất mà không có pending hoặc resolved relation row. R19 phải trace compiled runtime path và sửa đúng boundary này; không thêm migration/search abstraction mới.
>
> MCP không thuộc revision này. Không tạo `src/mcp`, không thêm MCP dependency/test và không sửa MCP plan.

## 1. Đánh giá R18

R18 đã có evidence:

```text
Rust parser tạo register_test + target_hint=src/auth.rs: PASS
FileService write: PASS
code_index_files source/test: PASS
worker job tồn tại/completed: PASS/PARTIAL
code_index_tests pending row: MISSING
code_index_tests resolved row: MISSING
```

First failing stage đã thu hẹp:

```text
parse_scanned_file / worker boundary
 -> replace_file(scanned.parse_result.tests)
 -> pending/resolved insert
```

R19 không được quay lại điều tra watcher, migration, search hoặc publication trước khi row relation xuất hiện.

## 2. Mục tiêu R19

Đóng một vertical slice tối thiểu:

```text
worker reads test source
 -> parse_scanned_file returns TestCandidate
 -> index_worker passes ScannedFile unchanged
 -> replace_file receives tests.len() > 0
 -> same transaction inserts pending/resolved code_index_tests
 -> source/test relation row observable
```

Sau khi row xuất hiện mới kiểm tra:

```text
source-trigger resolve
reconciliation/publication
search relation=tests
```

Nếu R19 chỉ đóng insert stage, report phải ghi:

```text
Worker production relation insert: PASS
Source-trigger/publication/mutation: PARTIAL/DEFERRED
```

## 3. Root-cause audit bắt buộc

### 3.1. Xác nhận worker đang chạy code hiện tại

R18 evidence mâu thuẫn với source path đã đọc: `replace_file` hiện có vòng lặp `scanned.parse_result.tests` để insert pending/resolved. Vì runtime không tạo row, R19 phải xác minh một trong các khả năng:

```text
worker binary được build từ source khác/stale
worker không gọi replace_file
scanned.parse_result.tests bị rỗng ở worker dù parser unit PASS
replace_file return/transaction path khác với path được audit
migration/database target khác với test harness
INSERT fail nhưng error không được quan sát
```

Không dùng log “function tồn tại” làm evidence. Đối chiếu:

```text
cargo build binary hiện tại
process command/binary path đã chạy
worker process start time
source checksum của test fixture
job event_type/status/error
```

Không ghi credential hoặc DATABASE_URL.

### 3.2. Trace từng boundary bằng bounded diagnostics

Thêm diagnostic an toàn, có thể dùng `tracing` hoặc test-observable counters/rows theo convention hiện có:

```text
index_job:
  path
  parser language/support result
  parsed_tests_count
  parsed_target_hint_present

replace_file boundary:
  path
  tests_count
  test candidate name
  target hint

relation transaction:
  pending/resolved affected rows
  transaction result
```

Không log full source. Target hint/path là metadata bounded, được phép ghi trong test diagnostic.

Nếu không muốn production log candidate details, tạo helper testable ở library boundary và unit-test returned `ScannedFile`; nhưng live acceptance vẫn phải chứng minh worker boundary nhận `tests_count > 0`.

## 4. Sửa `index_worker`/scanner boundary

Audit `src/worker/index_worker.rs`:

```rust
let scanned = parse_scanned_file(...)?;
index_repository::replace_file(scope, pool, &scanned).await?;
```

Bắt buộc giữ nguyên `ScannedFile.parse_result.tests` khi truyền sang repository. Không được:

```text
re-parse bằng parser khác trong worker
map ParseResult sang model làm mất tests
clone/chuyển đổi ParseResult nhưng bỏ field tests
gọi một repository/index function cũ không nhận ScannedFile.tests
```

Nếu cần sửa, tạo test boundary:

```text
parse_scanned_file(test fixture)
 -> ScannedFile.parse_result.tests[0]
 -> replace_file production path
 -> code_index_tests row
```

Không viết SQL relation trong test để thay thế boundary này.

## 5. Sửa `replace_file` insert stage

Trong `src/modules/code_index/index_repository.rs`, kiểm tra thực tế:

```text
for test in &scanned.parse_result.tests
```

### 5.1. Không bỏ qua candidate hợp lệ

Với candidate:

```text
name = register_test
target_hint = src/auth.rs
```

phải thực hiện một trong hai kết quả trong cùng transaction:

```text
source row tồn tại:
  resolved + source_file_id + source checksum

source row chưa tồn tại:
  unresolved + source_file_id NULL + target_path_hint
```

Nếu target hint là `Some` nhưng row không được tạo, phải trả lỗi production rõ ràng; không silently ignore.

### 5.2. Validate target hint trước insert

Giữ project confinement:

```text
target hint relative path
không absolute path
không traversal
path được chuẩn hóa theo convention index
```

Nếu invalid, status/reason phải là `unsupported`/`unresolved` theo contract hoặc job failed rõ ràng; không resolve sang path khác.

### 5.3. Kiểm tra fast path

`replace_file` hiện có early return khi checksum không đổi. R19 phải bảo đảm:

```text
same checksum + missing pending row
same checksum + pending row chưa resolve
```

không làm mất cơ hội tạo/resolve relation. Có thể tách helper xử lý pending trước early return, nhưng không tạo SQL ngoài transaction.

### 5.4. Kiểm tra table/column runtime

Không thêm migration mới trừ khi R19 chứng minh schema runtime thiếu field. Query phải chạy đúng với schema đã xác nhận R17:

```text
source_file_id nullable
target_path_hint present
unique logical identity present
```

Nếu INSERT bị lỗi, capture lỗi đã redact trong job `failed` và sửa câu SQL/column binding; không nuốt lỗi thành job completed.

## 6. Sửa error/receipt semantics nếu đang che lỗi

R18 báo job completed nhưng relation missing. R19 phải kiểm tra:

```text
replace_file result có được propagate không
index_worker có gọi queue.complete sau lỗi bị swallow không
receipt có ghi failed/skipped không
transaction commit có thực sự chứa relation insert không
```

Contract bắt buộc:

```text
relation INSERT error -> worker job failed
relation INSERT success -> row visible sau commit
row absent không thể đi kèm job completed nếu candidate hợp lệ
```

Không đổi status thành completed để làm test xanh.

## 7. Live acceptance test R19

Sửa test hiện tại trong `tests/worker_watcher.rs` thành stage assertions, vẫn không direct INSERT.

### Stage A — parser boundary

```text
ParseResult.tests.len() == 1
name == register_test
target_hint == src/auth.rs
```

### Stage B — worker job

Sau mỗi `FileService::write_file`:

```text
job row có project/path đúng
status completed
không có failed/skipped reason
```

Nếu có nhiều job do initial watcher/rebuild, chọn job có `source_checksum` khớp fixture và ghi id cụ thể.

### Stage C — relation insert

Poll cả pending và resolved:

```sql
SELECT id,source_file_id,resolution_status,resolution_reason,
       target_path_hint,test_sha256_snapshot,source_sha256_snapshot,
       index_version,graph_version
FROM code_index_tests
WHERE project_id=? AND test_file_id=? AND test_name=?
ORDER BY id DESC
LIMIT 1
```

Acceptance insert:

```text
row tồn tại
project_id đúng
target_path_hint đúng hoặc đã được clear sau resolved
test snapshot đúng
```

### Stage D — source resolution

Nếu test job chạy trước source job:

```text
pending row observable
source job completed
same logical row chuyển resolved
source_file_id đúng
source snapshot đúng
```

Không chấp nhận tạo row mới vô hạn thay vì update logical row.

### Stage E — publication/search

Chỉ sau relation row:

```text
reconciliation job completed
metadata status=ready
graph_index_version=index_version
search relation=tests trả current relation
```

## 8. Test compiled/runtime mismatch

Nếu Stage A unit PASS nhưng Stage B/C live vẫn fail, R19 phải bổ sung evidence binary:

```text
worker executable path
worker PID/start time
build/test command exact (không secret)
crate source revision/commit SHA
```

Nếu worker process dùng binary stale hoặc test harness chạy binary khác, sửa build/test setup trước khi sửa relation SQL.

Không claim source code implementation PASS khi binary runtime chưa chạy code đó.

## 9. Không mở mutation trước initial insert PASS

Các test sau vẫn giữ ignored hoặc tách riêng:

```text
modify test
modify source
delete test/source
```

Chỉ bỏ ignore khi R19 có evidence đầy đủ:

```text
parser candidate
worker job
relation row
source resolve
publication/search
```

Sau đó mới nối mutation theo thứ tự:

```text
modify test -> stale/new evidence
modify source -> stale/new evidence
delete endpoint -> no current relation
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

Nếu live test vẫn fail, `revision-19-rp.md` phải ghi:

```text
first failing boundary
actual parsed_tests_count
job id/status/error
replace_file result
relation query result
binary/runtime evidence
one concrete code location to fix next
```

Không viết lại một báo cáo chỉ có “relation missing”.

## 11. Acceptance R19

### PASS

```text
worker binary đúng source revision
parser candidate đi qua worker boundary
replace_file nhận tests_count > 0
pending/resolved row được tạo trong production transaction
relation insert errors không bị swallow
source-trigger resolve được cùng logical row
publication/search current đúng contract
live test không direct INSERT
```

### PARTIAL/DEFERRED

```text
initial relation insert PASS nhưng source-trigger chưa PASS
initial relation/publication PASS nhưng mutation chưa PASS
retry atomicity PARTIAL nếu chưa có failure injection
```

### BLOCKED

```text
parser unit PASS nhưng worker boundary tests_count=0
worker job completed dù relation INSERT error
replace_file candidate valid nhưng không có pending/resolved row
binary runtime không khớp source đang audit
relation được tạo bằng direct INSERT trong live test
stale/deleted relation trả current
MCP bị trộn vào R19
secret xuất hiện trong diagnostic
```

## 12. Thứ tự code R19

```text
1. Thêm diagnostics tại index_worker -> replace_file boundary.
2. Xác minh worker binary/runtime đúng source revision.
3. Chạy live test và xác định tests_count/job/result thực tế.
4. Sửa mất dữ liệu TestCandidate hoặc insert/error propagation.
5. Assert pending/resolved row trong production transaction.
6. Assert source-trigger cập nhật cùng logical row.
7. Assert publication/search.
8. Chỉ sau initial PASS mới bật mutation tests.
9. Chạy targeted/full validation.
10. Commit scope R19 riêng, không trộn MCP.
11. Push branch riêng, xác nhận remote CI đúng SHA.
12. Viết `revision-19-rp.md` bằng boundary evidence.
```

## 13. Kết luận

R18 đã đưa lỗi về đúng production insert stage. R19 phải đóng hoặc chặn rõ stage này:

```text
TestCandidate
 -> ScannedFile
 -> index_worker
 -> replace_file
 -> code_index_tests row
```

Không thêm migration/helper mới khi chưa chứng minh dữ liệu candidate có tới `replace_file`. Không sửa search guard, không bỏ `#[ignore]`, không direct relation INSERT và không mở MCP.
