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

Root path phải tồn tại và có quyền đọc/ghi. CLI tạo:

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
