# Phase 3 — File Watcher: Kế hoạch hoàn tất

## Mục tiêu

Hoàn tất nghiệm thu watcher cho từng project: theo dõi đúng source folder, bỏ qua `.forgerust/excerpt`, ghi durable index job, xử lý create/modify/delete và bảo đảm worker chỉ thao tác trong project scope.

## Trạng thái hiện tại

- `notify` watcher đã được tích hợp.
- Worker project riêng đã chạy được.
- Event file đã được chuẩn hóa thành index job.
- Index worker đã xử lý create/modify/delete.
- Exclude pattern đã được áp dụng.
- Integration test subprocess watcher đã có.

Phần còn lại là hoàn tất acceptance evidence và hardening trước khi chuyển sang Phase 4.

## 1. Xác nhận watcher scope

Kiểm tra watcher của project chỉ đăng ký:

- `projects.root_path` đúng project.
- `projects.source_folder` đúng thư mục source tương đối.
- path sau chuẩn hóa không thoát project root.
- symlink trỏ ra ngoài root bị từ chối.
- watcher project A không enqueue file của project B.

Acceptance:

```text
project A nhận event trong root A
project A không nhận event trong root B
path traversal không tạo job
absolute path không tạo job
```

## 2. Chuẩn hóa event

Chuẩn hóa các event của `notify` thành contract nội bộ:

```text
create  -> index job event_type=create
modify  -> index job event_type=modify
remove  -> index job event_type=delete
rename  -> delete cũ + create mới nếu notify tách được path
metadata/other -> bỏ qua
```

Mỗi job phải có:

```text
project_id
path
event_type
source_checksum nếu đọc được
created_at
status
```

Không enqueue duplicate bất thường khi một thao tác file phát nhiều event giống nhau.

## 3. Exclude và protected path

Kiểm tra các pattern trong `.forgerust/excerpt` hoặc cấu hình exclude:

- file bị exclude không enqueue job;
- thư mục bị exclude không descend recursive;
- `.forgerust/` luôn bị bỏ qua;
- `project.json` và exclude metadata không bị index;
- thay đổi exclude không làm worker đọc nhầm file protected.

Acceptance:

```text
excluded create -> không có index job
excluded modify -> không có index job
excluded delete -> không có index job
non-excluded file -> có job và được index
```

## 4. Durable queue và deduplication

Kiểm tra watcher chỉ enqueue durable job; watcher không tự ghi projection trực tiếp.

Các trường hợp bắt buộc:

1. Event đến khi worker đang chạy.
2. Event đến khi worker tạm dừng.
3. Worker restart sau khi job đã enqueue.
4. Cùng file nhận nhiều modify event.
5. Source checksum mới làm job cũ obsolete.

Expected:

```text
không mất job
job cũ không ghi đè revision mới
checksum mới được ưu tiên
worker restart tiếp tục queue
projection không duplicate
```

## 5. Create/modify/delete acceptance

Tạo test production path qua `FileService` và worker thật:

### Create

```text
write file
watcher enqueue
worker claim
parser chạy
file/symbol projection xuất hiện
reconciliation job được enqueue
```

### Modify

```text
write cùng path với checksum mới
edge/symbol cũ được thay thế
source checksum mới được lưu
reverse dependents được stale/re-resolve
```

### Delete

```text
delete file có checksum guard
watcher enqueue delete
worker remove projection
target dependents giữ snapshot
reconciliation job được enqueue
```

## 6. Checksum và race condition

Kiểm tra:

- modify cũ không được ghi sau modify mới;
- delete với checksum cũ bị từ chối;
- source thay đổi giữa lúc enqueue và lúc worker đọc được xử lý bằng checksum;
- transaction lỗi không xóa projection cũ;
- retry deadlock/lock timeout không tạo duplicate.

## 7. Worker lifecycle trong Phase 3

Nghiệm thu các trạng thái:

```text
worker starting -> active
worker active -> processing
worker active -> stopping
worker stopping -> stopped
worker lỗi -> error
```

Kiểm tra:

- watcher dừng khi worker deactivate;
- watcher không còn enqueue sau shutdown;
- restart không tạo hai watcher cùng project;
- server shutdown dừng watcher managed;
- worker CLI độc lập vẫn giữ đúng scope.

## 8. Test files

Tạo hoặc hoàn thiện:

```text
tests/file_service.rs
tests/worker_watcher.rs
tests/r14_candidate_lifecycle.rs
tests/watcher_queue_recovery.rs
tests/watcher_scope_isolation.rs
```

Test bắt buộc:

```text
watcher_create_indexes_file
watcher_modify_reindexes_checksum
watcher_delete_removes_projection
watcher_exclude_skips_file
watcher_ignores_metadata
watcher_deduplicates_modify_events
watcher_recovers_pending_jobs_after_restart
watcher_does_not_cross_project
watcher_stops_gracefully
```

## 9. Commands nghiệm thu

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher -- --test-threads=1
cargo test --test file_service -- --test-threads=1
cargo test --test projects_api -- --test-threads=1
cargo test --all-targets --no-fail-fast
```

Nghiệm thu project thật:

```bash
forgerust project index rebuild --project-id 10 --clean
forgerust project activate --project-id 10
forgerust project worker --project-id 10
forgerust project deactivate --project-id 10
```

Không chạy `--clean` khi worker cùng project đang active. Phải dừng worker trước.

## 10. Evidence cần ghi

Báo cáo Phase 3 phải ghi:

```text
worker PID
root/source_folder
watcher start/stop time
create/modify/delete path
job id/status/attempts
source checksum trước/sau
file/symbol counts
index_version
graph_version
reconciliation status
excluded path evidence
cross-project isolation evidence
source mutation check
```

## Definition of Done

Phase 3 hoàn tất khi:

- watcher theo dõi đúng root/source folder;
- create/modify/delete đều tạo và xử lý job đúng;
- exclude/protected path không bị index;
- checksum/race guard hoạt động;
- queue durable không mất job sau restart;
- không duplicate projection;
- worker không cross-project;
- graceful shutdown dừng watcher;
- test watcher và full regression pass;
- có báo cáo evidence thực tế.

Sau khi đạt Definition of Done, cập nhật `docs/project-worker-manager.md`:

```text
Phase 3 — File watcher: Hoàn thành
Phase 4 — Project API: Bắt đầu
```
