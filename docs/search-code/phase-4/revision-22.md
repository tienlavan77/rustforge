# Giai đoạn 4 — Revision 22
## Hướng dẫn code tiếp sau báo cáo Revision 21

> Ngày: 2026-12-02
>
> Phạm vi: đóng **live worker wiring** sau khi R21 đã PASS production `replace_file`, source-before-test, test-before-source và idempotent relation.
>
> R21 đã sửa root cause bind sai parameter trong resolved INSERT. Không tiếp tục sửa relation SQL trong R22 trừ khi runtime chứng minh worker dùng code path khác. R22 tập trung vào subprocess worker: job nào chạy, binary nào chạy, worker có gọi production relation path không và test có poll đúng row không.
>
> MCP không thuộc revision này. Không tạo `src/mcp`, không thêm MCP dependency/test và không sửa MCP plan.

## 1. R21 đã nghiệm thu được gì?

### Đã PASS

```text
production parser target hint
replace_file source-before-test
replace_file test-before-source
pending -> resolved source trigger
idempotent re-index qua production API
relation insert parameter binding
search fixture current/stale/delete
```

### Chưa PASS

```text
subprocess worker relation creation: DEFERRED
live worker wiring: DEFERRED
live worker tests-relation mutation: DEFERRED
```

Kết luận chính xác:

```text
R21 PASS ở production indexing boundary.
R21 chưa PASS ở watcher -> job -> worker -> relation boundary.
```

Không gọi Phase 4 overall là PASS.

## 2. Root cause cần xác minh ở R22

R21 cho thấy cùng production API tạo relation được, nhưng subprocess worker chỉ tạo file rows. Khả năng cần kiểm tra bằng source/runtime evidence:

```text
worker subprocess chạy binary/source revision khác
worker dùng worker loop không gọi cùng index_repository path
worker job được tạo cho source/test nhưng chỉ một job đã completed
test relation poll trước khi đúng test job hoàn tất
source checksum superseded khiến test job skipped
worker process có nhiều project/config context
worker dùng stale executable hoặc environment khác
relation row được tạo rồi bị xóa/invalidate bởi re-index tiếp theo
```

Không chọn một nguyên nhân bằng suy đoán. R22 phải thu thập evidence để loại trừ từng khả năng.

## 3. Trace worker subprocess từ đầu đến cuối

### 3.1. Xác minh binary/runtime

Trong live harness ghi bounded metadata:

```text
worker executable path hoặc binary identity không chứa secret
worker PID
process start/exit status
project_id
worker working directory tương đối hoặc đã chuẩn hóa
source revision/test build identity nếu convention có
```

Không ghi:

```text
DATABASE_URL
credential URI
JWT/password/token
full environment
full stderr nếu có secret risk
```

Nếu subprocess dùng binary stale, sửa test/build invocation trước khi sửa production logic.

### 3.2. Xác minh tất cả jobs

Sau khi ghi source và test file, query job rows theo:

```text
project_id
path IN ('src/auth.rs','tests/auth.rs')
source_checksum
```

Ghi từng job:

```text
id
path
event_type
status
attempts
source_checksum
created_at/completed_at nếu cần
redacted error_message
```

Không dùng `job count=1` làm evidence. Phải chứng minh cả source và test job có terminal result.

Expected:

```text
source job completed
 test job completed
không có job test bị skipped vì checksum superseded
không có failed job bị bỏ qua
```

Nếu có nhiều job cùng path, chọn job có checksum đúng content cuối cùng và ghi các job superseded separately.

### 3.3. Xác minh worker process sống và loop

Live test phải phân biệt:

```text
worker process chết sớm
worker process sống nhưng không claim job
worker claim job nhưng skip
worker complete job nhưng relation không tạo
```

Có thể poll bounded:

```text
process.try_wait()
code_index_jobs.status
worker heartbeats/worker status nếu schema có
```

Không restart worker tự động để che startup failure. Khi process chết, test phải fail với exit status và stage.

## 4. Tách test relation row khỏi file-row polling

