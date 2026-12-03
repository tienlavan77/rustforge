# Giai đoạn 4 — Revision 20
## Hướng dẫn code tiếp sau báo cáo Revision 19

> Ngày: 2026-12-02
>
> Phạm vi: **nghiệm thu hoặc chặn dứt điểm production relation insert bằng runtime boundary evidence**.
>
> R19 chưa nghiệm thu được. Report chỉ mới thêm tracing; chưa có giá trị runtime `tests_count` từ worker/`replace_file`. R20 không mở mutation và không thêm migration/helper mới trước khi biết giá trị này.
>
> MCP không thuộc revision này. Không tạo `src/mcp`, không thêm MCP dependency/test và không sửa MCP plan.

## 1. Trả lời nghiệm thu R19

**Chưa nghiệm thu được.**

Lý do trực tiếp:

```text
parser target_hint: PASS
search fixture: PASS
file rows: PASS
code_index_tests row: MISSING
worker/replace_file tests_count runtime: CHƯA CÓ EVIDENCE
```

R19 report vẫn ghi rõ:

```text
nếu tests_count=0 -> runtime parser/binary path lỗi
nếu tests_count=1 -> insert/transaction/error propagation lỗi
```

Khi chưa biết `tests_count`, chưa thể chọn code fix đúng và chưa thể gọi worker initial relation là PASS.

## 2. Mục tiêu duy nhất của R20

R20 phải chạy đúng một lần live harness có tracing được thu thập và trả lời được:

```text
worker index_job nhận parsed_tests_count bao nhiêu?
replace_file nhận tests_count bao nhiêu?
replace_file trả Ok hay Err?
job terminal status là gì?
code_index_tests có row pending/resolved sau commit không?
```

Sau R20 chỉ có ba kết quả hợp lệ:

### Kết quả A — `tests_count = 0`

```text
worker runtime không nhận TestCandidate
```

Sửa đúng một trong:

```text
worker binary stale/không đúng source
ParserRegistry runtime khác parser unit
parse_scanned_file path/content khác fixture
ParseResult bị chuyển đổi làm mất tests
```

### Kết quả B — `tests_count = 1`, row vẫn missing

```text
candidate đã tới replace_file
relation insert/pending branch/transaction/error propagation lỗi
```

Sửa `index_repository.rs` và thêm assertion production phù hợp. Không sửa watcher/search.

### Kết quả C — row pending/resolved xuất hiện

```text
production insert stage PASS
```

Khi đó mới chuyển sang source-trigger/publication và chuẩn bị R21 cho mutation.

## 3. Cách thu thập runtime tracing

### 3.1. Không dùng tracing mơ hồ

Tracing phải chứa bounded fields đủ phân biệt boundary:

```text
project_id
path
job_id
job event_type
parsed_tests_count
parsed_test_name
parsed_target_hint
replace_tests_count
replace_result = ok/error
relation affected rows nếu có
```

Không ghi:

```text
DATABASE_URL
password/token/JWT
full source content
credential URI
```

Target hint `src/auth.rs` được phép ghi vì là relative metadata của fixture.

### 3.2. Capture được output của worker

Live test phải đưa worker log về nơi test có thể đọc/quan sát, theo convention dự án hiện có. Các cách hợp lệ:

```text
RUST_LOG + stderr capture của child process
tracing subscriber test writer
bounded in-memory diagnostic channel
```

Không chấp nhận “đã thêm tracing” nếu report không có dòng runtime hoặc giá trị tương đương.

Nếu worker child stderr đang bị bỏ qua, sửa harness để đọc stderr khi child kết thúc hoặc dùng subscriber phù hợp; không cần log full process output nếu có secret risk.

## 4. Xác minh job được chọn là job đúng

`jobs=1` chưa đủ. Live test phải lấy job theo:

```text
project_id
path
source_checksum của fixture
```

Ghi tối thiểu:

```text
job id
path
event_type
status
attempts
source_checksum
error_message nếu failed
```

Phân loại rõ:

```text
completed -> tiếp tục relation stage
skipped -> BLOCKED, ghi skip reason
failed -> BLOCKED, ghi error đã redact
pending/processing timeout -> BLOCKED, ghi worker/lease issue
```

Không gọi worker relation PASS chỉ vì `code_index_files` đã xuất hiện; row cũ hoặc job khác có thể tạo file row.

## 5. Xác minh parser/runtime cùng fixture

Trước khi worker chạy, giữ parser-boundary assertion:

```text
tests_count == 1
name == register_test
target_hint == src/auth.rs
```

Sau đó so sánh với runtime:

```text
parsed_tests_count trong index_job
replace_tests_count trong replace_file_once
```

Bảng kết quả bắt buộc:

| Boundary | Expected | Observed |
|---|---:|---:|
| parser unit/boundary | 1 | ... |
| worker `index_job` | 1 | ... |
| repository `replace_file` | 1 | ... |
| relation rows after commit | 1 pending/resolved | ... |

Nếu parser unit = 1 nhưng worker = 0, không sửa SQL relation. Sửa runtime parser/binary/path trước.

