# Giai đoạn 4 — Revision 28
## Hướng dẫn code tiếp sau báo cáo Revision 27

> Ngày: 2026-12-03
>
> Phạm vi: sửa **baseline worker relation lifecycle trong mutation fixture**. R27 chưa chạy được modify assertion vì baseline `code_index_tests` do worker tạo vẫn absent; R28 phải đóng đúng prerequisite này trước khi tiếp tục mutation.
>
> MCP không thuộc revision này. Không tạo `src/mcp`, không thêm MCP dependency/test và không sửa MCP plan.

## 1. R27 đã nghiệm thu được chưa?

### Đã PASS

```text
initial production relation qua production boundary/worker entrypoint riêng
current/stale/delete fixture semantics
FileService fixture lifecycle implementation
bounded worker drain helper implementation
existing live graph modify/delete
```

### Chưa PASS

```text
baseline relation trong live mutation fixture: chưa ổn định
modify-test mutation: DEFERRED
modify-source mutation: DEFERRED
delete test/source mutation: DEFERRED
subprocess watcher mutation: DEFERRED/BLOCKED
```

Evidence trực tiếp từ R27:

```text
worker job completes nhưng code_index_tests row absent
mutation fixture không có baseline relation row ổn định
2 mutation tests ignored
```

Kết luận:

```text
R27 chưa nghiệm thu modify mutation.
R28 không được bắt đầu bằng assertion modify; phải sửa baseline worker lifecycle trước.
```

## 2. Mục tiêu duy nhất của R28

Đóng một test baseline production worker độc lập trong đúng mutation fixture:

```text
create project/root
 -> write source/test qua FileService
 -> enqueue/process production jobs
 -> worker relation row xuất hiện
 -> relation resolved/current
 -> publication/search baseline PASS
```

Chỉ khi baseline này PASS ổn định mới chạy:

```text
FileService modify test
 -> worker mutation
 -> relation snapshot/status
```

Không claim mutation nếu baseline do direct production API riêng tạo nhưng mutation fixture worker path vẫn thiếu row.

## 3. Phân biệt hai baseline đang bị trộn

R27 đang có hai loại evidence:

### Baseline A — production worker entrypoint test

```text
process_once trực tiếp trong test
replace_file production path
relation tạo được
```

### Baseline B — mutation fixture/live worker test

```text
FileService source/test
worker-managed jobs
relation row absent
```

R28 phải xác định vì sao A PASS nhưng B FAIL. Không gộp hai baseline thành một PASS.

Bảng trace bắt buộc:

| Stage | Baseline A | Baseline B |
|---|---|---|
| Project/root | observed | observed |
| Source write/read | observed | observed |
| Test write/read | observed | observed |
| Source job ID/status | observed | ... |
| Test job ID/status | observed | ... |
| Parsed tests count | observed | ... |
| `replace_file` call | observed | ... |
| Pending/resolved row | observed | missing/... |
| Publication | observed | ... |

## 4. Root-cause audit theo thứ tự

### 4.1. Kiểm tra mutation fixture có dùng đúng production worker API

Đọc lại test và xác minh:

```text
worker test dùng đúng `index_worker::process_once` hoặc subprocess contract đã chọn
ParserRegistry đúng production registry
FileService đúng pool/database
CodeIndexScope đúng project_id
```

Không để mutation fixture gọi helper khác với R24 production worker test rồi claim cùng path.

### 4.2. Kiểm tra job event type

R24 initial relation test enqueue `rebuild` jobs. R27 mutation fixture có thể đang tạo watcher event khác:

```text
create
modify
rebuild
reconcile
```

Audit `index_worker::index_job` và `job_queue` để xác định event type nào thực sự gọi parser/index path. Với mutation acceptance:

```text
modify job phải đi qua parse_scanned_file + replace_file
rebuild job phải đi qua cùng production index path
reconcile job không được bị coi là file index job nếu không đọc source
```

Không đổi event type trong test chỉ để ép pass nếu không đúng watcher contract. Nếu explicit rebuild là production contract cho in-process test, ghi rõ.

### 4.3. Kiểm tra worker queue có claim đúng job

Sau write source/test, query từng job:

