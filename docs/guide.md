# ForgeRust Guide

## Tổng quan

ForgeRust là backend Rust dùng Axum, Tokio và MariaDB/MySQL. Project hiện có:

- Authentication bằng JWT access token và refresh token.
- RBAC theo role được đọc từ MariaDB.
- AppSettings API.
- Project CRUD API.
- CLI tạo project và cài binary user.
- Migration database bằng SQLx.

## Cấu hình

Tạo `.env` trong thư mục ForgeRust hoặc cài binary để lưu cấu hình dùng chung:

```env
DATABASE_URL=mysql://user:password@127.0.0.1:3306/forgerust
AUTH_JWT_SECRET=secret-at-least-32-bytes
AUTH_JWT_ISSUER=ForgeRust
AUTH_JWT_AUDIENCE="ForgeRust API"
APP_HOST=0.0.0.0
APP_PORT=3300
```

Khi chạy binary từ thư mục project khác, CLI fallback tới:

```text
~/.config/forgerust/.env
```

## Migration

```bash
cargo run --bin forgerust -- migrate
```

Hoặc sau khi cài binary:

```bash
forgerust migrate
```

Migration tạo các bảng users, roles, refresh_tokens, app_settings, projects và project_workers.

## Chạy server

Chạy trực tiếp:

```bash
cargo run --bin forgerust-server
```

Tự build và restart khi source thay đổi:

```bash
cargo watch -w src -w migrations -w Cargo.toml -x 'run --bin forgerust-server'
```

`cargo watch -x run` cũng dùng được vì `Cargo.toml` đặt `default-run = "forgerust-server"`.

## Cài binary CLI

Build và cài binary vào user bin:

```bash
cargo run --bin forgerust -- install-bin
```

Cập nhật binary đã cài:

```bash
cargo run --bin forgerust -- install-bin --force
```

Binary được cài tại:

```text
~/.local/bin/forgerust
```

Nếu shell chưa nhận lệnh:

```bash
export PATH="$HOME/.local/bin:$PATH"
```

## Tạo project bằng CLI

Chạy trong thư mục project:

```bash
cd /path/to/project
forgerust project create --name Demo --language rust
```

Hoặc chỉ định root path:

```bash
forgerust project create \
  --name Demo \
  --root-path /path/to/project \
  --slug demo \
  --description "Demo project" \
  --language rust
```

Root path phải tồn tại và có quyền đọc/ghi. `source_folder` là thư mục tương đối tùy chọn bên trong root, dùng cho worker/index; để trống thì dùng root. CLI tạo:

```text
/path/to/project/.forgerust/project.json
```

Sau đó tạo project record trong database bằng transaction.

## Authentication

Đăng nhập:

```bash
curl -sS -X POST http://localhost:3300/api/auth/login \
  -H 'Content-Type: application/json' \
  -d '{"username":"tien.lavan","password":"YOUR_PASSWORD"}'
```

Lấy `access_token` từ response và đặt:

```bash
export TOKEN='ACCESS_TOKEN'
```

Request có bảo vệ phải gửi:

```http
Authorization: Bearer <ACCESS_TOKEN>
```

## Project CRUD API

Các endpoint hiện yêu cầu access token của user có role `admin`:

```http
GET    /api/projects
POST   /api/projects
GET    /api/projects/{id}
PUT    /api/projects/{id}
DELETE /api/projects/{id}
```

Ví dụ lấy danh sách:

```bash
curl -i http://localhost:3300/api/projects \
  -H "Authorization: Bearer $TOKEN"
```

Tạo project:

```bash
mkdir -p /tmp/demo-project
curl -i -X POST http://localhost:3300/api/projects \
  -H "Authorization: Bearer $TOKEN" \
  -H 'Content-Type: application/json' \
  -d '{"name":"Demo Project","slug":"demo-project","root_path":"/tmp/demo-project","description":"Test","language":"rust"}'
```

Tạo thành công trả `201 Created`.

Lấy một project:

```bash
curl -i http://localhost:3300/api/projects/1 \
  -H "Authorization: Bearer $TOKEN"
```

Cập nhật một phần:

```bash
curl -i -X PUT http://localhost:3300/api/projects/1 \
  -H "Authorization: Bearer $TOKEN" \
  -H 'Content-Type: application/json' \
  -d '{"description":"Updated"}'
```

Các field không gửi lên được giữ nguyên.

Xóa project inactive:

```bash
curl -i -X DELETE http://localhost:3300/api/projects/1 \
  -H "Authorization: Bearer $TOKEN"
```

