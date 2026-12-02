# Phase 2 — Project Worker Subprocess

> Status: Phase 2A–2I implementation in progress / đang triển khai Phase 2A–2I

## Trạng thái triển khai / Implementation status

- [x] Worker settings và pool riêng.
- [x] Worker context cố định `project_id`.
- [x] Worker database guard chống cross-project access.
- [x] CLI `forgerust worker --project-id`.
- [x] Worker runner thực tế, heartbeat và graceful lifecycle.
- [x] File watcher ghi durable index jobs.
- [x] WorkerManager và activate/deactivate/restart/status API.
- [x] IndexWorker đọc durable jobs và lưu file/symbol index trong transaction.
- [x] Initial scan và reconcile checksum trước khi worker chạy active.
- [x] Graceful shutdown server dừng worker trước khi đóng database pool.
- [x] Index receipt audit cho job completed/failed.
- [x] Worker process monitor tự gỡ worker đã thoát.
- [x] Server graceful shutdown gọi WorkerManager và đóng worker trước server pool.
- [x] WorkerSettings lấy từ Settings/environment khi server khởi động.
- [x] Unit coverage cho watcher path filtering.
- [x] Worker xử lý hàng đợi liên tục; integration test subprocess thật xác nhận watcher tự index khi tạo, sửa, xóa file.
- [x] Integration test cho activate/restart/deactivate qua API và CLI, chặn mở trùng và xác nhận worker không xử lý queue/index của project khác.
- [x] Integration test SIGTERM với server thật: hai worker do server quản lý đã thoát và được thu hồi, trạng thái MariaDB là `stopped`, còn worker độc lập do CLI mở vẫn chạy. Test: `server_sigterm_stops_all_managed_workers` trong `tests/projects_api.rs`.

## Mục tiêu / Objective

Mỗi project active chạy trong một subprocess worker riêng. Worker dùng lại các service nền tảng của ForgeRust nhưng có database pool, lifecycle và project scope độc lập.

Each active project runs in its own worker subprocess. Workers reuse ForgeRust platform services while keeping an independent database pool, lifecycle, and project scope.

## Kiến trúc / Architecture

```text
forgerust server
├── Server MySqlPool: tối đa 10
├── Project A Worker
│   └── MySqlPool: tối đa 2
├── Project B Worker
│   └── MySqlPool: tối đa 2
└── Project C Worker
    └── MySqlPool: tối đa 2
```

Worker A lỗi hoặc pool A bị hỏng không được làm server hoặc worker khác dừng theo.

A failure in Worker A or its pool must not stop the server or other workers.

## Pool configuration / Cấu hình pool

Mặc định:

```env
DB_MAX_CONNECTIONS=10
WORKER_DB_MAX_CONNECTIONS=2
MAX_ACTIVE_WORKERS=20
DB_ACQUIRE_TIMEOUT_SECS=5
WORKER_DB_ACQUIRE_TIMEOUT_SECS=5
```

Ngân sách tối đa:

```text
server pool + active workers × worker pool
10 + (20 × 2) = 50 connections
```

MariaDB nên có tối thiểu khoảng 60 connections để dành phần dự phòng cho migration, CLI, health check và công cụ quản trị.

MariaDB should allow roughly 60 connections to reserve capacity for migrations, CLI commands, health checks, and administration tools.

## Phase 2A — Worker settings

### Files to modify / File sửa

```text
src/config/settings.rs
src/config/mod.rs
.env.example
```

Thêm `WorkerSettings`:

```rust
pub struct WorkerSettings {
    pub max_connections: u32,
    pub acquire_timeout_secs: u64,
    pub max_active_workers: usize,
}
```

Validate pool, timeout và worker limit đều lớn hơn zero.

Validate that pool size, timeout, and worker limit are greater than zero.

## Phase 2B — Worker context và database guard

### Files to add / File thêm

```text
src/worker/mod.rs
src/worker/context.rs
src/worker/db_guard.rs
src/worker/repository.rs
src/worker/error.rs
```

### WorkerContext

```rust
pub struct WorkerContext {
    pub project_id: u64,
    pub pool: MySqlPool,
    pub file_service: FileService,
}
```

`project_id` được gắn cố định khi worker khởi động.

`project_id` is fixed when the worker starts and cannot be changed during its lifetime.

### WorkerDbGuard

```rust
pub struct WorkerDbGuard {
    pool: MySqlPool,
    project_id: u64,
}
```

Guard cung cấp các thao tác scoped:

```text
get_project()
update_project_status()
update_heartbeat()
insert_file_event()
insert_execution_receipt()
find_project_file_event()
```

Worker không được dùng trực tiếp `sqlx::query` hoặc pool raw cho nghiệp vụ project.

Workers must not use raw `sqlx::query` or the raw pool for project business operations.

Mọi query phải tự bind `project_id` từ guard. Không nhận project ID tùy ý từ request hoặc event bên ngoài.

Every query must bind the project ID owned by the guard. Project IDs from external requests or events must not be accepted.

Nếu phát hiện scope violation:

```text
log error
worker status = error
worker exits safely
```

## Phase 2C — Worker CLI

### Files to modify / File sửa

```text
src/cli/command.rs
src/cli/dispatcher.rs
src/cli/commands/mod.rs
```

### File to add / File thêm

```text
src/cli/commands/worker.rs
```

Command:

```bash
forgerust worker --project-id 3
```

Worker chỉ nhận `project_id`, không nhận `root_path` từ command line.

The worker accepts only `project_id`; it must not accept `root_path` from the command line.

Startup flow:

```text
1. Đọc Settings.
2. Tạo pool riêng theo WorkerSettings.
3. Kiểm tra project tồn tại.
4. Kiểm tra project đang active.
5. Tạo WorkerContext và WorkerDbGuard.
6. Cập nhật status = starting.
7. Chạy worker loop.
8. Cập nhật status = active.
9. Shutdown và đóng pool.
```

## Phase 2D — Worker lifecycle

### Files to add / File thêm

```text
src/worker/runner.rs
src/worker/lifecycle.rs
src/worker/signal.rs
src/worker/heartbeat.rs
```

Trạng thái:

```text
starting
active
stopping
stopped
error
```

Worker loop:

```text
start
  -> validate project scope
  -> status starting
  -> start heartbeat
  -> status active
  -> wait for task/event
  -> process task
  -> update heartbeat
  -> shutdown
```

Heartbeat chạy mỗi 15–30 giây. Retry database phải có giới hạn và backoff, không retry vô hạn.

The heartbeat runs every 15–30 seconds. Database retries must be bounded and use backoff.

## Phase 2E — Worker Manager

### Files to add / File thêm

```text
src/worker/manager.rs
src/worker/process.rs
```

### Files to modify / File sửa

```text
src/app_state.rs
src/bootstrap/startup.rs
src/server/router.rs
```

`WorkerManager` cung cấp:

```text
start(project_id)
stop(project_id)
restart(project_id)
status(project_id)
stop_all()
```

Manager phải:

- Kiểm tra project trước khi start.
- Không spawn worker trùng.
- Lưu process ID.
- Theo dõi child process.
- Cập nhật `project_workers`.
- Enforce `MAX_ACTIVE_WORKERS`.
- Dừng toàn bộ worker khi server shutdown.

## Phase 2F — Worker API

### Files to modify / File sửa

```text
src/modules/projects/dto.rs
src/modules/projects/handler.rs
src/modules/projects/service.rs
src/modules/projects/mod.rs
```

Endpoints:

```http
POST /api/projects/{id}/activate
POST /api/projects/{id}/deactivate
POST /api/projects/{id}/restart
GET  /api/projects/{id}/worker
```

Tất cả endpoint yêu cầu Authentication và role `Admin`.

All endpoints require Authentication and the `Admin` role.

### Activate

```text
1. Kiểm tra project tồn tại.
2. Kiểm tra chưa có worker active.
3. Kiểm tra chưa vượt max worker.
4. Tạo worker record.
5. Spawn subprocess.
6. Lưu PID.
7. Trả status starting hoặc active.
```

### Deactivate

```text
1. Tìm worker theo project_id.
2. Gửi shutdown signal.
3. Chờ timeout.
4. Kill nếu không thoát.
5. Cập nhật stopped.
6. Đặt project inactive.
```

### Restart

```text
1. Stop worker cũ.
2. Chờ worker thoát.
3. Start worker mới.
```

## Phase 2G — FileService integration

FileService hiện đã có:

- Root confinement.
- Traversal và symlink protection.
- SHA-256 checksum.
- Atomic write.
- `.forgerust/excerpt`.

Các file cần tiếp tục tích hợp:

```text
src/modules/projects/project_file.rs
src/modules/projects/service.rs
```

Mục tiêu:

- CLI tạo project dùng FileService.
- Worker chỉ dùng FileService.
- Worker không gọi trực tiếp `std::fs`.
- `.forgerust/project.json` dùng policy nội bộ của FileService.
- `.forgerust/excerpt` đọc/ghi qua FileService.
- Write/update/delete đều kiểm tra checksum.

## Phase 2H — Database scope

Các bảng worker phải có `project_id`:

```text
project_workers
project_file_events
execution_receipts
code_index_files
code_graph_nodes
```

Nếu thiếu field hoặc index, thêm migration:

```text
migrations/<timestamp>_add_worker_scope_fields.up.sql
migrations/<timestamp>_add_worker_scope_fields.down.sql
```

Mọi bảng cần index theo `project_id`.

## Phase 2I — Tests

### Unit tests

```text
tests/worker_db_guard.rs
tests/worker_context.rs
tests/file_service.rs
tests/file_path_policy.rs
```

Kiểm tra:

- Worker A không đọc project B.
- Worker A không update project B.
- Worker A không insert event cho project B.
- `project_id` không đổi.
- Query scope luôn được bind.
- Worker pool dùng đúng max connections.

### Integration tests

```text
tests/worker_lifecycle.rs
tests/worker_manager.rs
tests/projects_worker_api.rs
```

Kiểm tra:

- Activate tạo subprocess.
- Activate lần hai không tạo duplicate.
- Deactivate dừng đúng PID.
- Restart thay worker cũ.
- Worker lỗi chuyển `error`.
- Server shutdown dừng tất cả worker.
- Max active workers được enforce.
- Worker A lỗi không làm Worker B hoặc server dừng.

## Thứ tự code / Implementation order

```text
1. WorkerSettings
2. WorkerContext
3. WorkerDbGuard
4. Worker pool factory
5. Worker CLI
6. Worker runner/lifecycle
7. WorkerManager
8. Activate/deactivate/restart API
9. FileService integration
10. Heartbeat
11. Integration tests
12. Server graceful shutdown
```

## Quyết định đã chốt / Final decisions

```text
Server pool:
  max 10

Worker pool:
  max 2 cho mỗi process

Worker limit:
  max 20

Database access:
  mỗi worker dùng pool riêng

Isolation:
  WorkerDbGuard bắt buộc project_id scope

Filesystem:
  mọi thao tác qua FileService

Worker input:
  chỉ nhận project_id

Server responsibility:
  quản lý lifecycle subprocess
```
