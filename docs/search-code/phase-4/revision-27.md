# Giai đoạn 4 — Revision 27
## Hướng dẫn code tiếp sau báo cáo Revision 26

> Ngày: 2026-12-03
>
> Phạm vi: đóng **modify-test mutation runtime** sau khi R26 đã sửa fixture root/write/read lifecycle nhưng mutation test vẫn chưa chạy tới assertion.
>
> R26 chỉ PASS fixture lifecycle implementation và initial relation. R27 không thêm migration, không sửa relation SQL đã PASS và không mở đồng thời source/delete mutation trước khi modify-test vertical slice chạy thật.
>
> MCP không thuộc revision này. Không tạo `src/mcp`, không thêm MCP dependency/test và không sửa MCP plan.

## 1. R26 đã nghiệm thu được chưa?

### Đã PASS

```text
FileService project-root lifecycle: PASS implementation
source/test project-relative write/read checksum: PASS implementation
initial production relation: PASS theo R24/R21
bounded worker drain helper: PASS implementation
```

### Chưa PASS

```text
modify test relation mutation: DEFERRED
modify source relation mutation: DEFERRED
delete test/source relation mutation: DEFERRED
subprocess watcher mutation: DEFERRED/BLOCKED
```

R26 report vẫn ghi:

```text
mutation test: ignored
worker mutation relation chưa có evidence hoàn chỉnh
```

Vì vậy câu trả lời là:

```text
R26 chưa nghiệm thu mutation.
Phase 4 vẫn PARTIAL.
```

## 2. Mục tiêu duy nhất của R27

Đóng một case production worker mutation:

```text
initial source/test relation current
 -> FileService modify test
 -> mutation job đúng checksum
 -> production worker process_once
 -> code_index_files test checksum mới
 -> code_index_tests stale hoặc resolved snapshot mới
 -> reconciliation/publication
 -> search không trả snapshot cũ
```

R27 chỉ cần đạt Case A trước:

```text
modify test endpoint
```

Không claim modify source/delete nếu Case A chưa PASS.

## 3. Xác định vì sao test chưa đến mutation assertion

R27 phải thêm stage result rõ ràng trước khi sửa code tiếp. Không dùng một timeout chung.

Các stage bắt buộc:

```text
A. project/root ready
B. source write/read
C. test write/read
D. initial source/test jobs terminal
E. initial relation current
F. test mutation write/read
G. mutation job terminal
H. mutation worker processing
I. relation snapshot/status transition
J. publication/search
```

Mỗi stage phải trả diagnostic bounded:

```text
project_id
relative path
job id/status/attempts
old/new checksum
relation status/reason
index_version/graph_version
```

Không ghi:

```text
DATABASE_URL
credential URI
JWT/password/token
full source content
```

Nếu stage F không chạy, lỗi vẫn là fixture/FileService. Nếu F PASS nhưng G/H không chạy, lỗi là enqueue/worker drain. Nếu H PASS nhưng I fail, lỗi là relation invalidation/update.

## 4. Tách initial jobs khỏi mutation job

R26 có thể đang drain queue theo cách khiến mutation job bị:

```text
coalesced với initial job
superseded bởi checksum mới
bỏ qua vì file checksum lookup đã equal
không được enqueue sau FileService write
```

R27 phải lưu rõ:

```text
initial source job IDs/status/checksum
initial test job IDs/status/checksum
mutation test write checksum
mutation test job ID/status/checksum
```

Không dùng `process_once == false` làm bằng chứng mutation đã hoàn thành. Helper phải fail nếu vẫn còn job pending/processing cho path/checksum mutation.

Nếu FileService tự enqueue watcher job:

```text
không enqueue duplicate thủ công
poll đúng job watcher tạo
```

Nếu production contract yêu cầu explicit rebuild/index enqueue:

```text
gọi job queue API thật
ghi job ID
không INSERT code_index_jobs trực tiếp trong test
```

## 5. Baseline phải được xác nhận trước mutation

Trước khi mutate test file, assert đầy đủ:

```text
source file row current
 test file row current
initial relation status=resolved
source_file_id đúng
test_sha256_snapshot == test file sha256
source_sha256_snapshot == source file sha256
metadata/publication current
search relation=tests trả relation
```

Nếu baseline chưa current, dừng tại stage E. Không thực hiện mutation rồi gộp lỗi initial vào mutation.

Query relation theo project/test path:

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

## 6. Case A — modify test endpoint

Giữ target evidence để test kiểm tra re-resolve:

```rust
#[forgerust_test = "src/auth.rs"]
#[test]
fn register_test() {
    assert!(true);
    let changed = 1;
}
```

Flow bắt buộc:

```text
1. baseline relation current
2. đọc test file và old checksum qua FileService
3. FileService::write_file(project_id, "tests/auth.rs", changed, Some(old_sha))
4. assert returned checksum != old_sha
5. read_file cùng path và assert checksum mới
6. tìm mutation job theo project/path/new checksum
7. process/drain production worker
8. assert job completed, không failed/skipped
9. assert code_index_files test checksum mới
10. assert relation không còn current với old test snapshot
11. assert relation resolved snapshot mới hoặc stale theo contract
12. process reconciliation/publication nếu production flow yêu cầu
13. search relation=tests và assert không trả old evidence
```

Không chấp nhận chỉ assert `code_index_files` đổi; relation snapshot/status là acceptance chính.

## 7. Chốt expected relation transition

Đọc implementation thật trước khi viết assertion cuối:

### Contract 1 — re-resolve current

```text
old resolved
 -> endpoint invalidation/stale trung gian
 -> same logical relation resolved
 -> test_sha256_snapshot = new checksum
 -> source snapshot unchanged/current
```