## Kiểm thử

Format và compile toàn bộ targets:

```bash
cargo fmt --check
cargo check --all-targets
cargo build --bins
```

Unit test:

```bash
cargo test --lib
```

Project CRUD integration test:

```bash
cargo test --test projects_api
```

Test này tạo user Admin tạm, tạo project, đọc, cập nhật, xóa và xác nhận `404` sau khi xóa.

## Kết quả rà soát hiện tại

Đã kiểm tra thành công:

- `cargo fmt --check`
- `cargo check --all-targets`
- `cargo build --bins`
- 30 unit tests
- Project CRUD integration test
- Config tests
- API error tests

Có một test cũ cần cập nhật:

```text
tests/appsettings_api.rs
```

Test này vẫn gọi các API ghi AppSettings mà không gửi Admin token, trong khi AppSettings API hiện đã được bảo vệ theo RBAC. Vì vậy test thất bại với `401` ở bước POST. Cần bổ sung token Admin vào test trước khi coi toàn bộ test suite pass.

Các warning còn lại không làm build thất bại:

- Một số JWT claim field trong middleware chưa được đọc trực tiếp.
- `find_by_slug` hiện chưa được handler sử dụng.
- Biến `second_session` trong test auth chưa được dùng.

## Trạng thái phase

Phase 1 Project CRUD đã hoàn thành về chức năng và có integration test riêng. Worker subprocess, file watcher, heartbeat và activate/deactivate project thuộc Phase 2, chưa triển khai.

## FileService và `.forgerust/excerpt`

`FileService` là lớp dùng chung cho các thao tác filesystem của project. Các thao tác đọc, ghi, xóa và quản lý excerpt phải đi qua service này để bảo vệ project root.

Mỗi project có thể có file:

```text
<project-root>/.forgerust/excerpt
```

File này chứa các pattern ngoại lệ read/write của project. Ví dụ:

```text
# Local configuration
.env
config/local.toml
generated/
*.log
```

Pattern phải là relative path. Không dùng absolute path hoặc đường dẫn thoát root như:

```text
../../etc/passwd
/var/secrets
```

## Quản lý excerpt bằng CLI

Liệt kê pattern của project:

```bash
forgerust project excerpt list --project-id 3
```

Thêm pattern:

```bash
forgerust project excerpt add \
  --project-id 3 \
  --pattern "config/local.toml"
```

Thêm thư mục hoặc wildcard:

```bash
forgerust project excerpt add --project-id 3 --pattern "generated/"
forgerust project excerpt add --project-id 3 --pattern "*.log"
```

Xóa pattern:

```bash
forgerust project excerpt remove \
  --project-id 3 \
  --pattern "config/local.toml"
```

Sau khi thêm hoặc xóa, FileService ghi lại toàn bộ file `.forgerust/excerpt` bằng atomic write.

## Quản lý excerpt bằng API

Các endpoint yêu cầu access token có role `admin`:

```http
GET    /api/projects/{id}/excerpt
POST   /api/projects/{id}/excerpt
DELETE /api/projects/{id}/excerpt
```

Liệt kê pattern:

```bash
curl -i http://localhost:3300/api/projects/3/excerpt \
  -H "Authorization: Bearer $TOKEN"
```

Thêm pattern:

```bash
curl -i -X POST http://localhost:3300/api/projects/3/excerpt \
  -H "Authorization: Bearer $TOKEN" \
  -H 'Content-Type: application/json' \
  -d '{"pattern":"config/local.toml"}'
```

Xóa pattern:

```bash
curl -i -X DELETE http://localhost:3300/api/projects/3/excerpt \
  -H "Authorization: Bearer $TOKEN" \
  -H 'Content-Type: application/json' \
  -d '{"pattern":"config/local.toml"}'
```

Response có dạng:

```json
{
  "project_id": 3,
  "patterns": [
    "config/local.toml",
    "generated/"
  ]
}
```

## FileService safety rules

FileService luôn kiểm tra:

- Project tồn tại.
- Project root tồn tại.
- Path là relative path.
- Không có `..` traversal.
- Không có symlink thoát ra ngoài root.
- Không xóa project root.
- Không xóa vùng metadata `.forgerust` bằng thao tác file thường.

Khi đọc file, service có thể trả checksum SHA-256. Khi ghi, sửa hoặc xóa file, client nên gửi checksum hiện tại để tránh ghi đè thay đổi mới:

```json
{
  "expected_checksum": "sha256:..."
}
```

