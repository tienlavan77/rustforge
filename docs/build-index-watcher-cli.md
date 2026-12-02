# Build Index và Watcher CLI Plan

> Status: completed / đã hoàn thành

## Mục tiêu / Objective

Cung cấp CLI và API để xây dựng Code Index ban đầu cho project đã có source, sau đó chạy watcher để theo dõi các file thay đổi và re-index tự động.

Provide CLI and API workflows to build the initial Code Index for an existing project, then watch changes and re-index automatically.

## Phạm vi source / Source scope

Không tạo file `.forgerust/sources`.

Do not create a `.forgerust/sources` file.

Phạm vi source lấy từ trường database:

```text
projects.source_folder
```

Quy tắc:

```text
source_folder != NULL
    -> watch/index root_path/source_folder

source_folder == NULL
    -> watch/index toàn bộ root_path
```

`source_folder` phải là relative path nằm trong `root_path`.

`source_folder` must be a relative path inside `root_path`.

## File loại trừ / Exclusion file

File cấu hình loại trừ:

```text
<project-root>/.forgerust/excludes
```

Ví dụ:

```text
node_modules/
target/
.git/
dist/
build/
*.log
*.min.js
```

Các path khớp file này sẽ:

- Không được watcher theo dõi.
- Không được initial scan.
- Không được Code Index.
- Không được re-index khi có event.

Matching paths are excluded from watching, initial scanning, Code Indexing, and re-indexing.

`excludes` chỉ ảnh hưởng watcher/index. FileService vẫn có thể đọc/ghi path nếu filesystem policy cho phép.

## CLI rebuild index

### Rebuild checksum-aware

Tại thư mục gốc project đã đăng ký, chạy `forgerust project index rebuild` mà không cần `--project-id`. CLI đối chiếu root trong MariaDB và xác minh ID trong `.forgerust/project.json` qua FileService. `index status` và `index files` cũng hỗ trợ cách này.

```bash
forgerust project index rebuild --project-id 3
```

Luồng:

```text
1. Đọc project.
2. Lấy root_path và source_folder.
3. Đọc .forgerust/excludes qua FileService.
4. Scan source scope.
5. Bỏ path bị exclude.
6. Đọc file qua FileService.
7. Nhận SHA-256 checksum.
8. Bỏ file checksum không đổi.
9. Chọn parser theo extension.
10. Ghi file/symbol/graph index trong transaction.
11. Ghi index receipt.
12. In thống kê.
```

### Rebuild sạch

```bash
forgerust project index rebuild \
  --project-id 3 \
  --clean
```

`--clean` chỉ xóa index/graph của project được chỉ định rồi rebuild lại. Không xóa source file và không ảnh hưởng project khác.

### Rebuild tạm một path

```bash
forgerust project index rebuild \
  --project-id 3 \
  --path packages/api/src
```

`--path` chỉ áp dụng cho lần chạy đó, không cập nhật `projects.source_folder`.

### Xem trạng thái index

```bash
forgerust project index status --project-id 3
```

Thông tin hiển thị:

```text
project_id
status
index_version
files_scanned
files_indexed
files_skipped
symbols_indexed
broken_relations
last_indexed_at
```

### Liệt kê file đã index

```bash
forgerust project index files --project-id 3
```

### Tìm callers

```bash
forgerust project graph callers \
  --project-id 3 \
  --symbol "AuthService::login"
```

## CLI quản lý excludes

Tất cả thao tác ghi file exclude phải đi qua `FileService` và ghi atomic.

### Liệt kê

```bash
forgerust project exclude list --project-id 3
```

### Thêm

```bash
forgerust project exclude add \
  --project-id 3 \
  --path node_modules/
```

### Xóa một pattern

```bash
forgerust project exclude remove \
  --project-id 3 \
  --path node_modules/
```

### Xóa toàn bộ

```bash
forgerust project exclude clear \
  --project-id 3 \
  --yes
```

`--yes` bắt buộc để tránh xóa nhầm toàn bộ policy.

Pattern phải:

- Là relative path/pattern.
- Không là absolute path.
- Không chứa `..`.
- Không chứa null byte/control character.
- Không bị duplicate.

## API quản lý source scope

Không có API riêng cho `sources` file. Source scope được quản lý qua Project CRUD:

```http
GET /api/projects/{id}
PUT /api/projects/{id}
```

Body cập nhật:

```json
{
  "source_folder": "src"
}
```

Nếu `source_folder` là `null`, watcher và index dùng toàn bộ `root_path`.

## API quản lý excludes

Tất cả endpoint yêu cầu:

```text
Authentication + Admin role
```

### Liệt kê

