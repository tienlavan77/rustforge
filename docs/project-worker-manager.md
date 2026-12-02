# Project Worker Manager Plan

## Mục tiêu

ForgeRust sẽ quản lý nhiều project và chạy mỗi project bằng một subprocess riêng. Khi một project được active, server tạo worker process để theo dõi thư mục project, ghi nhận thay đổi vào database và thực hiện các tác vụ liên quan.

Mỗi project chỉ có một worker active tại một thời điểm.

## Kiến trúc tổng thể

```text
forgerust server
├── HTTP API
├── Database connection pool
├── Project Worker Manager
├── forgerust worker --project-id 1
├── forgerust worker --project-id 2
└── forgerust worker --project-id 3
```

Server chịu trách nhiệm:

- Nhận API request.
- Tạo, cập nhật và xóa project.
- Active, deactivate và restart worker.
- Tạo và theo dõi subprocess.
- Lưu process ID và trạng thái worker.
- Dừng worker khi server shutdown.

Worker chịu trách nhiệm:

- Nhận `project_id`.
- Đọc thông tin project từ MariaDB.
- Lấy `root_path` từ database.
- Theo dõi thư mục bằng crate `notify`.
- Phát hiện file create, modify, delete và rename.
- Ghi event vào database.
- Chạy các tác vụ riêng của project.
- Cập nhật heartbeat và trạng thái.

## CLI worker

Thêm mode CLI:

```bash
forgerust worker --project-id 42
```

Server sẽ tự chạy command này khi activate project. Người dùng không cần chạy worker thủ công.

Các command dự kiến:

```bash
forgerust server
forgerust migrate
forgerust status
forgerust version
forgerust worker --project-id <id>
```

Worker chỉ nhận `project_id`, không nhận trực tiếp `root_path`. Worker phải đọc path từ database để tránh bỏ qua các kiểm tra bảo mật của server.

## API dự kiến

### Project CRUD

```http
GET    /api/projects
POST   /api/projects
GET    /api/projects/{id}
PUT    /api/projects/{id}
DELETE /api/projects/{id}
```

### Điều khiển worker

```http
POST /api/projects/{id}/activate
POST /api/projects/{id}/deactivate
POST /api/projects/{id}/restart
GET  /api/projects/{id}/worker
```

Các API điều khiển worker chỉ dành cho Admin.

Quy tắc:

- Activate project đang active không được tạo worker thứ hai.
- Deactivate project không active phải idempotent.
- Restart phải dừng worker cũ trước khi tạo worker mới.
- Worker chết bất thường phải được đánh dấu `error`.

## Database schema

### Bảng `projects`

```text
projects
- id
- name
- slug
- root_path
- git_repository_url
- description
- language
- status
- active
- created_at
- updated_at
```

`root_path` là thư mục gốc được worker theo dõi.

`slug` là mã định danh URL duy nhất của project. Slug có thể do người dùng nhập hoặc được suy ra từ `name`. `git_repository_url` lưu URL repository GitHub/Git tương ứng; trường này có thể để trống cho project không dùng Git. `description` lưu mô tả project. `language` lưu ngôn ngữ chính, ví dụ `js`, `jsx`, `php` hoặc `rust`.

Các trạng thái project dự kiến:

```text
inactive
starting
active
stopping
stopped
error
```

### Bảng `project_workers`

```text
project_workers
- id
- project_id
- process_id
- status
- started_at
- stopped_at
- last_heartbeat_at
- error_message
```

Cần ràng buộc để mỗi project chỉ có một worker active.

### Bảng `project_file_events`

```text
project_file_events
- id
- project_id
- file_path
- event_type
- detected_at
- processed_at
- error_message
```

Bảng này lưu các thay đổi file và kết quả xử lý event.

## Luồng activate project

```text
POST /api/projects/{id}/activate
        |
        v
ProjectService kiểm tra project
        |
        v
Kiểm tra project đã có worker active chưa
        |
        v
Tạo record project_workers
        |
        v
Spawn subprocess:
forgerust worker --project-id <id>
        |
        v
Worker đọc project root_path từ database
        |
        v
Worker khởi động notify watcher
        |
        v
Worker cập nhật status = active
```

Server phải lưu process ID của worker và cập nhật trạng thái khởi động.

## Luồng worker

```text
Worker start
  -> đọc project từ database
  -> kiểm tra project tồn tại và đang active
  -> kiểm tra root_path
  -> cập nhật status = starting
  -> khởi tạo notify watcher
  -> cập nhật status = active
  -> chờ file events
  -> xử lý event
  -> ghi event vào database
  -> heartbeat định kỳ
```

Worker phải thoát với lỗi rõ ràng nếu:

- Không tìm thấy project.
- Project bị deactivate.
- `root_path` không tồn tại.
- Không có quyền đọc thư mục.
- Không thể kết nối database.
- Không thể khởi tạo watcher.

## File và module dự kiến

### Thư mục mới

```text
src/modules/projects/
src/worker/
```

### File mới

```text
src/modules/projects/mod.rs
src/modules/projects/model.rs
src/modules/projects/dto.rs
src/modules/projects/repository.rs
src/modules/projects/service.rs
src/modules/projects/handler.rs

src/worker/mod.rs
src/worker/runner.rs
src/worker/file_watcher.rs
src/worker/event_processor.rs
src/worker/heartbeat.rs

src/cli/commands/worker.rs
```

### File sẽ sửa