Nếu checksum không khớp, API trả lỗi conflict thay vì ghi đè file.

## Lỗi thường gặp

```text
401 Unauthorized
```

Thiếu hoặc token JWT không hợp lệ.

```text
403 Forbidden
```

User không có role `admin` hoặc path bị policy chặn.

```text
404 Not Found
```

Không tìm thấy project hoặc file.

```text
409 Conflict
```

Checksum không khớp hoặc dữ liệu bị trùng.

```text
400 Bad Request
```

Pattern excerpt hoặc relative path không hợp lệ.

## Code Index parser

ForgeRust có parser dùng chung cho Code Index. Parser đọc source qua pipeline Code Index và không thay thế FileService.

Các ngôn ngữ hiện được hỗ trợ:

```text
.rs    Rust       -> syn
.js    JavaScript -> tree-sitter-javascript
.mjs   JavaScript -> tree-sitter-javascript
.cjs   JavaScript -> tree-sitter-javascript
.jsx   JSX        -> tree-sitter-javascript
.ts    TypeScript -> tree-sitter-typescript
.tsx   TSX        -> tree-sitter-typescript
.php   PHP        -> tree-sitter-php
.css   CSS        -> tree-sitter-css
```

## Summary trong Code Index

Summary không được tự suy diễn tùy ý từ tên file hoặc implementation. Parser lấy summary từ documentation comment trong source theo quy ước:

```text
code_index_files.summary
  -> module/file summary ở đầu file code

code_index_symbols.summary
  -> comment ngay trước function, method, class hoặc constant
```

Ví dụ Rust:

```rust
//! Authentication service and token lifecycle.
//! Service xác thực và quản lý vòng đời token.

/// Login a user and issue authentication tokens.
/// Đăng nhập user và cấp token xác thực.
pub async fn login(...) {
    // implementation
}
```

Nếu source không có comment phù hợp, summary được để trống (`NULL`). Parser không tự tạo nội dung thay thế.

## Parser registry

Registry chọn parser theo extension:

```rust
use forgerust::modules::code_index::parser_registry::ParserRegistry;

let registry = ParserRegistry::with_supported_languages();
let result = registry.parse("src/app.ts", source_bytes)?;
```

`ParseResult` chứa metadata symbol và file summary. Source bytes phải được đọc qua FileService và checksum phải được xác nhận trước khi đưa vào parser.

## Kiểm thử parser

Chạy test parser và FileService:

```bash
cargo test --test file_service
```

Kiểm tra build toàn bộ target:

```bash
cargo fmt --check
cargo check --all-targets
```

Test hiện bao gồm:

- Rust parser lấy module summary.
- Rust parser lấy function summary.
- JavaScript parser.
- JSX parser.
- TypeScript parser.
- TSX parser.
- PHP parser.
- Project scope không cho dùng project ID bằng `0`.

## Giới hạn hiện tại

Parser hiện mới là lớp parse metadata cơ bản. Các phần chưa hoàn thành:

- FileScanner thực tế quét toàn bộ source qua FileService.
- IndexRepository ghi file/symbol vào database.
- Graph builder cho imports, calls, references và dependencies.
- API/CLI query Code Index.
- Worker watcher kết nối parser với file-change jobs.

File không được parser hỗ trợ sẽ trả `UnsupportedLanguage`; worker không nên crash vì một file không hỗ trợ.

## Build Index và Watcher

ForgeRust có thể xây dựng Code Index ban đầu cho project đã có source, sau đó worker theo dõi thay đổi và re-index.

### Phạm vi source

Phạm vi source lấy từ field `projects.source_folder`:

```text
source_folder != NULL
    -> root_path/source_folder

source_folder == NULL
    -> toàn bộ root_path
```

Không tạo file `.forgerust/sources`.

### File loại trừ

Tạo file:

```text
<project-root>/.forgerust/excludes
```

Ví dụ:

```text
node_modules/
target/
.git/
dist/
*.log
```

Các path khớp file này sẽ không được:

- Watcher theo dõi.
- Initial scan xử lý.
- Code Index index.
- Re-index khi thay đổi.

FileService vẫn có thể đọc/ghi path nếu policy filesystem cho phép.

### Build index ban đầu

Chạy tại thư mục gốc của project đã đăng ký:

```bash
forgerust project index rebuild
```

CLI tìm project theo thư mục gốc đã lưu trong MariaDB, rồi đọc `.forgerust/project.json` qua FileService để đối chiếu ID. Quy tắc này cũng áp dụng cho `index status` và `index files`. Khi chạy từ nơi khác, chỉ định ID:

