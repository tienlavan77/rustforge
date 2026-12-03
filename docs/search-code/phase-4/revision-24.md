# Giai đoạn 4 — Revision 24
## Hướng dẫn code tiếp sau báo cáo Revision 23

> Ngày: 2026-12-02
>
> Phạm vi: đóng blocker **worker subprocess → index_job → replace_file observer**. R23 đã quyết định `BLOCKED`, vì chưa có runtime evidence chứng minh worker gọi `replace_file` với `tests_count=1`.
>
> R24 không sửa lại relation SQL, migration, search guard hoặc source-trigger đã PASS ở R21. R24 phải làm cho worker execution path quan sát được hoặc chứng minh bằng một entrypoint production tương đương; nếu không, giữ BLOCKED với root cause cụ thể.
>
> MCP không thuộc revision này. Không tạo `src/mcp`, không thêm MCP dependency/test và không sửa MCP plan.

## 1. R23 đã nghiệm thu được chưa?

**Chưa. R23 không đạt GO.**

Đã có:

```text
R21 production replace_file boundary: PASS
source-before-test: PASS
test-before-source: PASS
idempotent relation: PASS
live FileService writes: PASS
live file rows: PASS
```

Chưa có:

```text
worker runtime parsed_tests_count
worker runtime replace_tests_count
replace_file result từ subprocess
code_index_tests row do subprocess
publication/search live relation
```

R23 đã xác định first missing boundary:

```text
worker subprocess -> index_job/replace_file observer
```

R24 không được gọi file rows hoặc job rows là worker relation PASS.

## 2. Mục tiêu R24

R24 phải tạo được một trong hai bằng chứng hợp lệ:

### Phương án A — subprocess observer PASS

```text
worker process
 -> index_job
 -> parse_scanned_file
 -> replace_file
 -> observer event
 -> code_index_tests row
```

### Phương án B — production worker entrypoint PASS

Nếu subprocess tracing không thể truyền an toàn về integration test, expose một `pub(crate)`/testable production worker entrypoint và chạy đúng processing code trong cùng crate:

```text
production worker process_once/run_until_idle
 -> real job claim
 -> real index_job
 -> real replace_file
 -> code_index_tests row
```

Phương án B chỉ chứng minh production worker indexing path; phải ghi rõ không phải subprocess OS-level acceptance. Live watcher subprocess wiring vẫn phải được tách trạng thái.

Không dùng direct `INSERT code_index_tests` trong cả hai phương án.

## 3. Chọn observer theo thứ tự ưu tiên

### Ưu tiên 1 — typed observer trong production worker path

Tạo observer nội bộ, chỉ để test/diagnostic nếu codebase convention cho phép:

```rust
struct IndexTrace {
    project_id: u64,
    job_id: u64,
    path: String,
    parsed_tests_count: usize,
    replace_tests_count: usize,
    result: &'static str,
}
```

Observer phải được gọi tại:

```text
index_worker::index_job sau parse
index_repository boundary trước/sau replace_file
```

Không đưa source bytes, secret hoặc connection string vào trace.

### Ưu tiên 2 — database receipt hiện có

Nếu receipt/job schema đã có convention phù hợp, ghi bounded diagnostic vào receipt hiện có:

```text
project_id
job_id
path
parsed_tests_count
replace_tests_count
result
```

Không tạo migration/bảng production mới chỉ để tránh sửa entrypoint.

### Ưu tiên 3 — testable in-process entrypoint

Nếu subprocess stderr/tracing không đọc được, tạo wrapper production nội bộ quanh `process_once` hoặc `index_job`:

```text
pub(crate) async fn process_once_with_trace(...)
```

Wrapper phải gọi implementation thật, không copy logic. Integration/unit test phải chứng minh:

```text
job row được claim
content đọc qua FileService
parser production chạy
replace_file production chạy
queue status terminal
```

## 4. Audit worker entrypoint trước khi sửa

Đọc và trace:

```text
src/main.rs hoặc CLI worker command
src/worker/*
src/worker/index_worker.rs
src/worker/file_watcher.rs
src/modules/code_index/job_queue.rs
src/modules/code_index/index_repository.rs
```

Ghi bảng:

| Boundary | Cần xác minh |
|---|---|
| CLI worker start | project-id được parse đúng |
| project setup | watcher root/project đúng |
| queue loop | `process_once`/`run_until_idle` có được gọi |
| job claim | job đúng project/path/checksum |
| file read | content đúng fixture |
| parser | `tests_count=1`, hint exact |
| replace | `tests_count=1`, result Ok/Err |
| queue completion | complete sau transaction commit |
| reconciliation | worker loop có drain graph jobs |

Không bắt đầu bằng sửa relation SQL. R21 đã chứng minh relation SQL qua production API.

## 5. Sửa process flow nếu worker không gọi index path

Nếu audit cho thấy CLI worker không gọi `run_until_idle`/`process_once` đúng:

```text
sửa worker main/loop để claim và process durable jobs
```

Contract:

```text
process_once
 -> claim_next
 -> index_job
 -> replace_file
 -> queue.complete hoặc queue.fail
```

Không gọi queue.complete trước khi `replace_file` commit.

Nếu job `rebuild`/`reconcile` có flow riêng, không để flow đó bỏ qua `parse_scanned_file` hoặc relation candidate khi cần index source.

## 6. Sửa tracing/observer nếu worker path đúng nhưng không thấy output

Nếu worker đã chạy đúng path nhưng test không nhận event:

```text
sửa transport observer
```