### Contract 2 — stale final

```text
old resolved
 -> resolution_status='stale'
 -> resolution_reason rõ
 -> search loại relation
```

Cả hai đều hợp lệ nếu đúng production contract. Không ép resolved mới nếu parser/evidence không còn target. Nhưng không được:

```text
old snapshot vẫn resolved/current
search trả old evidence
status stale nhưng search vẫn trả current
```

## 8. Sửa production code theo first failing stage

### Nếu stage F — FileService mutation fail

Audit:

```text
create_project_root
parent src/tests
project root resolver
expected checksum
path normalization
cleanup timing
```

Sửa FileService boundary, không dùng filesystem bypass.

### Nếu stage G — mutation job missing

Audit:

```text
FileService watcher enqueue
job event_type
project/path/source_checksum
exclude rules
pending job coalescing
```

Sửa watcher/queue production path; không INSERT job trực tiếp trong test.

### Nếu stage H — job terminal nhưng worker không process

Audit:

```text
process_once claim scope
job status/lease
worker drain termination
checksum superseded logic
```

Sửa worker/queue contract; không coi queue row là completed.

### Nếu stage I — file row đổi nhưng relation không đổi

Audit:

```text
replace_file invalidation_test_relations
candidate persistence/upsert
same-checksum early return
source/test file ID scope
transaction commit
```

Sửa production relation lifecycle tại `index_repository.rs`; không nới search guard.

### Nếu stage J — relation đúng nhưng search/publication fail

Audit:

```text
graph reconciliation job
metadata index/graph versions
search_repository current guards
```

Không biến stale relation thành current để làm test xanh.

## 9. Bounded worker drain contract

Giữ helper R25/R26 nhưng làm rõ:

```text
process_once lặp bounded
mỗi job terminal status được ghi
failed/skipped -> fail ngay
pending/processing quá timeout -> fail stage
sau index jobs mới drain reconciliation
```

Không dừng drain chỉ vì một lần `process_once` trả false nếu còn job mutation pending theo project/path.

Helper không được:

```text
copy implementation worker
SQL trực tiếp cho relation/job
bỏ qua error
restart worker để che lifecycle lỗi
```

## 10. Sau Case A mới mở Case B/C/D

Chỉ khi modify-test PASS mới thực hiện:

### Modify source

```text
FileService write source
 -> worker job
 -> source checksum mới
 -> relation source snapshot mới hoặc stale
 -> search loại old source evidence
```

### Delete test/source

```text
FileService delete
 -> production delete job
 -> hard-delete/cascade/stale theo schema
 -> search không trả resolved/current
```

Nếu Case A chưa PASS, ghi source/delete là downstream `DEFERRED`, không tạo thêm test hỏng để lấy số lượng.

## 11. Subprocess scope

R27 tiếp tục dùng production worker in-process như R24–R26 để đóng mutation path. Không claim subprocess watcher mutation PASS từ kết quả in-process.

Acceptance matrix phải tách:

```text
in-process fixture lifecycle: PASS
in-process modify test: PASS/DEFERRED/BLOCKED
in-process source/delete: DEFERRED
subprocess watcher mutation: DEFERRED/BLOCKED
```

## 12. Acceptance R27

### PASS

```text
initial relation baseline current
FileService modify test read-back PASS
mutation job final checksum completed
production worker processes mutation
code_index_files checksum mới
relation snapshot/status transition đúng
publication/search loại old evidence
```

### PARTIAL/DEFERRED

```text
fixture lifecycle PASS nhưng mutation job chưa process
modify test PASS nhưng modify source/delete chưa chạy
in-process mutation PASS nhưng subprocess watcher mutation DEFERRED
retry atomicity PARTIAL nếu chưa có failure injection
```

### BLOCKED

```text
FileService mutation vẫn FileNotFound
mutation job missing/failed/skipped bị coi PASS
worker drain dừng trước mutation job
old relation snapshot trả current
relation update chỉ bằng direct SQL test
MCP bị trộn vào R27
secret xuất hiện trong diagnostic
```

## 13. Validation bắt buộc

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher --no-fail-fast -- --nocapture
cargo test --test search_code --no-fail-fast -- --nocapture
cargo test --test search_api --no-fail-fast -- --nocapture
cargo test --all-targets --no-fail-fast
./scripts/validate-search-phase3.sh
```

R27 report phải ghi riêng:

```text
stage A-J
initial job IDs/status
mutation job ID/status/checksum
old/new test checksum
old/new relation status/snapshots
publication metadata
search response
subprocess scope
ignored/deferred tests
```

## 14. Thứ tự code R27

```text
1. Giữ baseline R24 initial relation.
2. Thêm stage A-J diagnostics.
3. Tách initial và mutation job IDs/checksums.
4. Đóng write/read-back mutation test.
5. Đóng mutation job claim/complete.
6. Đóng relation snapshot/status transition.
7. Đóng publication/search old-evidence filtering.
8. Chỉ sau Case A PASS mới mở source/delete.
9. Giữ subprocess scope tách biệt.
10. Chạy targeted/full validation.
11. Commit scope R27 riêng, không trộn MCP.
12. Push branch riêng và xác nhận remote CI đúng SHA.
13. Viết `revision-27-rp.md` bằng evidence thật.
```

## 15. Kết luận

R26 mới PASS fixture setup, chưa PASS mutation runtime. R27 phải đóng đúng một chain:

```text
baseline current relation
 -> FileService modify test
 -> mutation job
 -> production worker
 -> relation snapshot/status
 -> publication/search
```

Không claim mutation từ `write/read` setup, không mở source/delete khi modify test chưa chạy, không direct SQL/filesystem bypass, không claim subprocess từ in-process và không mở MCP.