R21 live test đang chứng minh file rows nhưng chưa chứng minh relation lifecycle. R22 phải dùng stage helper thống nhất:

```text
wait_for_job_terminal(project,path,checksum)
wait_for_file_revision(project,path,checksum)
wait_for_test_relation(project,test_path,test_name)
wait_for_publication(project,index_version)
```

`wait_for_test_relation` phải query theo test endpoint/path, không hardcode source ID lấy trước rồi bỏ qua row pending:

```sql
SELECT e.id,e.test_file_id,e.source_file_id,e.test_name,
       e.resolution_status,e.resolution_reason,
       e.target_path_hint,e.test_sha256_snapshot,
       e.source_sha256_snapshot,e.index_version,e.graph_version
FROM code_index_tests e
JOIN code_index_files tf
  ON tf.id=e.test_file_id AND tf.project_id=e.project_id
WHERE e.project_id=?
  AND tf.path=?
  AND e.test_name=?
ORDER BY e.id DESC
LIMIT 1
```

Expected transitions:

```text
pending: source_file_id IS NULL, target_path_hint='src/auth.rs'
resolved: source_file_id != NULL, status='resolved'
```

Nếu row xuất hiện rồi biến mất, ghi timestamp/stage và kiểm tra re-index/delete path; không chỉ báo timeout.

## 5. Kiểm tra worker có chạy đúng `replace_file` path

R22 cần instrumentation có bounded, không làm thay đổi behavior:

```text
index_worker::index_job
  project_id/path/job_id
  parsed_tests_count

index_repository::replace_file
  project_id/path/tests_count
  result success/error

relation transaction
  pending/resolved branch
  rows affected hoặc row identity
```

Nếu không muốn log production candidate metadata, dùng test-only observer/channel theo convention hiện có. Nhưng phải quan sát được subprocess execution, không chỉ direct production API test.

Kết quả phân loại:

```text
worker parsed_tests_count=0
  -> worker parser/path/binary mismatch

worker parsed_tests_count=1, replace tests_count=0
  -> data handoff bug

replace tests_count=1, row missing
  -> worker transaction/error/DB target mismatch

row resolved nhưng test không thấy
  -> test query/project/database timing mismatch
```

R22 không được gọi “worker wiring lỗi” khi chưa biết nhánh nào.

## 6. Kiểm tra database target và project scope

Production boundary test và subprocess worker phải dùng cùng database, nhưng không log URL. Đối chiếu bằng safe identity:

```text
project row name/slug unique fixture
project_id trong job
project_id trong file rows
project_id trong relation rows
```

Nếu settings hỗ trợ safe database/schema identity, chỉ ghi identity đã redact. Nếu không, đối chiếu qua project ID và job/file rows.

Bắt buộc assert:

```text
worker job.project_id == fixture project_id
code_index_files.project_id == fixture project_id
code_index_tests.project_id == fixture project_id
```

Không query global theo path không có project bind.

## 7. Sửa đúng production worker boundary

Chỉ sửa code sau khi stage evidence xác định lỗi.

### Nhánh A — worker không parse test candidate

Kiểm tra/sửa:

```text
ParserRegistry worker initialization
registry.supports tests/auth.rs
worker read bytes
parse_scanned_file arguments
job path normalization
```

Không tạo parser riêng trong worker.

### Nhánh B — worker không gọi relation path

Đảm bảo production flow là:

```text
index_job
 -> parse_scanned_file
 -> index_repository::replace_file
```

Không gọi một index API cũ chỉ ghi file/symbol. Không tạo SQL relation riêng trong worker.

### Nhánh C — worker job bị skip/superseded

Sửa enqueue/coalescing/checksum contract nếu test job hợp lệ bị bỏ qua. Nếu job cũ bị superseded bởi job mới, phải chờ job mới có checksum cuối cùng và assert job đó completed.

### Nhánh D — row tạo rồi bị mất

Audit:

```text
re-index same endpoint
invalidate_test_relations
remove/delete handler
cleanup/clear project
```

Không coi row mất là insert failure nếu có evidence row đã tồn tại; phân loại mutation/invalidation race.

