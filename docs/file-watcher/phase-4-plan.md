# Phase 4 — Project API: Kế hoạch triển khai

## Mục tiêu

Hoàn thiện API quản lý project và worker sau khi Phase 3 File Watcher đã hoàn tất. API phải giữ Authentication, RBAC Admin, project scope và không cho phép request truy cập dữ liệu project khác.

## Phạm vi

### Project CRUD

```http
GET    /api/projects
GET    /api/projects/{id}
POST   /api/projects
PUT    /api/projects/{id}
DELETE /api/projects/{id}
```

Quy tắc:

- Read API yêu cầu Authentication theo policy hiện tại.
- Create/update/delete yêu cầu role `Admin`.
- Role so sánh không phân biệt hoa thường.
- Project path phải qua FileService/root policy.
- Không cho phép project trùng slug hoặc root path ngoài contract.

### Worker lifecycle API

```http
POST /api/projects/{id}/activate
POST /api/projects/{id}/deactivate
POST /api/projects/{id}/restart
GET  /api/projects/{id}/worker
```

Quy tắc:

- Tất cả endpoint worker yêu cầu `Admin`.
- Activate không tạo worker trùng.
- Deactivate gửi graceful shutdown và cập nhật status.
- Restart dừng worker cũ trước khi tạo worker mới.
- Project inactive không được tự chạy worker.
- Server không được mất worker project khác khi một worker lỗi.

## 1. Authentication/RBAC

Mỗi route phải kiểm tra:

```text
không token -> 401
token hợp lệ nhưng thiếu Admin -> 403 với mutation/lifecycle
Admin -> request được xử lý
role case-insensitive
```

Không đọc role từ JWT. Authentication Middleware phải load role từ MariaDB.

## 2. Project CRUD behavior

### Create

```text
validate name/slug
validate root path qua FileService
validate source_folder/excludes
insert project record
ghi project.json nếu policy yêu cầu
trả project DTO
```

### Read

Response cần có:

```text
id, name, slug, git_repository_url, description, language
root_path, source_folder, is_active, status
created_at, updated_at
```

Không trả secret hoặc thông tin database nội bộ.

### Update/Delete

Kiểm tra checksum/policy khi cập nhật metadata. Không đổi root path ra ngoài policy. Nếu worker active khi delete, từ chối hoặc deactivate graceful theo contract. Không xóa source directory ngoài root policy.

## 3. Worker API behavior

### Activate

```text
kiểm tra project tồn tại và active
kiểm tra worker hiện tại
kiểm tra MAX_ACTIVE_WORKERS
spawn subprocess
ghi process_id/project_workers
trả starting hoặc active
```

### Deactivate

```text
tìm worker theo project_id
gửi graceful signal
chờ timeout
kill an toàn nếu cần
cập nhật project_workers = stopped
cập nhật project status/is_active
```

### Restart

Dừng worker cũ, chờ process thoát, rồi activate worker mới; không có hai worker cùng active.

### Status

```json
{
  "project_id": 10,
  "status": "active",
  "process_id": 12345,
  "last_heartbeat_at": "..."
}
```

## 4. Scope và isolation

Mọi handler lấy `project_id` từ route và truyền vào service/repository scoped.

Kiểm tra:

- API project A không trả dữ liệu project B.
- Body/query không override route project ID.
- Worker A không claim queue project B.
- Candidate/graph/context chỉ thuộc project được yêu cầu.

## 5. Error contract

```text
401 Unauthorized   thiếu authentication
403 Forbidden      thiếu role Admin hoặc vượt policy
404 Not Found      project/worker không tồn tại
409 Conflict       worker trùng hoặc project conflict
422 Bad Request    dữ liệu project/path không hợp lệ
500 Internal       lỗi nội bộ không lộ chi tiết
```

Mọi lỗi dùng `AppError`.

## 6. API tests

Tạo hoặc hoàn thiện:

```text
tests/projects_api.rs
tests/projects_worker_api.rs
tests/project_scope_api.rs
```

Test bắt buộc:

```text
projects_list_requires_authentication
project_create_requires_admin
project_update_requires_admin
project_delete_requires_admin
worker_activate_requires_admin
worker_deactivate_requires_admin
worker_restart_requires_admin
worker_status_respects_scope
activate_twice_does_not_spawn_duplicate
restart_replaces_old_worker
deactivate_stops_worker
project_a_cannot_read_project_b_worker
project_a_cannot_read_project_b_index
server_shutdown_stops_managed_workers
```

## 7. CLI parity

CLI và API phải gọi chung service:

```bash
forgerust project create
forgerust project activate --project-id 10
forgerust project deactivate --project-id 10
forgerust project restart --project-id 10
forgerust project worker --project-id 10
```

CLI không tự query bảng hoặc tự triển khai lifecycle khác WorkerManager.

## 8. Files dự kiến sửa

```text
src/modules/projects/dto.rs
src/modules/projects/handler.rs
src/modules/projects/service.rs
src/modules/projects/worker_handler.rs
src/modules/projects/worker_manager.rs
src/modules/projects/mod.rs
src/server/router.rs
src/shared/error/app_error.rs
```

Test files:

```text
tests/projects_api.rs
tests/projects_worker_api.rs
tests/project_scope_api.rs
```

## 9. Validation

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test projects_api -- --test-threads=1
cargo test --test projects_worker_api -- --test-threads=1
cargo test --test project_scope_api -- --test-threads=1
cargo test --test worker_watcher -- --test-threads=1
cargo test --all-targets --no-fail-fast
```

Operational smoke sau production change:

```bash
forgerust project worker --project-id 10
forgerust project deactivate --project-id 10
forgerust project activate --project-id 10
forgerust project restart --project-id 10
forgerust project deactivate --project-id 10
```

## Definition of Done

Phase 4 hoàn thành khi:

- Project CRUD API dùng Authentication/RBAC đúng.
- Worker lifecycle API dùng WorkerManager chung.
- Activate/deactivate/restart không tạo worker trùng.
- API trả lỗi đúng contract.
- Cross-project scope test pass.
- CLI và API dùng cùng service.
- Server shutdown không bỏ sót managed worker.
- Full regression pass.
- Có báo cáo nghiệm thu thực tế.

Sau đó cập nhật:

```text
Phase 4 — Project API: Hoàn thành
Phase 5 — Lifecycle và test: Bắt đầu
```

