# Giai đoạn 4 — Revision 25
## Hướng dẫn code tiếp sau báo cáo Revision 24

> Ngày: 2026-12-03
>
> Phạm vi: triển khai **tests-relation mutation qua production worker entrypoint in-process** sau khi R24 đã PASS initial relation creation.
>
> R24 đã chứng minh `process_once` production path tự tạo `code_index_tests`; R25 không quay lại sửa initial insert. R25 tập trung modify/delete và current publication evidence qua cùng production worker path.
>
> MCP không thuộc revision này. Không tạo `src/mcp`, không thêm MCP dependency/test và không sửa MCP plan.

## 1. R24 đã nghiệm thu được chưa?

### Đã PASS trong scope R24

```text
production worker entrypoint: PASS
process_once production path: PASS
parser target hint tới worker: PASS
code_index_tests do replace_file tạo: PASS
source/test relation resolved: PASS
idempotent production boundary: PASS
```

Test đã dùng:

```text
FileService fixture
production rebuild jobs
worker::index_worker::process_once
replace_file production transaction
```

Không direct `INSERT code_index_tests`.

### Chưa PASS

```text
subprocess OS worker relation wiring: DEFERRED/BLOCKED
live tests-relation mutation: DEFERRED
full Phase 4: PARTIAL
```

Vì vậy câu trả lời là:

```text
R24 nghiệm thu được production worker initial relation.
R24 chưa nghiệm thu được toàn bộ live watcher/subprocess và mutation.
```

## 2. Mục tiêu R25

Dùng cùng production path đã PASS:

```text
FileService mutation
 -> durable rebuild/index job
 -> index_worker::process_once
 -> replace_file/remove_file
 -> code_index_tests snapshot/invalidation
 -> reconciliation/publication
 -> search relation=tests
```

R25 phải đóng theo vertical slice, không bật tất cả test cùng lúc:

```text
A. modify test endpoint
B. modify source endpoint
C. delete test endpoint
D. delete source endpoint
```

Có thể làm A trước. Không claim toàn bộ mutation nếu chỉ A PASS.

## 3. Contract mutation phải giữ nguyên

### 3.1. Modify test endpoint

Khi test file đổi nhưng vẫn giữ target evidence:

```text
test job completed
code_index_files.test sha256 mới
old relation không còn current với test snapshot cũ
relation current mới hoặc stale theo production contract
search không trả snapshot cũ
```

Nếu implementation hiện tại đánh dấu relation `stale` trước khi re-index, test phải chờ đúng transition:

```text
old resolved -> stale
-> new candidate upsert/resolved
-> publication current
```

Không coi trạng thái trung gian là final PASS.

### 3.2. Modify source endpoint

Khi source file đổi:

```text
source job completed
code_index_files.source sha256 mới
source_sha256_snapshot cũ không được giữ resolved/current
relation revalidated hoặc stale rõ reason
search không trả source snapshot cũ
```

Nếu target source vẫn tồn tại và evidence vẫn hợp lệ, relation có thể resolve lại với snapshot mới. Nếu không, phải giữ non-current.

### 3.3. Delete test endpoint

Dùng `FileService::delete_file` và production delete job/path thật.

Behavior hợp lệ theo schema hiện có:

```text
code_index_tests bị cascade/hard-delete
hoặc relation stale/non-current trước endpoint delete
```

Acceptance bất biến:

```text
search relation=tests không trả test endpoint đã xóa như resolved/current
```

### 3.4. Delete source endpoint

Sau source delete:

```text
related test relation bị invalidate/hard-delete/cascade
search không trả relation resolved/current tới source đã xóa
project khác không bị ảnh hưởng
```

Không yêu cầu tombstone nếu production schema không có tombstone.

## 4. Dùng production worker entrypoint, không direct SQL

R25 test fixture phải theo flow R24:

```text
1. create disposable project/root
2. FileService write source/test
3. enqueue production rebuild/index jobs
4. process_once production worker cho tới queue empty
5. assert baseline current relation
6. mutate đúng một endpoint qua FileService
7. enqueue job theo production API/contract
8. process_once production worker
9. process reconciliation production path
10. query search relation=tests
```

Không được:

```text
INSERT/UPDATE/DELETE code_index_tests trong test
gọi private helper thay cho worker process_once
nới SearchRepository guard
gọi reconcile SQL riêng ngoài production API
```

Nếu FileService mutation tự enqueue watcher job, test phải dùng job đó và không enqueue duplicate tùy tiện. Nếu production contract yêu cầu explicit rebuild enqueue, dùng queue API thật và ghi rõ.

## 5. Bounded worker processing helper

Tạo helper test-only để drain production jobs, không copy worker logic:

```text
process_worker_until_idle(project_id, pool, files)
```

Helper phải:

```text
gọi index_worker::process_once lặp bounded
xử lý graph_reconciliation::process_reconciliation_once theo production flow
fail ngay khi job failed
phân biệt skipped/completed
có timeout/bounded iteration
```

Diagnostic an toàn:

```text
project_id
job id/path/status/attempts
old/new checksum
relation status/reason
index_version/graph_version
```

Không ghi database URL, token, password, JWT hoặc full source.

## 6. Stage assertions cho từng mutation

Mỗi test phải assert theo thứ tự:

```text
1. baseline relation current
2. FileService mutation checksum
3. mutation job tồn tại đúng project/path/checksum
4. job completed, không failed/skipped
5. code_index_files checksum mới hoặc row absent sau delete
6. code_index_tests transition/invalidation
7. reconciliation job/metadata current nếu relation còn tồn tại
8. search relation=tests result
```