### Nhánh E — worker complete nhưng SQL error bị swallow

Sửa error propagation:

```text
relation insert error -> job failed
successful commit -> row visible
```

Không để queue complete trước transaction result.

## 8. Live acceptance R22

### Case A — initial relation through worker

```text
1. create disposable project
2. start worker subprocess
3. write source and test through FileService
4. collect all source/test jobs
5. assert terminal completed for final checksums
6. assert test relation pending or resolved
7. assert source-trigger transition to resolved
8. assert publication metadata current
9. search relation=tests
```

Không direct `INSERT code_index_tests`.

### Case B — both write orders nếu watcher contract cho phép

Nếu FileService/watcher order có thể điều khiển:

```text
source write -> wait source job -> test write
 test write -> wait test job -> source write
```

Nếu không thể điều khiển qua watcher, giữ source-before/test-before coverage ở R21 production boundary và ghi worker order limitation rõ ràng; không claim live order coverage.

### Case C — no duplicate

Sau initial worker completion:

```text
re-write same bytes hoặc requeue theo production contract
wait final job
assert logical relation count = 1
```

Không dùng direct DB retry.

## 9. Mutation chỉ mở sau initial worker PASS

R22 không cần bật đầy đủ mutation nếu initial worker relation chưa PASS. Khi initial worker PASS, có thể mở một vertical slice đầu tiên:

```text
modify test file
 -> worker job final checksum completed
 -> relation stale/new current
 -> search loại snapshot cũ
```

Nếu initial worker PASS nhưng source-trigger/publication chưa PASS, mutation tiếp tục DEFERRED.

Không bỏ `#[ignore]` hàng loạt.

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

R22 report phải có bảng:

| Stage | Evidence |
|---|---|
| worker binary/process | pid/status/identity bounded |
| source job | id/status/checksum |
| test job | id/status/checksum |
| worker parsed tests | count/name/hint |
| replace boundary | count/result |
| relation | pending/resolved row |
| publication | job/metadata |
| search | current response |

## 11. Acceptance R22

### PASS

```text
source/test jobs final checksum completed
worker subprocess gọi đúng production indexing path
parsed_tests_count=1 và replace tests_count=1
code_index_tests row do worker tạo
pending -> resolved hoặc resolved trực tiếp
publication current
search relation=tests current
no duplicate relation
```

### PARTIAL/DEFERRED

```text
R21 production boundary PASS
live worker file indexing PASS
live worker relation vẫn DEFERRED nếu stage path chưa evidence
initial relation PASS nhưng mutation DEFERRED
```

### BLOCKED

```text
worker process chết/không claim job
job failed/skipped bị coi completed
worker binary không xác minh được
worker tests_count=0 trong khi production boundary=1
replace_file error bị swallow
relation direct INSERT trong live test
project scope mismatch
MCP bị trộn vào R22
secret xuất hiện trong diagnostic
```

## 12. Thứ tự code R22

```text
1. Xác minh R21 PASS boundary được giữ nguyên.
2. Bổ sung job collection cho cả source/test final checksum.
3. Bổ sung process/worker/replace boundary evidence.
4. Sửa đúng nhánh runtime A/B/C/D/E.
5. Poll pending -> resolved bằng query theo test path.
6. Verify publication/search.
7. Verify no duplicate qua production requeue/re-write.
8. Chỉ sau initial worker PASS mới mở modify test.
9. Chạy targeted/full validation.
10. Commit scope R22 riêng, không trộn MCP.
11. Push branch riêng và xác nhận remote CI đúng SHA.
12. Viết `revision-22-rp.md` bằng evidence runtime.
```

## 13. Kết luận

R21 đã nghiệm thu production relation boundary nhưng chưa nghiệm thu worker. R22 phải đóng khoảng cách:

```text
production replace_file PASS
 -> worker subprocess gọi đúng path
 -> source/test jobs final completed
 -> relation row do worker tạo
 -> publication/search
```

Không quay lại sửa parameter binding đã PASS, không direct relation INSERT, không gọi file-row indexing là relation PASS, không mở mutation trước prerequisite và không mở MCP.
