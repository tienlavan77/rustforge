# Giai đoạn 4 — Revision 23
## Hướng dẫn code tiếp sau báo cáo Revision 22

> Ngày: 2026-12-02
>
> Phạm vi: **go/no-go cuối cho live worker relation wiring**. R22 đã thêm job polling nhưng runtime vẫn không thấy `code_index_tests`. R23 không thêm polling helper, migration hoặc search guard mới; phải chứng minh worker subprocess có chạy đúng production relation path hoặc chuyển trạng thái thành BLOCKED với root cause cụ thể.
>
> MCP không thuộc revision này. Không tạo `src/mcp`, không thêm MCP dependency/test và không sửa MCP plan.

## 1. R22 có nghiệm thu được chưa?

### Đã nghiệm thu

```text
production parser/replace_file boundary: PASS theo R21
job collection helper: PASS implementation
failed/skipped terminal guard: PASS implementation
file indexing regression: PASS
```

### Chưa nghiệm thu

```text
source/test worker jobs có relation lifecycle runtime: CHƯA CÓ
code_index_tests row do subprocess worker: MISSING
pending -> resolved runtime: DEFERRED
publication/search live relation: DEFERRED
live mutation: DEFERRED
```

Kết luận:

```text
R22 chưa PASS live worker wiring.
```

R23 phải tạo một kết luận runtime có thể kiểm chứng, không chỉ thêm helper.

## 2. Quy tắc go/no-go R23

R23 chỉ có hai kết quả hợp lệ:

### GO

```text
worker subprocess tạo được code_index_tests row
```

Khi đó mới mở R24 cho modify/delete mutation.

### BLOCKED

Nếu sau một run có instrumented production boundary mà vẫn không chứng minh được worker gọi relation path, ghi:

```text
Live worker relation wiring: BLOCKED
first unobserved boundary: <exact stage>
code location: <file:line>
next fix: <one concrete change>
```

Không tiếp tục gọi trạng thái này là `DEFERRED` không thời hạn.

## 3. Không lặp lại lỗi của R19–R22

Không được làm trong R23:

```text
thêm một polling helper khác
thêm migration mới
sửa lại parameter binding đã PASS
nới search current/publication guard
 direct INSERT code_index_tests trong live test
bỏ #[ignore] để biến timeout thành PASS
claim file row/job row là relation PASS
```

R23 cần runtime evidence tại production boundary, không phải thêm code quan sát nhưng không có output.

## 4. Chốt worker execution path bằng một observer có thể kiểm chứng

R22 vẫn chưa có bằng chứng `replace_file` được gọi từ subprocess worker. R23 phải chọn một phương thức duy nhất để quan sát path, theo convention codebase:

```text
A. bounded tracing subscriber truyền được log worker về test
B. production receipt/diagnostic row đã có trong database
C. typed observer/channel trong crate worker
D. instrumented test binary gọi đúng public worker processing entrypoint
```

Observer phải ghi các field bounded:

```text
project_id
job_id
path
event_type
parsed_tests_count
replace_tests_count
replace_result
```

Nếu dùng database receipt/diagnostic:

```text
project_id + job_id + path
```

Không tạo một bảng production mới chỉ để che thiếu test wiring nếu không có requirement. Ưu tiên tracing/observer hiện có.

## 5. Xác minh subprocess có chạy cùng production code

Live harness phải chứng minh:

```text
worker PID còn sống sau writes
worker executable đúng binary test đang build
project_id worker đúng fixture
worker working directory/root đúng project
worker job queue cùng database/project với harness
```

Chỉ ghi metadata an toàn:

```text
pid
project_id
relative paths
job id/status/checksum
exit status
```

Không ghi:

```text
DATABASE_URL
full environment
credential URI
JWT/password/token
full stderr chưa redact
```

Nếu worker process chết hoặc dùng binary stale:

```text
status = BLOCKED
sửa startup/build invocation trước
```

Không sửa relation SQL.

## 6. Chạy hai đường kiểm chứng song song

### 6.1. Đường production boundary đã PASS

Giữ nguyên R21 test:

```text
parse_scanned_file
 -> replace_file source-before-test
 -> replace_file test-before-source
 -> pending/resolved
```

Đây là baseline để so sánh, không direct INSERT.

### 6.2. Đường subprocess worker

Live test phải thu được bảng:

| Stage | Expected | Observed |
|---|---:|---:|
| source job final | completed | ... |
| test job final | completed | ... |
| worker parsed tests | 1 | ... |
| worker replace tests | 1 | ... |
| relation row after commit | 1 | ... |
| pending/resolved transition | resolved | ... |
| publication | ready/current | ... |

Nếu bất kỳ ô nào là `unknown`, live relation chưa PASS.

## 7. Xác định first missing boundary

### Case A — source/test job không completed

```text
BLOCKED: worker queue/process lifecycle
```

Ghi:

```text
job id/path/status/attempts/checksum/error
worker pid/exit status
```

Sửa `file_watcher.rs`, `job_queue.rs` hoặc worker lifecycle đúng theo evidence.