Không đổi business behavior để làm observer xuất hiện.

Các yêu cầu:

```text
observer bounded
observer không block worker
observer không chứa secret
observer xử lý worker exit/flush
observer ghi job_id/path/project_id
```

Nếu dùng stderr:

```text
đọc stderr đồng thời với worker chạy
không chờ child exit mới đọc nếu pipe có thể đầy
redact output
```

Nếu dùng tracing subscriber:

```text
subscriber phải được cài trong worker process
test phải nhận event qua channel/pipe thật
```

Nếu child process không thể truyền observer đáng tin cậy, chuyển sang phương án B và ghi rõ scope.

## 7. Acceptance test R24

### Case A — production worker entrypoint

Dùng database/project fixture thật:

```text
1. tạo project root
2. ghi source/test qua FileService hoặc enqueue production jobs
3. gọi production worker entrypoint
4. lấy trace event
5. assert source/test jobs terminal
6. assert parsed_tests_count=1
7. assert replace_tests_count=1
8. assert code_index_tests row tồn tại
9. assert pending -> resolved nếu test trước source
10. assert publication/search
```

Không direct relation insert.

### Case B — subprocess wiring

Nếu observer subprocess đã hoạt động:

```text
1. spawn worker binary
2. ghi source/test fixture
3. thu source/test job IDs
4. thu worker observer events
5. assert worker PID sống tới khi jobs complete
6. assert relation row do worker tạo
7. stop worker có kiểm soát
```

Nếu chỉ Case A chạy:

```text
production worker path: PASS
subprocess watcher wiring: DEFERRED/BLOCKED riêng
```

Không gộp hai acceptance.

### Case C — no duplicate

Sau production worker processing:

```text
requeue/rewrite cùng checksum theo production API
process lại
assert logical relation count = 1
```

Không dùng SQL update/insert trực tiếp trong test.

## 8. Relation/publication assertions

Sau khi observer chứng minh `replace_file` đã chạy:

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

Assert:

```text
project_id đúng
test path đúng
test checksum đúng
source_file_id đúng nếu resolved
source checksum đúng nếu resolved
status/reason đúng
index/publication version current
```

Nếu row có nhưng publication chưa current:

```text
worker relation creation: PASS
publication/search: BLOCKED riêng
```

Không sửa search guard để bỏ qua publication mismatch.

## 9. Chỉ mở mutation sau GO

R24 chưa cần đóng toàn bộ modify/delete. Chỉ mở R25 khi đạt tối thiểu:

```text
production worker entrypoint hoặc subprocess observer PASS
parsed_tests_count=1
replace_tests_count=1
relation row do production worker tạo
source-trigger resolved
publication/search current
no duplicate
```

Khi đó R25 xử lý:

```text
modify test
modify source
delete test/source
```

Nếu R24 chỉ đạt in-process worker path, R25 phải ghi rõ subprocess live watcher còn DEFERRED/BLOCKED.

## 10. Acceptance R24

### PASS — production worker path

```text
worker production entrypoint được gọi thật
job được claim/complete đúng
parsed_tests_count=1
replace_tests_count=1
relation row do worker tạo
pending/resolved đúng
publication/search current
```

### PASS — subprocess worker wiring

Ngoài các điều kiện trên:

```text
worker binary/process identity đúng
observer event đọc được từ subprocess
source/test jobs final completed
relation row do subprocess tạo
```

### PARTIAL/DEFERRED

```text
in-process production worker PASS nhưng subprocess observer chưa PASS
initial worker relation PASS nhưng mutation chưa chạy
publication/search chưa current dù relation row đã có
```

### BLOCKED

```text
worker entrypoint không claim/process job
observer vẫn unknown sau instrumented run
worker parsed_tests_count=0
replace_file không được gọi
relation insert error bị swallow
job completed trước transaction commit
relation direct INSERT trong test
MCP bị trộn vào R24
secret xuất hiện trong diagnostic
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

R24 report phải ghi rõ:

```text
đạt phương án A hay B
worker entrypoint/observer
source/test job IDs/status/checksum
parsed_tests_count
replace_tests_count
relation row/status
publication/search
subprocess scope nếu có
```

## 12. Thứ tự code R24

```text
1. Giữ baseline R21 production relation test.
2. Audit CLI worker -> process_once/run_until_idle.
3. Chọn observer/entrypoint duy nhất.
4. Instrument production path với bounded fields.
5. Chạy in-process hoặc subprocess acceptance.
6. Sửa đúng worker loop/observer nếu evidence yêu cầu.
7. Assert relation/publication/search.
8. Assert no duplicate.
9. Chưa mở mutation nếu prerequisite chưa GO.
10. Chạy targeted/full validation.
11. Commit scope R24 riêng, không trộn MCP.
12. Push branch riêng và xác nhận remote CI đúng SHA.
13. Viết `revision-24-rp.md` với quyết định PASS/PARTIAL/BLOCKED.
```

## 13. Kết luận

R23 đã xác định rõ blocker nhưng chưa có runtime observer. R24 phải thay “đã thêm observer” bằng bằng chứng thực:

```text
worker entrypoint thật
 -> parsed_tests_count
 -> replace_tests_count
 -> relation row
 -> publication/search
```

Nếu subprocess không thể quan sát đáng tin cậy, chấp nhận production in-process worker path với scope ghi rõ; không tiếp tục để blocker chung chung kéo dài. Không sửa lại relation SQL đã PASS, không direct INSERT, không mở mutation trước prerequisite và không mở MCP.