Không dùng `sleep` cố định. Dùng bounded polling hoặc in-process drain có giới hạn.

### Helper query baseline relation

Query theo project và test path, không hardcode ID từ project khác:

```sql
SELECT e.id,e.test_file_id,e.source_file_id,e.test_name,
       e.resolution_status,e.resolution_reason,
       e.target_path_hint,e.test_sha256_snapshot,
       e.source_sha256_snapshot,e.index_version,e.graph_version
FROM code_index_tests e
JOIN code_index_files tf
  ON tf.id=e.test_file_id AND tf.project_id=e.project_id
WHERE e.project_id=? AND tf.path=? AND e.test_name=?
ORDER BY e.id DESC
LIMIT 1
```

## 7. Case A — modify test endpoint

Fixture:

```rust
#[forgerust_test = "src/auth.rs"]
#[test]
fn register_test() { assert!(true); }
```

Flow:

```text
1. initial source/test index qua process_once
2. assert relation resolved/current
3. ghi old test checksum/index/graph version
4. FileService::write_file test với checksum điều kiện
5. drain production worker job
6. assert test checksum mới
7. assert old snapshot không còn current
8. nếu relation resolve lại, assert test snapshot mới
9. assert search chỉ trả current relation
```

Nếu changed fixture xóa target attribute:

```rust
#[test]
fn register_test() { assert!(true); }
```

thì expected final state là stale/unresolved/non-current hoặc row bị xóa theo contract; không yêu cầu resolved relation mới.

## 8. Case B — modify source endpoint

Flow:

```text
1. baseline resolved relation
2. ghi old source checksum/source snapshot
3. FileService::write_file source với checksum điều kiện
4. drain source worker job
5. assert source checksum mới
6. assert old source snapshot không current
7. assert relation revalidated/resolved mới hoặc stale rõ reason
8. search không trả old evidence
```

Không chỉ re-index test endpoint. Source invalidation phải được chứng minh theo project/file ID scope.

## 9. Case C/D — delete endpoint

### Delete test

```text
1. baseline relation current
2. đọc checksum qua FileService
3. FileService::delete_file(test_path, checksum)
4. drain delete job/worker
5. assert test file projection theo delete contract
6. assert relation không current/resolved
7. search relation=tests không trả deleted test
```

### Delete source

```text
1. baseline relation current
2. FileService::delete_file(source_path, checksum)
3. drain delete job/worker
4. assert source projection deleted/invalidated
5. assert related relation stale/deleted/non-current
6. search không trả relation tới source đã xóa
```

Nếu delete projection hard-delete làm FK cascade row, ghi `row deleted` thay vì đợi `stale`.

## 10. Idempotency và project isolation

### Re-run mutation

```text
reprocess same job/rewrite same bytes theo production contract
assert no duplicate logical relation
assert final snapshot stable
```

Nếu không có failure injection, ghi retry atomicity `PARTIAL`; happy-path re-index idempotency vẫn phải PASS.

### Project isolation

Tạo project B với path/test name tương tự project A:

```text
mutate/delete project A
assert project B relation/checksum/status unchanged
```

Mọi query và update phải bind `project_id`.

## 11. Subprocess scope

R25 dùng production worker entrypoint in-process như R24 để đóng mutation lifecycle. Không được đổi status subprocess thành PASS.

Acceptance matrix phải tách:

```text
in-process production worker mutation: PASS/PARTIAL
subprocess watcher mutation: DEFERRED/BLOCKED
```

Nếu R25 muốn đóng subprocess, phải có observer runtime thật như R24 scope đã yêu cầu; không suy ra từ in-process test.

## 12. Acceptance R25

### PASS theo in-process production worker scope

```text
initial relation current
modify test propagation PASS
modify source propagation PASS
delete test/source không còn current relation
checksum snapshots đúng
publication/search current đúng contract
project isolation PASS
no duplicate relation
```

### PARTIAL/DEFERRED

```text
modify test PASS nhưng source/delete chưa chạy
initial + mutation in-process PASS nhưng subprocess watcher mutation DEFERRED
retry atomicity PARTIAL nếu chưa có failure injection
rename graph publication DEFERRED
```

### BLOCKED

```text
mutation không đi qua FileService/production worker
job failed/skipped nhưng coi PASS
old stale snapshot trả resolved/current
deleted endpoint còn current
cross-project leak
direct relation SQL trong test
MCP bị trộn vào R25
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

R25 report phải ghi riêng:

```text
initial relation
modify test
modify source
delete test
delete source
project isolation
idempotency
publication/search
subprocess scope
ignored tests
```

## 14. Thứ tự code R25

```text
1. Giữ baseline R24 initial production worker test.
2. Tạo bounded drain helper dùng process_once production.
3. Implement Case A modify test.
4. Verify current/stale/search evidence.
5. Implement Case B modify source.
6. Implement Case C delete test.
7. Implement Case D delete source.
8. Thêm idempotency/project isolation assertions.
9. Giữ subprocess scope tách biệt.
10. Chạy targeted/full validation.
11. Commit scope R25 riêng, không trộn MCP.
12. Push branch riêng và xác nhận remote CI đúng SHA.
13. Viết `revision-25-rp.md` bằng evidence thật.
```

## 15. Kết luận

R24 đã đóng initial relation creation qua production worker entrypoint. R25 tiếp tục đúng path đó:

```text
FileService mutation
 -> production worker process_once
 -> relation snapshot/invalidation
 -> reconciliation/publication
 -> search current guard
```

Không quay lại sửa initial parameter binding đã PASS, không direct relation INSERT, không claim subprocess watcher từ in-process evidence và không mở MCP.
