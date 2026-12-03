# Giai đoạn 4 — Revision 21
## Hướng dẫn code tiếp sau báo cáo Revision 20

> Ngày: 2026-12-02
>
> Phạm vi: chốt production indexing boundary bằng test có thể quan sát được, tách khỏi vấn đề capture stderr của child worker; sau đó mới dùng live worker để xác nhận watcher/job wiring.
>
> R20 **chưa nghiệm thu được**. stderr pipe đã có nhưng vẫn không thu được `replace_tests_count`, affected rows hoặc terminal evidence đủ để chứng minh relation insert.
>
> MCP không thuộc revision này. Không tạo `src/mcp`, không thêm MCP dependency/test và không sửa MCP plan.

## 1. Trả lời nghiệm thu R20

```text
R20 chưa PASS.
```

Đã PASS:

```text
parser boundary: tests_count=1, target_hint exact
file rows: PASS
stderr capture/harness: implementation PARTIAL
search fixture: PASS
```

Chưa PASS:

```text
worker runtime parsed_tests_count: chưa có
replace_file runtime tests_count: chưa có
relation insert affected rows: chưa có
code_index_tests row do production worker: chưa có
```

Vì vậy không thể kết luận SQL insert lỗi hay candidate bị mất trước `replace_file`. R21 phải tạo evidence ở boundary có kiểm soát thay vì tiếp tục sửa dựa trên timeout.

## 2. Đổi chiến lược R21: hai acceptance bổ sung nhau

### Acceptance A — production indexing boundary

Gọi đúng code production dùng để index một `ScannedFile`/job, không viết lại SQL relation:

```text
fixture bytes
 -> ParserRegistry production
 -> parse_scanned_file
 -> index_repository::replace_file
 -> code_index_tests row
```

Acceptance A trả lời:

```text
replace_file có tạo pending/resolved relation không?
```

### Acceptance B — live worker wiring

Giữ test subprocess watcher/worker:

```text
FileService::write_file
 -> watcher
 -> code_index_jobs
 -> worker process_once
 -> code_index_files
```

Acceptance B trả lời:

```text
watcher có enqueue đúng job và worker có complete đúng job không?
```

Không dùng Acceptance B để suy đoán lỗi SQL nếu không quan sát được boundary. Không dùng Acceptance A để claim watcher E2E PASS.

## 3. Export boundary production tối thiểu nếu cần

R21 audit visibility hiện tại. Nếu `index_job` hoặc `replace_file` private khiến test không thể gọi production boundary, chọn cách ít thay đổi nhất:

```text
pub(crate) helper trong crate test
integration test dùng public service hiện có
unit test ở module index_repository gọi replace_file
```

Không copy/paste implementation vào test. Không tạo test-only relation insertion.

Có thể thêm helper trả diagnostic typed, ví dụ:

```text
IndexOutcome {
  path,
  tests_count,
  pending_count,
  resolved_count,
  index_version,
}
```

Nhưng helper phải gọi cùng `replace_file` và transaction production; không có SQL relation riêng.

## 4. Acceptance A — test production `replace_file`

Tạo test tại module phù hợp hoặc integration test dùng production API.

### Fixture

```rust
pub fn register() {}
```

```rust
#[forgerust_test = "src/auth.rs"]
#[test]
fn register_test() {}
```

Parse bằng `ParserRegistry::with_supported_languages()` và assert:

```text
path = tests/auth.rs
tests_count = 1
test_name = register_test
target_hint = src/auth.rs
```

### Flow source-before-test

```text
1. tạo project + metadata thật
2. production index source bằng replace_file
3. production index test bằng replace_file
4. query code_index_tests
5. assert đúng một logical row resolved
```

### Flow test-before-source

```text
1. tạo project + metadata thật
2. production index test bằng replace_file
3. assert một pending row
4. production index source bằng replace_file
5. assert cùng logical row chuyển resolved
```

Không direct `INSERT code_index_tests` ở bất kỳ bước nào.

## 5. Acceptance A — observability bắt buộc

Sau mỗi `replace_file`, query/assert:

```text
code_index_files row
code_index_tests row count
pending/resolved status
source_file_id
 target_path_hint
test/source checksum snapshot
index_version
```

Nếu row thiếu, test phải fail tại boundary với thông tin:

```text
parsed_tests_count
candidate name/target hint
replace result Ok/Err
project_id/path
```

Nếu `replace_file` trả `Ok` nhưng candidate hợp lệ không tạo pending/resolved row, đó là production bug cần sửa ngay. Không coi là test fixture issue.

Nếu trả `Err`, assert lỗi không bị worker swallow; sửa error propagation sau đó.

## 6. Sửa production insert theo kết quả Acceptance A

### Nhánh A1 — production boundary `tests_count=0`

Sửa data path:

```text
parse_scanned_file -> ScannedFile.parse_result.tests
```

Kiểm tra:

```text
ParserRegistry runtime
path support
ParseResult mapping
clone/ownership khi truyền ScannedFile
```

Không sửa SQL relation trước khi `tests_count=1` ở boundary.

### Nhánh A2 — `tests_count=1`, source tồn tại, row thiếu

Sửa `replace_file`:

```text
candidate target_hint Some
resolve_test_source exact project/path
resolved INSERT/UPSERT chạy
transaction commit
```

Query phải tạo resolved row với source checksum thật.

### Nhánh A3 — `tests_count=1`, source chưa tồn tại, pending row thiếu