```http
GET /api/projects/{id}/excludes
```

### Thêm

```http
POST /api/projects/{id}/excludes
Content-Type: application/json
```

```json
{
  "path": "node_modules/"
}
```

### Xóa một pattern

```http
DELETE /api/projects/{id}/excludes
Content-Type: application/json
```

```json
{
  "path": "node_modules/"
}
```

### Xóa toàn bộ

```http
DELETE /api/projects/{id}/excludes/all
Content-Type: application/json
```

```json
{
  "confirm": true
}
```

## API Code Index

### Trạng thái

```http
GET /api/projects/{id}/index/status
```

### Rebuild

```http
POST /api/projects/{id}/index/rebuild
Content-Type: application/json
```

Body tùy chọn:

```json
{
  "clean": false,
  "path": null
}
```

Rebuild yêu cầu Admin.

### Danh sách file

```http
GET /api/projects/{id}/index/files
```

### Danh sách symbol

```http
GET /api/projects/{id}/index/symbols?path=src/auth/service.rs
```

### Callers

```http
GET /api/projects/{id}/graph/callers?symbol=AuthService::login
```

### Dependencies

```http
GET /api/projects/{id}/graph/dependencies?path=src/auth/service.rs
```

### Projection

```http
GET /api/projects/{id}/projection?path=src/auth/service.rs
```

## Watcher flow

Watcher được chạy trong subprocess worker riêng của project:

```text
forgerust server
  -> WorkerManager
      -> forgerust worker --project-id 3
```

Worker flow:

```text
1. Đọc root_path/source_folder.
2. Đọc .forgerust/excludes.
3. Khởi động watcher.
4. Initial scan source scope.
5. Ghi durable code_index_jobs.
6. IndexWorker claim job.
7. FileService đọc file và checksum.
8. Parser parse source.
9. IndexRepository ghi file/symbol/graph.
10. Ghi receipt completed/failed.
11. Chờ event thay đổi mới.
```

Event trùng được lọc bằng checksum. Event chỉ là tín hiệu; source thật luôn được đọc lại qua FileService.

Duplicate events are filtered by checksum. Events are only signals; the source is always re-read through FileService.

## Thứ tự triển khai code

```text
1. Exclude policy trong FileService.
2. CLI exclude list/add/remove/clear.
3. API exclude Admin.
4. Index rebuild CLI.
5. Index status/files/graph CLI.
6. Index API.
7. Initial scan dùng source_folder + excludes.
8. Watcher dùng source_folder + excludes.
9. Durable jobs và checksum reconcile.
10. Integration tests.
```

## Files to add / File sẽ thêm

```text
src/modules/files/exclude.rs
src/modules/projects/exclude_handler.rs
src/modules/code_index/cli.rs
src/modules/code_index/handler.rs
src/modules/code_index/dto.rs
src/cli/commands/index.rs
src/cli/commands/exclude.rs
```

## Files to modify / File sẽ sửa

```text
src/modules/files/service.rs
src/modules/files/mod.rs
src/modules/projects/mod.rs
src/modules/projects/handler.rs
src/modules/projects/model.rs
src/modules/code_index/file_scanner.rs
src/modules/code_index/index_repository.rs
src/worker/file_watcher.rs
src/worker/index_worker.rs
src/cli/command.rs
src/cli/dispatcher.rs
src/cli/commands/mod.rs
src/server/router.rs
```

## Definition of done

- CLI rebuild tạo được index ban đầu cho project có source.
- `projects.source_folder` quyết định source scope.
- `.forgerust/excludes` được áp dụng chung cho initial scan, watcher và re-index.
- CLI exclude quản lý được file policy.
- API Admin exclude hoạt động.
- API/CLI index status và files hoạt động.
- Watcher không enqueue excluded path.
- Code Index không index excluded path.
- Checksum không đổi không tạo revision mới.
- Worker scope không vượt project.
- Receipt ghi được completed/failed.
- CLI/API flow và worker indexing đã được triển khai; graph target resolution nâng cao được theo dõi riêng trong `docs/graph-edge-resolution.md`.

## Completion note / Ghi chú hoàn thành

Phạm vi build index, excludes, initial scan, watcher, durable jobs, checksum-aware re-index, worker integration và CLI/API quản lý index đã hoàn thành. Project hiện tại có thể chạy rebuild từ thư mục gốc mà không cần truyền `--project-id` nếu `.forgerust/project.json` hợp lệ.

The build-index and watcher scope is complete: exclusions, initial scan, watcher events, durable jobs, checksum-aware re-indexing, worker integration, and CLI/API index management are implemented. Advanced graph target resolution is intentionally tracked as a separate follow-up plan.
