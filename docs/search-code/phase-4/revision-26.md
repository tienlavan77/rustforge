# Giai đoạn 4 — Revision 26
## Hướng dẫn code tiếp sau báo cáo Revision 25

> Ngày: 2026-12-03
>
> Phạm vi: sửa **FileService/worker-managed fixture lifecycle** để mutation test thật sự tạo được source/test file trước khi kiểm tra modify/delete relation.
>
> R25 đã PASS initial relation creation, nhưng mutation test dừng bằng `FileNotFound` trước mutation assertion. R26 không claim mutation và không thêm relation SQL mới; phải đóng fixture lifecycle trước.
>
> MCP không thuộc revision này. Không tạo `src/mcp`, không thêm MCP dependency/test và không sửa MCP plan.

## 1. R25 đã nghiệm thu được chưa?

### Đã PASS

```text
initial production relation creation: PASS
production worker entrypoint: PASS
bounded process_once/reconciliation helper: PASS implementation
current/stale/delete search fixture semantics: PASS
idempotent production boundary: PASS
```

### Chưa nghiệm thu

```text
modify test relation mutation: DEFERRED
modify source relation mutation: DEFERRED
delete test/source relation mutation: DEFERRED
subprocess watcher mutation: DEFERRED/BLOCKED
```

Lý do trực tiếp:

```text
FileService/worker-managed fixture lifecycle -> FileNotFound
mutation assertion chưa chạy
```

Kết luận:

```text
R25 chưa nghiệm thu mutation.
Phase 4 vẫn PARTIAL.
```

## 2. Mục tiêu R26

R26 chỉ có prerequisite đầu tiên:

```text
tạo project root qua FileService
 -> tạo source/test file qua FileService
 -> worker index initial relation
 -> đọc lại file thành công qua FileService
 -> mutate cùng file qua FileService
```

Sau khi lifecycle ổn định mới chạy:

```text
modify test
modify source
delete test/source
```

Không dùng `std::fs::write` hoặc thao tác filesystem ngoài FileService để tạo fixture rồi giả định worker quản lý được file.

## 3. Audit root cause `FileNotFound`

Đọc implementation thật trước khi sửa:

```text
src/modules/files/service.rs
src/modules/files/*
src/worker/file_watcher.rs
src/worker/index_worker.rs
src/modules/code_index/job_queue.rs
tests/worker_watcher.rs
```

Xác định chính xác `FileNotFound` xảy ra ở:

```text
FileService::create_project_root
FileService::write_file
FileService::read_file
FileService::delete_file
watcher root registration
worker read_file
fixture mutation read-back
```

Report R26 phải ghi:

```text
operation
project_id
relative path
parent directory state nếu cần
worker PID/status
first failing file boundary
```

Không ghi full source, secret hoặc credential URI.

### Các nguyên nhân cần loại trừ

```text
project root chưa được tạo trước write_file
parent src/tests chưa được tạo qua FileService
FileService path resolver dùng root khác với worker watcher root
fixture dùng `tests/auth.rs` nhưng service không tạo parent directory
worker delete/re-index đã xóa file trước mutation
test đọc path absolute khác project-relative path
cleanup chạy quá sớm
```

Không đoán nguyên nhân từ tên lỗi; thêm assertion ngay sau từng FileService operation.

## 4. Sửa fixture lifecycle đúng boundary

### 4.1. Tạo project root trước mọi file operation

Flow bắt buộc:

```text
INSERT project
 -> FileService::create_project_root(project_id)
 -> assert root exists qua FileService contract
 -> FileService::write_file(source)
 -> FileService::write_file(test)
```

Nếu `create_project_root` tạo chỉ root mà không tạo thư mục con, `FileService::write_file` phải tạo parent directory theo contract hiện có; không tạo thư mục trực tiếp trong test nếu codebase yêu cầu FileService confinement.

### 4.2. Dùng path project-relative nhất quán

```text
source = "src/auth.rs"
test = "tests/auth.rs"
```

Mọi operation phải dùng cùng relative path:

```text
write_file(project_id, path)
read_file(project_id, path)
delete_file(project_id, path, checksum)
job.path = path
code_index_files.path = path
```

Không trộn:

```text
root.join(path)
absolute path
leading slash
path đã normalize khác convention
```

### 4.3. Assert write/read trước worker

Sau mỗi write:

```text
write result checksum không rỗng
read_file cùng project/path thành công
read checksum == write checksum
```

Nếu read-back fail, dừng test tại fixture stage; không start mutation worker assertion.

## 5. Tách initial fixture và mutation fixture

Không để cleanup hoặc worker lifecycle làm mất file baseline.

### Initial phase

```text
1. create project/root
2. write source
3. write test
4. read-back source/test
5. process initial production jobs
6. assert file rows/checksums
7. assert relation current
```

### Mutation phase

```text
8. read current test/source via FileService
9. write changed bytes với expected old checksum
10. read-back changed file
11. process mutation job
12. assert new checksum/relation state/search
```

Cleanup chỉ chạy sau toàn bộ assertions và worker shutdown.

Nếu `process_once` không tự watch filesystem, enqueue mutation job bằng queue API production thật sau `write_file`; không tự INSERT `code_index_jobs` trong test.

## 6. Dùng bounded production worker drain đúng contract

Giữ helper R25 nhưng sửa để:

```text
process_once(project_id, pool, files, registry)
 -> nhận job
 -> completed/failed/skipped rõ ràng
process_reconciliation_once
 -> publish graph nếu có
```