```bash
forgerust project index rebuild --project-id 3
```

Lệnh sẽ:

1. Đọc project scope.
2. Xác định `source_folder` hoặc `root_path`.
3. Áp dụng `.forgerust/excludes`.
4. Đọc file qua FileService.
5. Tính checksum SHA-256.
6. Chọn parser theo extension.
7. Ghi file/symbol/graph index.
8. Ghi index receipt.

Rebuild sạch:

```bash
forgerust project index rebuild \
  --project-id 3 \
  --clean
```

`--clean` chỉ xóa index của project được chỉ định.

Xem trạng thái index:

```bash
forgerust project index status --project-id 3
```

Liệt kê file đã index:

```bash
forgerust project index files --project-id 3
```

### Quản lý excludes bằng CLI

Liệt kê:

```bash
forgerust project exclude list --project-id 3
```

Thêm:

```bash
forgerust project exclude add \
  --project-id 3 \
  --path node_modules/
```

Xóa:

```bash
forgerust project exclude remove \
  --project-id 3 \
  --path node_modules/
```

Xóa toàn bộ:

```bash
forgerust project exclude clear \
  --project-id 3 \
  --yes
```

`--yes` bắt buộc khi xóa toàn bộ.

### Chạy worker watcher

Tại thư mục gốc của project đã đăng ký, dùng CLI:

```bash
forgerust project activate
forgerust project worker
```

`activate` tự mở worker. Khi chạy từ thư mục khác, thêm `--project-id <id>`.
Sau lần quét đầu, worker tiếp tục xử lý các job watcher: tạo hoặc sửa file sẽ cập nhật checksum và symbol, còn xóa file sẽ gỡ nó khỏi index. File khớp `.forgerust/excludes` được bỏ qua.

Nếu dùng API Admin:

```bash
curl -X POST http://localhost:3300/api/projects/3/activate \
  -H "Authorization: Bearer $TOKEN"
```

Server sẽ spawn:

```bash
forgerust worker --project-id 3
```

Có thể chạy trực tiếp để debug:

```bash
forgerust worker --project-id 3
```

Worker dùng pool database riêng, tối đa mặc định 2 connections.

Worker flow:

```text
initial scan
  -> durable code_index_jobs
  -> FileService + checksum
  -> parser
  -> file/symbol/graph index
  -> heartbeat
  -> watcher events
  -> re-index
```

Dừng worker:

```bash
curl -X POST http://localhost:3300/api/projects/3/deactivate \
  -H "Authorization: Bearer $TOKEN"
```

Restart worker:

```bash
curl -X POST http://localhost:3300/api/projects/3/restart \
  -H "Authorization: Bearer $TOKEN"
```

Xem trạng thái worker:

```bash
curl http://localhost:3300/api/projects/3/worker \
  -H "Authorization: Bearer $TOKEN"
```

### API Code Index

Tất cả route project hiện yêu cầu access token Admin.

Trạng thái index:

```http
GET /api/projects/{id}/index/status
```

Danh sách file:

```http
GET /api/projects/{id}/index/files
```

Graph edges:

```http
GET /api/projects/{id}/graph/edges
```

Quản lý excludes:

```http
GET    /api/projects/{id}/excludes
POST   /api/projects/{id}/excludes
DELETE /api/projects/{id}/excludes
DELETE /api/projects/{id}/excludes/all
```

Thêm exclude:

```bash
curl -X POST http://localhost:3300/api/projects/3/excludes \
  -H "Authorization: Bearer $TOKEN" \
  -H 'Content-Type: application/json' \
  -d '{"path":"node_modules/"}'
```

Xóa toàn bộ excludes:

```bash
curl -X DELETE http://localhost:3300/api/projects/3/excludes/all \
  -H "Authorization: Bearer $TOKEN" \
  -H 'Content-Type: application/json' \
  -d '{"confirm":true}'
```

### Parser hỗ trợ

```text
Rust       -> syn
JavaScript -> tree-sitter-javascript
JSX        -> tree-sitter-javascript
TypeScript -> tree-sitter-typescript
TSX        -> tree-sitter-typescript
PHP        -> tree-sitter-php
CSS        -> tree-sitter-css
```

Summary file/symbol lấy từ documentation comment trong source. Nếu thiếu comment phù hợp, summary để `NULL`.

### Kiểm tra

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test file_service
```

Test hiện kiểm tra checksum, path policy, parser đa ngôn ngữ, documentation summary và project scope.
