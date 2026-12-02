# FileService và Project Excerpt Plan

> Status: core service, Admin API, and CLI integration completed

## Mục tiêu

Tạo một `FileService` dùng chung cho toàn bộ ForgeRust. Mọi thao tác đọc, ghi, sửa, xóa và liệt kê file của mọi project phải đi qua service này.

Các module không được tự gọi trực tiếp:

```rust
std::fs::read
std::fs::write
std::fs::remove_file
tokio::fs::read
tokio::fs::write
```

ngoài phần implementation nội bộ của `FileService`.

## Kiến trúc

```text
Project API
CLI
Worker subprocess
Event processor
Các service khác
        |
        v
FileService
  ├── PathPolicy
  ├── ExcerptPolicy
  ├── ChecksumService
  └── Filesystem adapter
        |
        v
Filesystem của project
```

`FileService` nhận `project_id`, lấy `root_path` từ database và giới hạn mọi thao tác trong root của project đó.

## Vùng ngoại lệ `.forgerust/excerpt`

Mỗi project có thể có file:

```text
<project-root>/.forgerust/excerpt
```

File này chứa các pattern được phép làm ngoại lệ read/write.

Ví dụ:

```text
# Local project files
.env
config/local.toml
secrets/dev.json
generated/
*.log
```

File `.forgerust/excerpt` được quản lý qua `FileService`, không được module khác tự đọc trực tiếp.

Tên `excerpt` là file cấu hình ngoại lệ, không phải thư mục.

## Ý nghĩa excerpt

Pattern trong `.forgerust/excerpt` cho phép FileService áp dụng policy read/write đặc biệt cho các path bên trong project root.

Ví dụ:

```text
.env
config/local.toml
```

Các path này vẫn phải vượt qua toàn bộ kiểm tra root và symlink. Excerpt không được dùng để truy cập ra ngoài project.

Các path sau luôn bị từ chối:

```text
../../etc/passwd
/var/secrets
/home/user/other-project
```

## Path policy

Mọi request file phải dùng relative path:

```text
src/main.rs
config/app.json
```

Không nhận absolute path:

```text
/home/user/project/src/main.rs
```

Quy trình resolve path:

1. Tìm project theo `project_id`.
2. Lấy và canonicalize `root_path` từ database.
3. Từ chối path tuyệt đối.
4. Từ chối null byte và control character.
5. Từ chối traversal `..` thoát root.
6. Resolve target hoặc parent nếu file chưa tồn tại.
7. Kiểm tra path cuối cùng nằm trong root.
8. Kiểm tra symlink không trỏ ra ngoài root.
9. Đọc `.forgerust/excerpt` qua cùng FileService policy nội bộ.
10. Áp dụng excerpt policy.
11. Thực hiện operation.

Không cho phép:

- Xóa chính `root_path`.
- Symlink thoát ra ngoài root.
- Project A truy cập root của project B.
- Client tự truyền root path để bypass project ID.

## FileService API

Thêm module:

```text
src/modules/files/
├── mod.rs
├── service.rs
├── path_policy.rs
├── excerpt.rs
├── checksum.rs
├── model.rs
└── error.rs
```

Các method dự kiến:

```text
read_file(project_id, relative_path)
write_file(project_id, relative_path, content, expected_checksum)
update_file(project_id, relative_path, content, expected_checksum)
delete_file(project_id, relative_path, expected_checksum)
list_directory(project_id, relative_path)
create_directory(project_id, relative_path)
delete_directory(project_id, relative_path)
exists(project_id, relative_path)
metadata(project_id, relative_path)
```

Các method excerpt:

```text
read_excerpt(project_id)
add_excerpt_pattern(project_id, pattern)
remove_excerpt_pattern(project_id, pattern)
list_excerpt_patterns(project_id)
path_matches_excerpt(project_id, relative_path)
```

Không method nào được tự ghép path ngoài hàm resolve chung:

```text
resolve_project_path(project_id, relative_path)
```

