# Phase 1 — Project Domain, DTO, Repository và Service

> Status: completed

## Mục tiêu

Hoàn thiện lớp quản lý project trước khi triển khai subprocess worker. Phase này tạo model, DTO, repository, service và CRUD API cho project.

Thứ tự triển khai:

```text
Model
  -> DTO
  -> Repository
  -> Service
  -> AppState
  -> CRUD API
  -> Tests
  -> Worker subprocess
```

## 1. Model

Thêm file:

```text
src/modules/projects/model.rs
```

Các kiểu dữ liệu dự kiến:

```text
Project
NewProject
UpdateProject
ProjectStatus
ProjectWorker
WorkerStatus
```

`Project` gồm các field:

```text
id
name
slug
root_path
git_repository_url
description
language
status
is_active
created_at
updated_at
```

`ProjectStatus` dự kiến gồm:

```text
inactive
starting
active
stopping
stopped
error
```

Model phải tương thích với kiểu dữ liệu trong migration MariaDB và có thể dùng với `sqlx::FromRow`.

## 2. DTO

Thêm file:

```text
src/modules/projects/dto.rs
```

Các DTO cần có:

```text
CreateProjectRequest
UpdateProjectRequest
ProjectResponse
ProjectListResponse
WorkerStatusResponse
```

### CreateProjectRequest

Các field dự kiến:

```text
name
slug — optional
root_path
git_repository_url — optional
description — optional
language — optional
```

Nếu `slug` không được truyền, service sẽ tự sinh từ `name`.

### UpdateProjectRequest

Cho phép cập nhật:

```text
name
slug
root_path
git_repository_url
description
language
```

Không cho client tự cập nhật trực tiếp:

```text
status
is_active
process_id
```

Các field lifecycle chỉ được thay đổi qua worker manager.

### ProjectResponse

Response trả về thông tin project công khai cần thiết, không trả password hoặc thông tin nội bộ không liên quan.

### WorkerStatusResponse

Response cho biết:

```text
project_id
process_id
status
started_at
stopped_at
last_heartbeat_at
error_message
```

## 3. Repository

Thêm file:

```text
src/modules/projects/repository.rs
```

### ProjectRepository

Các thao tác:

```text
create
find_by_id
find_by_slug
find_all
update
delete
set_status
set_active
```

Repository phải dùng parameter binding của SQLx, không nối chuỗi SQL thủ công.

### ProjectWorkerRepository

Các thao tác:

```text
create_worker
find_worker_by_project_id
find_active_worker_by_project_id
update_worker_status
update_heartbeat
delete_worker
```

Khi tạo worker, repository phải tôn trọng ràng buộc mỗi project chỉ có một worker active.

## 4. Service

Thêm file:

```text
src/modules/projects/service.rs
```

Service chịu trách nhiệm nghiệp vụ, validation và chuyển lỗi database thành `AppError`.

### Validation project

- `name` không được rỗng.
- `slug` phải hợp lệ nếu user tự nhập.
- Nếu không có slug, tự sinh slug từ name.
- Slug phải unique.
- `root_path` không được rỗng.
- `root_path` phải trỏ tới thư mục hợp lệ theo policy của ứng dụng.
- Git URL, nếu có, phải có định dạng hợp lệ.
- Language, nếu có, phải được chuẩn hóa về dạng thống nhất như `rust`, `php`, `js`, `jsx`.

### Nghiệp vụ lifecycle

- Không cho xóa project đang active.
- Không cho activate project không tồn tại.
- Không tạo worker thứ hai cho project đã có worker active.
- Không cho cập nhật trực tiếp status worker từ CRUD API.

Các method dự kiến:

```text
create_project
get_project
get_project_by_slug
list_projects
update_project
delete_project
set_project_status
```

## 5. Module và AppState

Sửa:

```text
src/modules/mod.rs
src/app_state.rs
```

Khai báo module:

```rust
pub mod projects;
```

Thêm service vào `AppState`:

```rust
pub projects: ProjectService,
```

Khởi tạo service bằng database pool hiện có.

## 6. CRUD API

Thêm file:

```text
src/modules/projects/handler.rs
```

Các endpoint:

```http
GET    /api/projects
POST   /api/projects
GET    /api/projects/{id}
PUT    /api/projects/{id}
DELETE /api/projects/{id}
```

Đăng ký routes trong:

```text
src/server/router.rs
```

Quyền truy cập dự kiến:

- Đọc danh sách và chi tiết project: tùy policy API, mặc định bảo vệ bằng Authentication nếu chứa path nội bộ.
- Tạo, sửa, xóa project: Admin.
- Activate, deactivate, restart worker: Admin ở phase worker.

## 7. Test

Thêm các file:

```text
tests/projects_repository.rs
tests/projects_service.rs
tests/projects_api.rs
```

Các trường hợp cần kiểm tra:

- Tạo project thành công.
- Tự sinh slug từ name.
- Chấp nhận slug custom.
- Từ chối slug trùng.
- Từ chối name trùng.
- Đọc project theo ID.
- Đọc project theo slug.
- Cập nhật metadata project.
- Từ chối dữ liệu rỗng hoặc path không hợp lệ.
- Xóa project inactive.
- Không xóa project active.
- Không lộ thông tin nhạy cảm trong response lỗi.

## 8. Trạng thái Phase 1 — Hoàn thành

Model, DTO, repository, service và CRUD API project đã được triển khai và kiểm thử tự động bằng token Admin tạm (create, list, get, update, delete). Các endpoint CRUD project yêu cầu Authentication và role `Admin`.

## 9. Chuyển sang Phase 2

Phase 1 đã hoàn thành. Bước tiếp theo là triển khai subprocess worker ở Phase 2.

Thêm:

```text
src/worker/
src/worker/mod.rs
src/worker/runner.rs
src/worker/file_watcher.rs
src/worker/event_processor.rs
src/worker/heartbeat.rs
src/cli/commands/worker.rs
```

CLI worker:

```bash
forgerust worker --project-id 1
```

Worker manager sẽ cung cấp:

```text
start(project_id)
stop(project_id)
restart(project_id)
status(project_id)
stop_all()
```

Phase 2 chỉ bắt đầu sau khi CRUD project hoạt động ổn định và có test integration đầy đủ.
