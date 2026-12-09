# Project CLI Data Boundary — Implementation Report

Ngày cập nhật: 2026-12-08

## Đã triển khai

- Thêm `src/cli/project_context.rs` làm boundary riêng cho project CLI.
- Project commands dùng `FORGERUST_DATABASE_URL` hoặc
  `~/.config/forgerust/.env`; không gọi `dotenvy::dotenv()` và không lấy
  `DATABASE_URL` từ `.env` của application project.
- Thêm pool control-plane dùng chung cho project CLI.
- Explicit `--project-id` được xác minh tồn tại trong control-plane database.
- Khi bỏ `--project-id`, CLI tìm `.forgerust/project.json` từ current directory
  và các thư mục cha, canonicalize root rồi lookup project registry.
- Xác minh metadata project trước khi thao tác.
- Chuyển các command search, worker, index, exclude, excerpt và create sang
  control-plane pool/context.
- `exclude` và `excerpt` hiện nhận `--project-id` optional, cho phép chạy tại
  project root hoặc subdirectory.

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --lib cli::command: 11 passed, 0 failed, 0 ignored
git diff --check: PASS
```

## Acceptance hiện tại

```text
control-plane loader không đọc application .env: IMPLEMENTED
FORGERUST_DATABASE_URL precedence: IMPLEMENTED
shared project CLI pool: IMPLEMENTED
explicit project ID existence check: IMPLEMENTED
root/subdirectory project discovery: IMPLEMENTED
search/index/worker/exclude/excerpt/create migration: IMPLEMENTED
missing project error bounded: IMPLEMENTED
application DB isolation live fixture: NOT VERIFIED
ambiguous-root disposable DB test: NOT VERIFIED
full project CLI integration suite: NOT VERIFIED
```

## Cách cấu hình và chạy

Ưu tiên dùng biến môi trường:

```bash
export FORGERUST_DATABASE_URL='mysql://user:password@127.0.0.1:3306/forgerust'
cd /path/to/registered-project
forgerust project index status
forgerust project search --query FileService
forgerust project exclude add --path .env
```

Hoặc tạo `~/.config/forgerust/.env` với một trong hai dòng:

```dotenv
FORGERUST_DATABASE_URL=mysql://user:password@127.0.0.1:3306/forgerust
```

Không dùng `.env` nằm trong application project làm control-plane database.

## Giới hạn còn lại

Implementation đã compile và pass unit CLI tests, nhưng chưa chạy disposable
MariaDB integration riêng để chứng minh application `.env` không thể override
control-plane database, cũng chưa chạy test trùng canonical root. Hai phần này
cần bổ sung trước khi đánh dấu full acceptance của kế hoạch.

## Sửa lỗi worker webshop khởi động rồi thoát — 2026-12-08

### Nguyên nhân xác nhận thực tế

Worker project 2343 báo `starting` với PID đã thoát. Chạy entrypoint worker
trực tiếp tại root webshop tái hiện lỗi:

```text
Worker lifecycle database operation failed:
1146 (42S02): Table 'printshop.projects' doesn't exist
```

Project CLI đã dùng control-plane pool, nhưng worker còn gọi
`Settings::from_env()`, đọc `.env` application và kết nối nhầm database
`printshop`. CLI chỉ kiểm tra spawn thành công, bỏ stdout/stderr của process
detached nên vẫn in `Worker started`.

### Thay đổi

- `src/cli/project_context.rs`: thêm pool worker control-plane, mặc định tối đa
  2 connections; không load `.env` application, JWT hay cấu hình HTTP server.
- `src/cli/commands/worker.rs`: dùng pool mới, ghi nhận lỗi claim/startup; chỉ
  xác nhận sẵn sàng sau khi đăng ký watcher thành công.
- `src/modules/projects/worker_manager.rs`: truyền database từ pool cha qua
  environment riêng của child; chờ đúng PID/project có trạng thái `active`
  trước khi trả thành công. Startup failure/timeout trả lỗi và giải phóng owner.
- `tests/worker_startup.rs`: integration process thật trên schema MariaDB
  disposable riêng; file fixture đều qua FileService và đặt trong `.forgerust/tmp`.

### Validation mới

```text
cargo test --test worker_startup -- --test-threads=1 --nocapture:
  4 passed, 0 failed, 0 ignored
  - application .env + inherited DATABASE_URL không override control-plane;
  - watcher sửa/xóa file tự cập nhật checksum/index, activate/restart/deactivate;
  - chặn worker trùng, lỗi source folder hiển thị, owner được giải phóng;
  - fallback ~/.config/forgerust/.env;
  - API child theo đúng database server dù FORGERUST_DATABASE_URL xung đột;
  - server shutdown thu hồi worker, không còn process con.
cargo test --test worker_watcher --test graceful_shutdown -- --test-threads=1 --nocapture:
  worker_watcher: 9 passed, 0 failed, 0 ignored
  graceful_shutdown: 1 passed, 0 failed, 0 ignored
cargo check --all-targets: PASS (còn warnings có sẵn)
cargo fmt --check: PASS
git diff --check: PASS
```

14 tests liên quan PASS là evidence cục bộ của lần sửa này; không phải full
all-target test regression hay remote CI. Không đánh dấu hoàn tất các mục CLI
khác chưa được kiểm chứng trong phần báo cáo trước.

Đã dùng MCP `code_search -> code_read` xác minh production worker entrypoint,
manager và loader với checksum. Có dùng shell đọc trực tiếp ban đầu khi điều
tra, và cho helper/test mới chưa có kết quả trong index; không coi phần fallback
đó là evidence MCP.

### Kiểm tra vận hành webshop

Đã build/cài release CLI vào `~/.cargo/bin/forgerust` và
`~/.local/bin/forgerust`, xác nhận hai binary cùng SHA-256. Chạy trực tiếp từ
`/home/data/sites/rust-programs/shop.dev/backend`:

```text
forgerust project activate --project-id 2343
Worker started for project 2343. PID: 1841467

forgerust project worker --project-id 2343
Project: 2343
Worker: active
PID: 1841467

forgerust project index status --project-id 2343
Project: 2343
Files indexed: 92
Symbols indexed: 474
```

`ps` xác nhận đúng worker project 2343 còn sống sau khi CLI activate đã thoát.
Số file/symbol là snapshot tại lúc kiểm tra; test create/modify/delete chạy trên
fixture disposable, không tạo/xóa file source webshop để smoke test. Worker
project 10 đang có được giữ nguyên.