```text
project_id
path
event_type
source_checksum
status
attempts
error_message đã redact
```

Bắt buộc có final job cho cả:

```text
src/auth.rs
 tests/auth.rs
```

Nếu có nhiều job cùng path:

```text
chọn job có checksum cuối cùng
xác minh job cũ superseded không bị coi completed
```

Không dùng `jobs=1` hoặc tổng job count làm acceptance.

### 4.4. Kiểm tra `process_once` return semantics

Audit helper R25/R26/R27:

```text
process_once == true có thể là job skipped/failed/completed
process_once == false chỉ có nghĩa không claim được job tại thời điểm gọi
```

Helper phải đọc terminal status, không suy ra relation từ boolean return.

Nếu job `skipped` vì checksum unchanged:

```text
xác minh file row/relation đã tồn tại từ job trước
nếu relation chưa tồn tại, skip là production bug cần sửa
```

## 5. Instrument baseline B tại đúng boundaries

R28 phải thu được runtime values trong mutation fixture, không chỉ thêm tracing nhưng không có output:

```text
source job id/status/checksum
 test job id/status/checksum
worker parsed_tests_count cho tests/auth.rs
replace_file tests_count cho tests/auth.rs
replace result
pending/resolved relation row sau commit
```

Observer có thể là:

```text
in-process typed result
bounded test subscriber
production receipt hiện có
```

Không tạo relation SQL trong test.

Nếu worker path private, dùng cùng cách R24 đã dùng để gọi production entrypoint; không copy logic index vào mutation test.

## 6. Sửa theo first failing stage

### Nhánh A — source/test job không tồn tại

Sửa:

```text
FileService watcher enqueue
explicit production queue API
project/path scope
```

Không `INSERT code_index_jobs` trực tiếp trong test.

### Nhánh B — job tồn tại nhưng skipped/failed

Sửa đúng nguyên nhân:

```text
unsupported/excluded path
checksum superseded
FileNotFound worker read
parser error
DB/index transaction error
```

Job failed không được coi là baseline success.

### Nhánh C — job completed nhưng `parsed_tests_count=0`

Sửa:

```text
worker ParserRegistry
path/content truyền vào parser
ParseResult.tests handoff
binary/runtime path
```

Không sửa relation SQL.

### Nhánh D — parsed count = 1 nhưng `replace_file` không nhận candidate

Sửa data handoff:

```text
ScannedFile ownership/clone
ParseResult mapping
worker gọi đúng replace_file API
```

Không tạo parser thứ hai.

### Nhánh E — replace nhận candidate nhưng row absent

Sửa `index_repository`/transaction:

```text
pending/resolved branch
parameter binding
runtime schema
transaction commit
error propagation
```

R21 đã sửa binding ở production boundary, nên trước khi sửa lại phải chứng minh Baseline B dùng đúng compiled path/schema.

### Nhánh F — row tạo rồi nhưng biến mất

Audit:

```text
subsequent same-path job
invalidation_test_relations
remove_file/cleanup
clear_project
mutation fixture cleanup timing
```

Ghi row lifecycle theo timestamp; không gọi là insert missing nếu row từng tồn tại.

## 7. Baseline relation query bắt buộc

Không query chỉ theo `test_file_id/source_file_id` trước khi biết row tồn tại. Query theo project + test path + name:

```sql
SELECT e.id,e.project_id,e.test_file_id,e.source_file_id,
       e.test_name,e.resolution_status,e.resolution_reason,
       e.target_path_hint,e.test_sha256_snapshot,
       e.source_sha256_snapshot,e.index_version,e.graph_version
FROM code_index_tests e
JOIN code_index_files tf
  ON tf.id=e.test_file_id AND tf.project_id=e.project_id
WHERE e.project_id=?
  AND tf.path='tests/auth.rs'
  AND e.test_name='register_test'
ORDER BY e.id DESC
LIMIT 1
```

Expected baseline:

```text
row exists
resolution_status='resolved'
source_file_id != NULL
target_path_hint đúng hoặc clear theo contract
test snapshot == test file sha256
source snapshot == source file sha256
```

Nếu row pending:

```text
source_file_id NULL
target_path_hint='src/auth.rs'
```