## Checksum

Dùng SHA-256 cho mọi file được đọc hoặc ghi.

Response đọc file:

```json
{
  "path": "src/main.rs",
  "content": "...",
  "checksum": "sha256:..."
}
```

Request ghi/sửa/xóa:

```json
{
  "path": "src/main.rs",
  "content": "new content",
  "expected_checksum": "sha256:..."
}
```

Quy trình ghi:

1. Resolve path.
2. Đọc nội dung hiện tại nếu file đã tồn tại.
3. Tính checksum hiện tại.
4. So sánh với `expected_checksum`.
5. Nếu khác, trả `409 FILE_CHECKSUM_MISMATCH`.
6. Ghi vào file tạm cùng thư mục.
7. Flush và sync file.
8. Rename atomic.
9. Tính và trả checksum mới.

File mới có thể dùng `expected_checksum = null`. Nếu file đã tồn tại, trả conflict.

## Atomic write

Không ghi trực tiếp vào file đích:

```text
1. Tạo temporary file trong cùng thư mục.
2. Ghi content.
3. sync_all.
4. Đổi tên atomic.
5. Dọn temporary file khi lỗi.
```

Cách này tránh file hỏng khi process bị dừng giữa lúc ghi.

## Excerpt validation

Pattern được phép:

```text
.env
config/local.toml
generated/
*.log
src/generated/*
```

Hỗ trợ:

- Relative file path.
- Relative directory path.
- Wildcard cơ bản.
- Comment bắt đầu bằng `#`.
- Dòng trống.

Từ chối:

- Pattern rỗng.
- Absolute path.
- Pattern có `..` thoát root.
- Null byte.
- Control character.
- Pattern vượt giới hạn độ dài.
- Pattern trỏ tới symlink ngoài root.

Khi thêm hoặc xóa pattern:

1. Đọc toàn bộ `.forgerust/excerpt`.
2. Parse và validate toàn bộ pattern.
3. Thay đổi danh sách.
4. Ghi atomic qua FileService.
5. Trả checksum mới.

## API Admin

Thêm endpoints:

```http
GET    /api/projects/{id}/excerpt
POST   /api/projects/{id}/excerpt
DELETE /api/projects/{id}/excerpt
```

Thêm pattern:

```json
{
  "pattern": "config/local.toml"
}
```

Xóa pattern:

```json
{
  "pattern": "config/local.toml"
}
```

Các endpoint yêu cầu:

```text
Authentication + role Admin
```

API file thông thường cũng phải dùng `FileService`; không tạo endpoint nào truy cập filesystem trực tiếp.

## CLI Admin

Thêm command:

```bash
forgerust project excerpt list --project-id 3
forgerust project excerpt add --project-id 3 --pattern "config/local.toml"
forgerust project excerpt remove --project-id 3 --pattern "config/local.toml"
```

Khi chạy bên trong project và không truyền `--project-id`, CLI có thể đọc:

```text
./.forgerust/project.json
```

để xác định project.

Các thao tác CLI excerpt yêu cầu xác thực Admin hoặc cơ chế local admin phù hợp. Không cho user thường thay đổi policy.

## Model và error

Thêm các model:

```text
FileContent
FileWriteResult
FileMetadata
ExcerptPattern
FileOperation
```

Thêm lỗi:

```text
ProjectNotFound
ProjectRootMissing
InvalidRelativePath
AbsolutePathNotAllowed
PathTraversalNotAllowed
SymlinkOutsideProjectRoot
FileNotFound
PermissionDenied
ChecksumMismatch
ProtectedPath
InvalidExcerptPattern
FilesystemFailure
```

Mapping API:

```text
InvalidRelativePath       -> 400 Bad Request
ChecksumMismatch         -> 409 Conflict
FileNotFound             -> 404 Not Found
PermissionDenied         -> 403 Forbidden
PathOutsideRoot          -> 403 Forbidden
FilesystemFailure        -> 500 Internal Server Error
```