## 6. Nếu `tests_count = 0`

Audit theo thứ tự:

```text
1. worker executable là binary build từ source hiện tại
2. ParserRegistry::with_supported_languages() có RustParser
3. registry.supports("tests/auth.rs") == true
4. worker đọc đúng bytes fixture qua FileService
5. parse_scanned_file nhận đúng path/checksum/content
6. ParseResult không bị map/clone bỏ field tests
7. job không bị skip trước parse
```

Thêm một boundary test gọi đúng production `index_job` nếu visibility cho phép; nếu không, tạo test qua public worker entrypoint, không copy logic parser vào test.

Không đổi fixture sang convention khác chỉ để làm `tests_count` thành 1 mà không ghi lý do production support.

## 7. Nếu `tests_count = 1` nhưng relation row missing

Audit trực tiếp `replace_file_once`:

```text
candidate target_hint có Some không
resolve_test_source trả Some/None
pending INSERT có chạy không
resolved INSERT có chạy không
SQL error có được map thành CodeIndexError không
transaction có commit không
```

Contract:

```text
Some(target_hint) + source chưa có
  -> một pending row
  -> source_file_id IS NULL
  -> target_path_hint đúng

Some(target_hint) + source đã có
  -> một resolved row
  -> source_file_id đúng
  -> snapshot hai endpoint đúng
```

Nếu SQL lỗi:

```text
worker job phải failed
không được completed
```

Nếu insert chạy nhưng `rows_affected=0` ngoài contract, coi là lỗi và ghi diagnostic; không silently complete.

## 8. Nếu row xuất hiện — nghiệm thu insert stage

Chỉ gọi production insert PASS khi có đầy đủ:

```text
worker job đúng path completed
parsed_tests_count=1
replace_tests_count=1
code_index_tests row do worker tạo
project_id đúng
test_file_id/source_file_id hoặc pending hint đúng
test checksum đúng
resolution_status/reason đúng
```

Sau đó kiểm tra source-trigger:

```text
pending row -> source row commit -> cùng logical row resolved
```

Không tạo row thứ hai chỉ để che pending row cũ.

## 9. Publication và search sau insert

R20 chỉ kiểm tra publication sau khi insert stage PASS:

```text
code_graph_reconciliation_jobs status=completed
code_index_metadata.status=ready
graph_index_version=index_version
```

Sau đó gọi shared `search()` với:

```text
relation = tests
include_non_resolved = false
```

Assert:

```text
current resolved relation được trả
stale/unresolved relation không được trả
snapshot checksum hai phía đúng
project scope đúng
```

Không sửa `search_repository.rs` để bỏ qua row/version mismatch.

## 10. Nghiệm thu và chuyển R21

### R20 PASS

```text
runtime parsed_tests_count=1
runtime replace_tests_count=1
relation row do production worker tạo
pending/resolved transition đúng nếu source order khác nhau
job completed đúng
publication current
search relation=tests current
```

Khi đạt, ghi rõ:

```text
Worker initial relation creation: PASS
Source-trigger resolution: PASS hoặc PARTIAL theo evidence
Live mutation: DEFERRED -> chuyển sang R21
```

### R20 BLOCKED

```text
runtime tests_count=0
worker binary/path không xác minh được
replace_file nhận candidate nhưng SQL insert lỗi
job completed dù relation insert thất bại
relation row vẫn missing sau tests_count=1
```

Khi BLOCKED, không tạo thêm migration hoặc mở mutation. Report phải ghi một code location cụ thể cho lần sửa kế tiếp.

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

R20 report phải phân biệt:

```text
parser fixture PASS
worker runtime boundary PASS/FAIL
production insert PASS/FAIL
source-trigger PASS/DEFERRED
publication/search PASS/DEFERRED
mutation DEFERRED cho tới khi prerequisite PASS
```

## 12. Thứ tự code R20

```text
1. Sửa live harness để capture runtime tracing thật.
2. Chạy worker và ghi parsed_tests_count/replace_tests_count.
3. Chọn nhánh fix A (tests_count=0) hoặc B (tests_count=1,row missing).
4. Chạy lại tới khi relation row observable hoặc BLOCKED cụ thể.
5. Nếu row có, verify pending/resolved transition.
6. Verify publication/search.
7. Chưa mở modify/delete trong R20.
8. Chạy targeted/full validation.
9. Commit scope R20 riêng, không trộn MCP.
10. Push branch riêng và xác nhận remote CI đúng SHA.
11. Viết `revision-20-rp.md` bằng runtime values thật.
```

## 13. Kết luận

R19 **chưa nghiệm thu được**. R20 phải trả lời một câu hỏi duy nhất bằng runtime evidence:

```text
TestCandidate có thực sự đi từ worker tới replace_file hay không?
```

Chưa có `parsed_tests_count` và `replace_tests_count` thì chưa được sửa tiếp theo hướng đoán, chưa được claim PASS và chưa được mở mutation. Không direct relation INSERT, không nới search guard và không mở MCP.