thì baseline chưa current; phải chờ source-trigger hoặc fail stage, không chạy modify assertion.

## 8. Publication/search baseline

Sau khi row resolved, process reconciliation theo production flow và assert:

```text
code_graph_reconciliation_jobs completed
code_index_metadata.status='ready'
graph_index_version=index_version
```

Gọi shared search:

```text
relation='tests'
include_non_resolved=false
```

Nếu worker relation row resolved nhưng publication chưa current:

```text
worker baseline relation: PASS
publication baseline: DEFERRED/BLOCKED
mutation: chưa mở
```

Không nới search guard.

## 9. Chỉ sau baseline PASS mới mở Case A modify test

Khi Baseline B đã current ổn định:

```text
1. ghi old test checksum
2. FileService::write_file test bytes mới với expected old checksum
3. read-back checksum mới
4. tìm mutation job final checksum
5. process worker production path
6. assert test file checksum mới
7. assert relation old snapshot không current
8. assert relation snapshot mới hoặc stale theo contract
9. publication/search không trả old evidence
```

Giữ authoritative hint nếu muốn re-resolve:

```rust
#[forgerust_test = "src/auth.rs"]
#[test]
fn register_test() {
    assert!(true);
    let changed = 1;
}
```

Không bật modify source/delete trong cùng lần sửa nếu Case A chưa chạy PASS.

## 10. Subprocess scope

R28 tiếp tục tách:

```text
in-process worker baseline/mutation
subprocess watcher relation/mutation
```

Nếu Baseline B dùng in-process production `process_once`:

```text
in-process worker relation: PASS/DEFERRED theo evidence
subprocess watcher: DEFERRED/BLOCKED
```

Không lấy worker entrypoint in-process làm bằng chứng OS subprocess watcher.

## 11. Acceptance R28

### PASS prerequisite

```text
Baseline B dùng đúng production worker path
source/test jobs final completed
parsed_tests_count=1
replace_file tests_count=1
code_index_tests row xuất hiện do worker
relation resolved/current
publication/search current
```

### PASS full Case A

Ngoài prerequisite:

```text
FileService modify test read-back PASS
mutation job completed đúng checksum
relation snapshot/status transition PASS
search loại old evidence
```

### PARTIAL/DEFERRED

```text
baseline worker PASS nhưng modify test chưa chạy
modify test PASS nhưng source/delete chưa chạy
in-process PASS nhưng subprocess watcher DEFERRED/BLOCKED
retry atomicity PARTIAL nếu chưa failure injection
```

### BLOCKED

```text
baseline worker relation vẫn absent
job failed/skipped bị coi completed
parsed candidate mất giữa worker/repository
relation row chỉ do direct SQL
publication mismatch bị che bằng search guard
MCP bị trộn vào R28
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

R28 report phải ghi riêng:

```text
Baseline A vs Baseline B
source/test job IDs/status/checksum
parsed_tests_count
replace_tests_count
relation row lifecycle
publication/search baseline
Case A modify test nếu đã chạy
subprocess scope
ignored/deferred tests
```

## 13. Thứ tự code R28

```text
1. Tách Baseline A production API và Baseline B worker fixture.
2. Trace event_type/job IDs cho source/test.
3. Instrument parsed_tests_count/replace_tests_count.
4. Sửa đúng first failing stage A-F.
5. Đóng baseline relation current trong mutation fixture.
6. Verify publication/search baseline.
7. Chỉ sau baseline PASS mới chạy Case A modify test.
8. Giữ source/delete/subprocess scope riêng.
9. Chạy targeted/full validation.
10. Commit scope R28 riêng, không trộn MCP.
11. Push branch riêng và xác nhận remote CI đúng SHA.
12. Viết `revision-28-rp.md` bằng evidence thật.
```

## 14. Kết luận

R27 chưa nghiệm thu vì modify mutation chưa qua được baseline worker relation. R28 phải đóng khoảng cách giữa hai baseline:

```text
production API relation PASS
 !=
mutation fixture worker relation PASS
```

Chỉ sau khi Baseline B tạo được relation current mới có ý nghĩa đánh giá modify snapshot/status. Không direct relation SQL, không coi job/file row là relation PASS, không mở source/delete sớm và không mở MCP.