Không trả full filesystem path hoặc thông tin nhạy cảm trong production error response.

## Các file sẽ thêm

```text
src/modules/files/mod.rs
src/modules/files/service.rs
src/modules/files/path_policy.rs
src/modules/files/excerpt.rs
src/modules/files/checksum.rs
src/modules/files/model.rs
src/modules/files/error.rs
src/modules/files/dto.rs
src/modules/files/handler.rs
src/cli/commands/excerpt.rs
```

## Các file sẽ sửa

```text
src/modules/mod.rs
src/app_state.rs
src/server/router.rs
src/modules/projects/mod.rs
src/modules/projects/project_file.rs
src/modules/projects/service.rs
src/cli/command.rs
src/cli/dispatcher.rs
src/cli/commands/mod.rs
Cargo.toml
```

`Cargo.toml` dự kiến thêm dependency checksum nếu không dùng crate hiện có. Có thể dùng `sha2` hiện đang có trong project.

## Chuyển các chức năng hiện tại sang FileService

Các phần sau phải dùng FileService sau khi triển khai:

- CLI tạo project.
- Ghi `.forgerust/project.json`.
- Đọc project metadata.
- API file.
- Worker subprocess.
- File watcher event processor.
- Các tác vụ generated file.

`project_file.rs` không được tiếp tục là một filesystem bypass riêng; logic ghi metadata sẽ gọi FileService với policy nội bộ.

## Test bắt buộc

Thêm test:

```text
tests/file_service.rs
tests/file_path_policy.rs
tests/file_excerpt.rs
tests/file_checksum.rs
tests/file_api.rs
```

Các trường hợp:

- Đọc file bên trong root.
- Ghi file bên trong root.
- Sửa file với checksum đúng.
- Từ chối checksum sai.
- Tạo file mới.
- Xóa file với checksum đúng.
- Từ chối absolute path.
- Từ chối `../` traversal.
- Từ chối symlink file ra ngoài root.
- Từ chối symlink directory ra ngoài root.
- Từ chối xóa root.
- Từ chối path project khác.
- Đọc `.forgerust/excerpt`.
- Admin thêm pattern.
- Admin xóa pattern.
- User thường bị từ chối sửa excerpt.
- Atomic write khi process lỗi.
- FileService dùng được cho nhiều project độc lập.

## Trạng thái triển khai

Đã hoàn thành:

- [x] FileService dùng chung trong `AppState`.
- [x] Root-path confinement, traversal và symlink protection.
- [x] SHA-256 checksum và atomic write.
- [x] Đọc, ghi, xóa và list metadata file.
- [x] Đọc, thêm và xóa pattern `.forgerust/excerpt`.
- [x] Admin API cho excerpt.
- [x] CLI `forgerust project excerpt list/add/remove`.
- [x] Mapping `FileServiceError` sang `AppError`.
- [x] Unit tests cho checksum, excerpt parser và path policy.

Còn lại ở bước sau:

- [ ] API file read/write công khai nếu cần.
- [ ] Audit database cho file operations.
- [ ] Tích hợp worker subprocess.

## Thứ tự triển khai

### Phase A — Core FileService

- Model và error.
- PathPolicy.
- Root confinement.
- Symlink protection.
- Checksum SHA-256.
- Atomic read/write/delete.

### Phase B — Excerpt policy

- Tạo `.forgerust/excerpt`.
- Parse pattern.
- Validate pattern.
- Match path.
- Thêm/xóa/list pattern.

### Phase C — API và CLI

- AppState.
- Admin API excerpt.
- CLI excerpt commands.
- Authentication/RBAC.

### Phase D — Tích hợp

- Chuyển CLI project metadata sang FileService.
- Chuẩn bị worker dùng FileService.
- Thêm audit nếu cần.
- Chạy toàn bộ test.

Chỉ sau khi các phase này hoàn thành mới bắt đầu Phase 2 Worker subprocess.