```text
src/cli/command.rs
src/cli/dispatcher.rs
src/cli/commands/mod.rs
src/server/router.rs
src/app_state.rs
src/bootstrap/startup.rs
src/modules/mod.rs
Cargo.toml
```

`Cargo.toml` sẽ thêm dependency `notify` và các dependency cần thiết cho việc quản lý subprocess nếu chưa có.

## Worker Manager

Tạo một service quản lý worker process, dự kiến đặt trong module project hoặc worker:

```text
ProjectWorkerManager
```

Service này cần có các thao tác:

```text
start(project_id)
stop(project_id)
restart(project_id)
status(project_id)
stop_all()
```

Manager phải:

- Kiểm tra project trước khi spawn.
- Ngăn duplicate worker.
- Lưu process ID.
- Theo dõi child process.
- Cập nhật trạng thái database.
- Xử lý worker exit bất thường.
- Dừng toàn bộ worker khi server shutdown.

## Shutdown

Khi server nhận `Ctrl+C` hoặc `SIGTERM`:

1. Ngừng nhận request mới.
2. Đánh dấu các worker đang stopping.
3. Gửi tín hiệu shutdown tới các worker.
4. Chờ worker thoát trong timeout.
5. Terminate process nếu quá timeout.
6. Cập nhật trạng thái worker.
7. Đóng database pool.

Worker nên xử lý shutdown signal và dừng `notify` watcher trước khi thoát.

## Xử lý worker lỗi

Nếu worker chết bất thường:

- Ghi log process exit.
- Cập nhật `project_workers.status = error`.
- Lưu `error_message`.
- Cập nhật project status.
- Không tự động restart trong phiên bản đầu.

Có thể thêm restart policy ở phase sau:

```text
never
on-failure
always
```

## Bảo mật

- Chỉ Admin được activate, deactivate hoặc restart project.
- `root_path` phải nằm trong danh sách thư mục được cho phép.
- Không cho project trỏ tới thư mục nhạy cảm tùy ý.
- Không chạy worker bằng quyền root.
- Không truyền secret hoặc password qua command line.
- Worker chỉ nhận `project_id`.
- Không cho worker đọc project đã bị deactivate.
- Kiểm tra path trước khi khởi tạo watcher.

## Testing plan

Thêm các test dự kiến:

```text
tests/projects_api.rs
tests/project_worker_manager.rs
tests/project_worker.rs
tests/project_file_events.rs
```

Các trường hợp cần kiểm tra:

- Tạo project.
- Cập nhật project.
- Activate project tạo đúng subprocess.
- Activate lần hai không tạo duplicate worker.
- Deactivate dừng đúng worker.
- Restart dừng worker cũ và tạo worker mới.
- Worker phát hiện file event.
- Event được ghi vào database.
- Worker lỗi cập nhật trạng thái `error`.
- Chỉ Admin được điều khiển worker.
- Server shutdown dừng tất cả worker con.
- Project path không hợp lệ bị từ chối.

## Trạng thái triển khai

- [x] Phase 1 — Database, model, DTO, service và Project CRUD API đã hoàn thành.
- [x] Phase 2 — Worker subprocess
- [x] Phase 3 — File watcher đã hoàn thành
- [x] Phase 4 — Project API đã hoàn thành
- [x] Phase 5 — Lifecycle và test đã hoàn thành

## Các phase triển khai

### Phase 1 — Project domain và CRUD — Hoàn thành

- [x] Tạo migration cho `projects`.
- [x] Tạo migration cho `project_workers`.
- [x] Tạo migration bổ sung `slug`, `git_repository_url`, `description` và `language`.
- [x] Chạy migration bằng CLI và xác nhận thành công.
- [x] Thêm model, DTO, repository và service cơ bản.
- [x] Thêm Project CRUD API và integration test.

### Phase 2 — Worker subprocess — Hoàn thành

- [x] Thêm CLI command `worker`.
- [x] Worker đọc project theo ID.
- [x] Worker kiểm tra project path.
- [x] Worker cập nhật trạng thái lifecycle.
- [x] Server có thể start và stop worker.

### Phase 3 — File watcher — Hoàn thành

- [x] Thêm crate `notify`.
- [x] Theo dõi recursive folder.
- [x] Chuẩn hóa file event.
- [x] Ghi event/index job vào database.
- [x] Hoàn tất nghiệm thu create/modify/delete, exclude và re-index liên tục.
- [x] Kiểm tra rename event và checksum race.
- [x] Deduplicate pending/processing event theo project/path.
- [x] Chạy operational smoke project 10 sau thay đổi queue.
- [x] Chốt báo cáo Phase 3 và chuyển sang Phase 4.

### Phase 4 — Project API — Hoàn thành

- [x] Thêm Project CRUD API.
- [x] Thêm activate/deactivate/restart API.
- [x] Thêm API xem worker status.
- [x] Gắn Authentication và RBAC Admin.

### Phase 5 — Lifecycle và test — Hoàn thành

- [x] Graceful shutdown.
- [x] Heartbeat.
- [x] Xử lý worker chết/stale PID.
- [x] Test integration với database thật.
- [x] Test nhiều project chạy song song.

## Quyết định triển khai ban đầu

Phiên bản đầu sẽ dùng subprocess thật cho mỗi project:

```text
forgerust server
  -> forgerust worker --project-id 1
  -> forgerust worker --project-id 2
  -> forgerust worker --project-id 3
```

Phase 1, Phase 2 và Phase 3 đã hoàn thành. Bước tiếp theo là Phase 4 — Project API.
