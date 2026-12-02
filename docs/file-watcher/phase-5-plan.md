# Phase 5 — Lifecycle và Test: Kế hoạch triển khai

## Mục tiêu

Hoàn thiện độ tin cậy vận hành của project worker sau khi Phase 4 API đã hoàn thành. Phase 5 tập trung vào lifecycle đầy đủ, crash/recovery, giới hạn worker, graceful shutdown và bộ integration test database thật.

## Phạm vi

### Worker lifecycle

Các trạng thái hợp lệ:

```text
starting
active
stopping
stopped
error
```

Luồng chuẩn:

```text
activate
  -> starting
  -> active
  -> heartbeat/process events
  -> stopping
  -> stopped
```

Luồng lỗi:

```text
worker crash
  -> manager phát hiện
  -> project_workers = error
  -> project status phản ánh lỗi
  -> queue không mất job
  -> restart có thể phục hồi
```

## 1. Heartbeat và stale worker

Kiểm tra:

- heartbeat ghi đúng project/process ID;
- heartbeat không cập nhật nhầm project;
- process chết làm worker record stale;
- manager không coi PID cũ là worker active;
- worker mới có thể claim lại sau khi worker cũ chết;
- stale lease không làm mất index job.

Acceptance:

```text
heartbeat tăng theo chu kỳ
worker chết được phát hiện
status chuyển error/stopped theo contract
restart tạo process ID mới
queue tiếp tục xử lý
```

## 2. Graceful shutdown

### Worker shutdown

Khi nhận SIGTERM/Ctrl+C:

```text
ngừng nhận event mới
hoàn tất job đang an toàn hoặc trả job về queue
dừng watcher
ghi stopped
đóng worker pool
thoát process
```

### Server shutdown

Khi server dừng:

```text
stop_all managed workers
chờ worker thoát
đóng server pool sau worker
không dừng worker độc lập ngoài quyền quản lý
```

Kiểm tra không có:

- worker process mồ côi;
- project status active nhưng không có worker;
- job processing vĩnh viễn không lease recovery;
- connection pool không được đóng.

## 3. Crash recovery

Tạo fixture worker riêng để kiểm tra:

1. Worker claim job rồi thoát.
2. Lease hết hạn.
3. Worker mới claim lại.
4. Job hoàn tất hoặc failed đúng max attempts.
5. Không duplicate projection.
6. Graph/index version không lùi.

Không dùng `kill -9` trên project vận hành thật nếu chưa có backup. Dùng fixture project hoặc test process riêng.

## 4. WorkerManager hardening

Kiểm tra:

- activate lần hai trả Conflict;
- restart dừng đúng PID cũ;
- deactivate idempotent;
- worker PID cũ không được stop worker mới;
- `MAX_ACTIVE_WORKERS` được enforce;
- một worker lỗi không làm worker khác hoặc server dừng;
- child process được reap;
- manager tự gỡ child đã thoát;
- project không active không spawn worker.

## 5. Queue và watcher lifecycle

Kiểm tra:

- event trước worker start được durable queue giữ lại;
- event trong lúc worker restart không mất;
- pending job không duplicate bất thường;
- processing job lease recovery;
- source checksum mới thắng revision cũ;
- excluded event không enqueue;
- watcher dừng sau deactivate;
- watcher không enqueue sau shutdown.

## 6. Database isolation

Mọi lifecycle test phải xác nhận:

- worker A chỉ đọc/ghi project A;
- worker B chỉ đọc/ghi project B;
- heartbeat/project_workers không cross-project;
- index jobs không bị worker khác claim;
- reconciliation jobs không bị worker khác publish;
- API route project A không đọc status/queue project B.

## 7. API lifecycle tests

Tạo hoặc hoàn thiện:

```text
tests/projects_worker_api.rs
tests/worker_lifecycle.rs
tests/worker_manager.rs
tests/server_shutdown_workers.rs
tests/worker_crash_recovery.rs
tests/worker_scope_isolation.rs
```

Test bắt buộc:

```text
activate_starts_worker
activate_twice_returns_conflict
deactivate_stops_worker
deactivate_is_idempotent
restart_replaces_pid
worker_status_reports_heartbeat
worker_crash_is_recorded
stale_worker_can_be_recovered
max_active_workers_is_enforced
worker_a_does_not_claim_project_b_job
server_shutdown_stops_managed_workers
independent_cli_worker_is_not_killed_by_server
watcher_stops_after_deactivate
pending_job_survives_worker_restart
```

## 8. Test database thật

Test fixture phải:

- dùng MariaDB test database;
- chạy migration trước test;
- tạo project với root tạm;
- dọn project/process sau test;
- không xóa dữ liệu project thật;
- không dùng SQL để giả lập worker completion nếu có CLI/service thật;
- ghi rõ PID, status, queue state và version.

## 9. Operational smoke project 10

Chỉ chạy trên project 10 sau khi fixture tests pass:

```bash
forgerust project worker --project-id 10
forgerust project deactivate --project-id 10
forgerust project activate --project-id 10
forgerust project restart --project-id 10
forgerust project deactivate --project-id 10
```

Ghi lại:

```text
project status/is_active
worker PID trước/sau
heartbeat
index pending/processing/failed
reconciliation pending/processing/failed
index_version
graph_version
source mutation check
```

Không clean rebuild project 10 chỉ để test lifecycle. Nếu cần rebuild, phải dừng worker trước và ghi riêng evidence.

## 10. Files dự kiến

Production:

```text
src/modules/projects/worker_manager.rs
src/modules/projects/worker_handler.rs
src/worker/runner.rs
src/worker/heartbeat.rs
src/worker/file_watcher.rs
src/modules/code_index/job_queue.rs
src/modules/code_index/graph_reconciliation.rs
src/bootstrap/startup.rs
```

Tests:

```text
tests/projects_api.rs
tests/projects_worker_api.rs
tests/worker_lifecycle.rs
tests/worker_manager.rs
tests/worker_crash_recovery.rs
tests/worker_scope_isolation.rs
tests/server_shutdown_workers.rs
```

## 11. Error và audit contract

Mỗi lifecycle failure phải ghi:

```text
project_id
process_id
status trước/sau
error message nội bộ
attempt
last heartbeat
queue state
timestamp
```

Không trả chi tiết nhạy cảm ra API. API dùng `AppError` thống nhất:

```text
401 thiếu authentication
403 thiếu Admin
404 project/worker không tồn tại
409 conflict/trùng worker/limit
500 lỗi nội bộ
```

## 12. Validation commands

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test projects_api -- --test-threads=1
cargo test --test worker_watcher -- --test-threads=1
cargo test --test worker_lifecycle -- --test-threads=1
cargo test --test worker_crash_recovery -- --test-threads=1
cargo test --test worker_scope_isolation -- --test-threads=1
cargo test --test server_shutdown_workers -- --test-threads=1
cargo test --all-targets --no-fail-fast
```

## Definition of Done

Phase 5 hoàn thành khi:

- Worker lifecycle state machine được kiểm chứng.
- Heartbeat và stale worker recovery hoạt động.
- Crash recovery không mất hoặc duplicate job.
- Graceful worker/server shutdown pass.
- MAX_ACTIVE_WORKERS được enforce.
- Worker A/B isolation pass.
- Watcher dừng đúng lifecycle.
- API/CLI lifecycle regression pass.
- MariaDB integration tests pass.
- Project 10 smoke không có failed job mới chưa giải thích.
- Có báo cáo evidence thực tế.

Sau khi đạt:

```text
Phase 5 — Lifecycle và test: Hoàn thành
Project Worker Manager plan: hoàn tất
```