Sửa pending branch:

```text
test_file_id
project_id
test_name
target_path_hint
resolution_status='unresolved'
resolution_reason='target_not_indexed'
test_sha256_snapshot
```

`source_file_id` phải NULL; không dùng zero ID.

### Nhánh A4 — pending có, source index xong nhưng chưa resolved

Sửa source-trigger exact path:

```text
same project_id
same target_path_hint
source checksum
same logical row update
facts_changed/publication contract
```

Không tạo duplicate row thay cho update pending row.

## 7. Idempotency phải test bằng production boundary

Sau khi hai ordering cases chạy:

```text
re-run replace_file test cùng checksum
re-run replace_file source cùng checksum
```

Assert:

```text
logical relation count = 1
source_file_id stable
snapshot không quay về cũ
```

Unique key R17 phải được kiểm tra trên database test. Nếu `ON DUPLICATE` không conflict do identity thực tế khác, sửa migration/query theo schema thật; không chỉ ghi implementation PASS.

## 8. Acceptance B — live worker wiring

Sau khi Acceptance A PASS, live test mới cần assert:

```text
FileService write source/test
job project/path/source_checksum đúng
worker job status=completed
code_index_files checksum đúng
```

Nếu Acceptance A PASS nhưng live worker vẫn không tạo relation:

```text
worker không gọi production boundary đúng
worker dùng binary/config khác
job bị skip/failed hoặc checksum superseded
```

Khi đó lỗi là worker wiring, không phải relation insert SQL.

Live test phải đọc job terminal row:

```text
id
project_id
path
event_type
status
attempts
source_checksum
error_message nếu failed
```

Không dùng `jobs=1` làm bằng chứng completed.

## 9. Publication/search sau khi hai boundary rõ ràng

Chỉ sau Acceptance A resolved row và Acceptance B job wiring PASS mới kiểm tra:

```text
code_graph_reconciliation_jobs completed
code_index_metadata status='ready'
graph_index_version=index_version
```

Sau đó gọi shared search:

```text
relation=tests
include_non_resolved=false
```

Assert current relation có:

```text
test/source path
resolution_status
checksum snapshots
index_version
graph_version
```

Search guard không được nới để che production lifecycle.

## 10. Mutation vẫn chưa mở trước prerequisite

R21 chưa acceptance modify/delete. Giữ các test downstream ignored/deferred nếu initial boundary chưa PASS:

```text
modify test
modify source
delete test/source
```

Chỉ chuyển sang R22 khi tối thiểu đạt:

```text
Acceptance A source-before-test PASS
Acceptance A test-before-source PASS
Acceptance A idempotency PASS
Acceptance B worker job wiring PASS
```

Nếu A PASS nhưng B chưa PASS, ghi riêng:

```text
production relation insert: PASS
worker wiring: BLOCKED
live relation creation: DEFERRED
```

## 11. Validation bắt buộc

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher --no-fail-fast -- --nocapture
cargo test --test search_code --no-fail-fast -- --nocapture
cargo test --test search_api --no-fail-fast -- --nocapture
cargo test --all-targets --no-fail-fast
./scripts/validate-search-phase3.sh
```

R21 report phải ghi bảng:

| Boundary | Result |
|---|---|
| parser production | tests_count/name/target_hint |
| replace_file source-before-test | pending/resolved row |
| replace_file test-before-source | pending -> resolved row |
| idempotent re-index | logical count |
| worker job wiring | job terminal status |
| publication | metadata/job |
| search | current relation |

Không chấp nhận report chỉ có `stderr captured` hoặc `relation missing`.

## 12. Acceptance R21

### PASS

```text
production replace_file tạo pending/resolved row
source-before-test PASS
test-before-source PASS
idempotent re-index không duplicate
worker job wiring completed đúng path
publication/search current đúng contract
```

### PARTIAL/DEFERRED

```text
production boundary PASS nhưng live worker wiring BLOCKED
initial relation PASS nhưng mutation DEFERRED
publication/search chưa kiểm chứng dù relation row đã có
```

### BLOCKED

```text
production boundary không tạo row dù tests_count=1
replace_file trả Ok nhưng candidate bị mất
job completed nhưng production boundary không được gọi
worker job failed/skip bị coi là PASS
relation direct INSERT trong test
stale/deleted relation trả current
MCP bị trộn vào R21
secret xuất hiện trong diagnostic
```

## 13. Thứ tự code R21

```text
1. Xây Acceptance A gọi production indexing boundary.
2. Chạy source-before-test và test-before-source.
3. Sửa đúng nhánh A1/A2/A3/A4 theo observed result.
4. Assert idempotent re-index.
5. Chạy Acceptance B để xác minh watcher/job wiring.
6. Verify publication/search.
7. Chưa mở mutation nếu prerequisite chưa PASS.
8. Chạy targeted/full validation.
9. Commit scope R21 riêng, không trộn MCP.
10. Push branch riêng và xác nhận remote CI đúng SHA.
11. Viết `revision-21-rp.md` bằng boundary evidence.
```

## 14. Kết luận

R20 chưa nghiệm thu vì stderr capture không thay thế được boundary evidence. R21 phải tách hai câu hỏi:

```text
A. Production replace_file có tạo relation không?
B. Live worker có gọi đúng production path không?
```

Khi A và B đều PASS, mới có cơ sở chuyển sang mutation. Không tiếp tục đoán qua timeout, không direct relation INSERT, không nới search guard và không mở MCP.