Helper phải fail sớm với:

```text
job failed + redacted error
job skipped + reason
queue pending/processing timeout
worker source file missing
```

Không coi `process_once == false` là PASS nếu mutation job chưa terminal.

Diagnostic an toàn:

```text
project_id
path
job id/status/attempts
old/new checksum
stage
```

## 7. Case A — stabilize modify test fixture trước

Chỉ triển khai Case A trong nửa đầu R26:

```text
1. initial source/test relation current
2. read test file qua FileService
3. write changed test bytes với old checksum
4. read-back changed test
5. tìm mutation job đúng checksum
6. drain production worker
7. assert test file checksum mới
8. assert relation stale hoặc resolved mới theo contract
9. assert old test snapshot không current
10. assert search relation=tests không trả evidence cũ
```

Fixture changed vẫn giữ authoritative target hint nếu muốn relation resolve lại:

```rust
#[forgerust_test = "src/auth.rs"]
#[test]
fn register_test() {
    assert!(true);
    let changed = 1;
}
```

Nếu cố ý bỏ target hint, expected final state phải là stale/unresolved/non-current; không yêu cầu resolved row mới.

## 8. Case B/C/D chỉ sau Case A PASS

### Modify source

```text
baseline relation current
write source changed qua FileService
read-back thành công
process production job
assert source snapshot mới hoặc stale rõ reason
search loại source snapshot cũ
```

### Delete test/source

```text
read current checksum
FileService::delete_file(project_id,path,checksum)
process production delete job
assert projection/delete state
assert relation không resolved/current
search không trả deleted endpoint
```

Behavior final phải theo schema thật:

```text
hard-delete relation/file
hoặc stale/non-current relation
```

Không ép tombstone nếu codebase không có tombstone.

## 9. Kiểm tra watcher subprocess tách biệt

R26 dùng production worker in-process như R24/R25 để ổn định mutation lifecycle. Không claim subprocess watcher mutation PASS từ in-process result.

Acceptance matrix phải ghi riêng:

```text
in-process fixture lifecycle: PASS/FAIL
in-process modify test: PASS/DEFERRED
in-process modify source: PASS/DEFERRED
in-process delete: PASS/DEFERRED
subprocess watcher mutation: DEFERRED/BLOCKED
```

Nếu R26 muốn kiểm tra subprocess, chỉ thêm smoke riêng xác nhận file lifecycle; không trộn với mutation relation acceptance khi observer chưa đủ.

## 10. Project isolation và cleanup

Tạo project B hoặc giữ fixture project khác để bảo đảm sửa lifecycle không leak:

```text
project A write/mutate/delete
project B cùng relative path không đổi
```

Cleanup phải idempotent:

```text
worker shutdown trước remove_project_root
remove_project_root sau assertions
DELETE project sau file/worker cleanup
```

Nếu cleanup phát sinh `FileNotFound`, không che bằng `unwrap_or`; phân loại cleanup error và bảo đảm không làm sai mutation evidence.

## 11. Acceptance R26

### PASS

```text
project root được tạo đúng
source/test write/read qua FileService PASS
initial relation current PASS
modify test fixture read-back PASS
modify test production worker mutation PASS
old snapshot không current
search response đúng
```

Nếu Case A PASS mới có thể ghi:

```text
modify source/delete: DEFERRED nếu chưa chạy
```

### PARTIAL/DEFERRED

```text
fixture lifecycle PASS nhưng modify test chưa PASS
modify test PASS nhưng source/delete chưa chạy
in-process mutation PASS nhưng subprocess watcher mutation DEFERRED
retry atomicity PARTIAL nếu chưa có failure injection
```

### BLOCKED

```text
FileService write/read vẫn FileNotFound
worker root khác FileService root
mutation job không được enqueue/claim
job failed/skipped bị coi PASS
old stale snapshot trả current
deleted endpoint còn current
direct filesystem/SQL bypass trong live acceptance
MCP bị trộn vào R26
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

R26 report phải ghi riêng:

```text
root creation
source write/read
 test write/read
initial relation
modify test fixture mutation
modify source
 delete test/source
worker job states
relation snapshots/status
publication/search
subprocess scope
```

## 13. Thứ tự code R26

```text
1. Audit exact FileNotFound boundary.
2. Sửa project root/parent/path lifecycle qua FileService contract.
3. Thêm write/read-back assertions.
4. Giữ initial relation baseline R24.
5. Đóng Case A modify test trước.
6. Chạy Case B modify source.
7. Chạy Case C/D delete theo production contract.
8. Thêm isolation/cleanup assertions.
9. Giữ subprocess scope tách biệt.
10. Chạy targeted/full validation.
11. Commit scope R26 riêng, không trộn MCP.
12. Push branch riêng và xác nhận remote CI đúng SHA.
13. Viết `revision-26-rp.md` bằng evidence thật.
```

## 14. Kết luận

R25 **chưa nghiệm thu mutation** vì fixture dừng ở `FileNotFound`. R26 phải đóng nền tảng trước:

```text
FileService root
 -> write/read source/test
 -> initial relation
 -> modify read-back
 -> production worker mutation
 -> relation snapshot/publication/search
```

Không claim mutation từ fixture chưa tạo được file, không bỏ qua `FileNotFound`, không direct relation SQL/filesystem bypass, không mở subprocess scope giả và không mở MCP.