### Case B — job completed, worker observer không có event

```text
BLOCKED: worker subprocess không chạy processing path hoặc observer không gắn đúng entrypoint
```

Kiểm tra:

```text
worker main/loop
run_until_idle/process_once
project-id argument
```

Không tuyên bố relation SQL lỗi.

### Case C — observer `parsed_tests_count=0`

```text
BLOCKED: runtime parser/path/data handoff
```

So sánh với R21 production boundary. Kiểm tra parser registry, path normalization và bytes thực tế.

### Case D — observer `parsed_tests_count=1`, `replace_tests_count=0`

```text
BLOCKED: worker -> repository data handoff
```

Sửa đúng call/struct conversion; không viết SQL trong test.

### Case E — cả hai count = 1, row missing

```text
BLOCKED: transaction/database/error propagation
```

Kiểm tra:

```text
replace_file result
job complete ordering
transaction commit
runtime schema/database identity
```

`replace_file` trả lỗi thì job phải `failed`, không `completed`.

### Case F — relation row có nhưng search không trả

```text
worker relation creation PASS
publication/search BLOCKED riêng
```

Không gộp thành worker failure.

## 8. Test query relation đúng và không làm mất pending evidence

Query live theo test endpoint/path:

```sql
SELECT e.id,e.project_id,e.test_file_id,e.source_file_id,
       e.test_name,e.resolution_status,e.resolution_reason,
       e.target_path_hint,e.test_sha256_snapshot,
       e.source_sha256_snapshot,e.index_version,e.graph_version
FROM code_index_tests e
JOIN code_index_files tf
  ON tf.id=e.test_file_id AND tf.project_id=e.project_id
WHERE e.project_id=? AND tf.path=? AND e.test_name=?
ORDER BY e.id DESC
LIMIT 1
```

Chấp nhận transition:

```text
pending: source_file_id NULL + target_path_hint exact
resolved: source_file_id NOT NULL + status resolved
```

Nếu row bị invalidate, ghi rõ reason và timestamp/stage. Không gọi “missing” nếu row đã từng tồn tại.

## 9. Chỉ mở mutation sau GO

R23 không chạy modify/delete như acceptance chính khi initial worker relation chưa GO.

Chỉ khi đạt:

```text
worker observer parsed_tests_count=1
worker observer replace_tests_count=1
relation row do worker tạo
pending/resolved đúng
job final completed
```

mới chuyển R24:

```text
modify test -> snapshot/status/publication
modify source -> snapshot/status/publication
delete test/source -> no current relation
```

Nếu R23 GO nhưng publication chưa current, R24 chỉ sửa publication trước mutation; không claim live mutation.

## 10. Acceptance R23

### PASS / GO

```text
worker subprocess identity đúng
source/test final jobs completed
production observer chứng minh parsed_tests_count=1
production observer chứng minh replace_tests_count=1
code_index_tests row do worker tạo
pending -> resolved hoặc resolved trực tiếp
project/checksum/version evidence đúng
publication/search current
```

### BLOCKED

```text
một boundary vẫn unknown sau instrumented run
worker process chết/không claim job
job failed/skipped bị coi là completed
worker code path không gọi replace_file
candidate mất giữa worker/repository
relation INSERT error bị swallow
relation chỉ có nhờ direct INSERT
```

### DEFERRED chỉ được dùng cho downstream

```text
initial worker relation GO nhưng modify/delete chưa làm -> mutation DEFERRED
```

Không dùng `DEFERRED` cho first failing worker boundary đã có thể tái hiện.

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

Nếu R23 BLOCKED, report phải ghi:

```text
exact first missing boundary
observed table values
job/process evidence
file:line production location
one next fix
```

Không viết thêm report chỉ ghi `row still missing`.

## 12. Thứ tự code R23

```text
1. Giữ nguyên R21 production boundary baseline.
2. Chọn một observer thật cho subprocess production path.
3. Thu thập source/test jobs final và process status.
4. Thu thập parsed_tests_count/replace_tests_count/result.
5. Chạy đúng một instrumented live run.
6. Nếu GO: verify pending/resolved, publication/search.
7. Nếu BLOCKED: sửa đúng first missing boundary, không thêm helper chung.
8. Chỉ GO mới mở R24 mutation.
9. Chạy targeted/full validation.
10. Commit scope R23 riêng, không trộn MCP.
11. Push branch riêng và xác nhận remote CI đúng SHA.
12. Viết `revision-23-rp.md` với quyết định GO hoặc BLOCKED.
```

## 13. Kết luận

R21 đã PASS production relation boundary. R22 chưa PASS worker wiring vì vẫn thiếu runtime relation row. R23 phải kết thúc vòng lặp bằng quyết định rõ:

```text
GO: worker subprocess tạo relation thật
hoặc
BLOCKED: first missing boundary + file:line + next fix
```

Không tiếp tục để một blocker có thể tái hiện ở trạng thái `DEFERRED` vô thời hạn. Không direct relation INSERT, không sửa lại code đã PASS và không mở MCP.
