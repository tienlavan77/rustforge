# Kế hoạch sửa dữ liệu cho `forgerust project ...`

> Ngày: 2026-12-08
> Trạng thái: PLAN ONLY — chưa sửa production code
> Phạm vi: nhóm lệnh CLI `forgerust project ...`

## 1. Mục tiêu

Đạt hai yêu cầu:

1. Toàn bộ lệnh `forgerust project ...` luôn dùng database control-plane của ForgeRust, không bị `.env` của application project ghi đè.
2. Đứng tại root của bất kỳ project đã đăng ký nào cũng chạy được mà không cần `--project-id`.

Ví dụ mong muốn:

```bash
cd /path/to/any-registered-project

forgerust project exclude add --path .env
forgerust project excerpt list
forgerust project search "FileService"
forgerust project index status
forgerust project worker
```

Các lệnh trên phải tự thực hiện:

```text
current directory
  -> canonicalize
  -> dùng ForgeRust control-plane database
  -> tìm projects.root_path
  -> lấy project_id
  -> xác minh .forgerust/project.json
  -> thực thi command đúng project
```

## 2. Chốt boundary database

### 2.1. Vấn đề hiện tại

Các project command hiện đi qua:

```rust
Settings::from_env()
  -> create_pool(&settings.database)
```

`Settings::from_env()` có thể đọc `.env` trong thư mục hiện tại trước. Vì vậy khi đứng trong application project có:

```env
DATABASE_URL=mysql://.../printshop
```

CLI có thể dùng nhầm:

```text
printshop.projects
```

thay vì database chứa registry của ForgeRust.

### 2.2. Loader riêng cho project CLI

Không dùng `Settings::from_env()` chung cho nhóm `forgerust project ...`. Thêm loader riêng, ví dụ:

```rust
Settings::from_forgerust_cli()
```

hoặc type rõ boundary hơn:

```rust
ControlPlaneSettings::from_forgerust_env()
```

Loader phải:

- không gọi `dotenvy::dotenv()` tại current project;
- không đọc `.env` của application project;
- đọc cấu hình ForgeRust tại `~/.config/forgerust/.env`;
- hỗ trợ biến môi trường dành riêng cho ForgeRust là `FORGERUST_DATABASE_URL`;
- không lấy `DATABASE_URL` từ `.env` application làm database control-plane;
- giữ nguyên cấu hình của server/worker ngoài phạm vi project CLI.

### 2.3. Precedence

Đề xuất:

```text
FORGERUST_DATABASE_URL
  > ~/.config/forgerust/.env
  > lỗi cấu hình rõ ràng
```

Không dùng:

```text
current-directory/.env -> DATABASE_URL
```

cho các lệnh `forgerust project ...`.

Để tương thích với cấu hình hiện tại, loader có thể đọc `DATABASE_URL` chỉ từ file `~/.config/forgerust/.env`, không đọc từ `.env` của current directory.

## 3. Pool dùng chung cho project CLI

Thêm helper ở boundary CLI, ví dụ:

```rust
async fn create_project_cli_pool()
    -> Result<(Settings, sqlx::MySqlPool), Box<dyn std::error::Error>>
```

hoặc module riêng:

```text
src/cli/project_context.rs
```

Helper chịu trách nhiệm:

```text
load ForgeRust control-plane settings
  -> create MySQL pool
  -> trả pool cho project command
```

Thay các call site trong `src/cli/commands/project.rs`:

```rust
Settings::from_env()?;
create_pool(&settings.database).await?;
```

bằng loader control-plane riêng cho cả 9 nhóm:

- `activate`
- `deactivate`
- `restart`
- `worker`
- `excerpt`
- `exclude`
- `index`
- `search`
- `create`

Mục tiêu là không còn project command nào vô tình dùng `Settings::from_env()` chung.

## 4. Chuẩn hóa project context

Tạo một flow resolve duy nhất:

```text
ProjectContext
├── project_id
├── canonical_root
└── FileService
```

Flow:

```text
1. Load control-plane database.
2. Canonicalize current directory.
3. Query:
   SELECT id, root_path
   FROM projects
   WHERE CAST(root_path AS BINARY) = ?
4. Nếu có đúng một project:
   - lấy project_id;
   - tạo FileService với cùng pool;
   - đọc .forgerust/project.json qua FileService;
   - xác minh metadata/root.
5. Trả ProjectContext.
```

Không được:

- query bằng application database;
- suy luận `project_id` từ tên thư mục;
- suy luận ID từ `.env`;
- dùng path chưa canonicalize;
- bỏ qua kiểm tra metadata;
- dùng pool khác để resolve project và thao tác project.

## 5. Tự nhận diện project khi không có `--project-id`

Các command project-scoped phải dùng chung helper:

```rust
resolve_project_id(
    project_id: Option<u64>,
    pool: &MySqlPool,
    files: &FileService,
)
```

Behavior:

```text
--project-id được truyền
  -> dùng ID đó
  -> xác minh ID tồn tại
  -> xác minh metadata/root nếu command yêu cầu project hiện tại

--project-id không được truyền
  -> lấy current_dir()
  -> canonicalize
  -> lookup projects.root_path
  -> tự lấy project_id
```

Các command cần hỗ trợ implicit resolution:

```text
project activate
project deactivate
project restart
project worker
project excerpt ...
project exclude ...
project index ...
project search
```

### 5.1. Không tìm thấy project

Trả lỗi rõ ràng và bounded:

```text
Current directory is not a registered ForgeRust project.
Run `forgerust project create` first or provide `--project-id`.
```

### 5.2. Trùng root

Nếu có nhiều row trùng root, không tự chọn row đầu tiên. Trả lỗi:

```text
Multiple ForgeRust projects are registered for the current root.
```

## 6. `project create`

`project create` là trường hợp đặc biệt vì project chưa đăng ký.

Flow:

```text
forgerust project create [path]
  -> resolve path
  -> dùng ForgeRust control-plane database
  -> tạo project registry row
  -> ghi .forgerust/project.json
```

Khi chạy:

```bash
cd /path/to/project
forgerust project create
```

mặc định dùng current directory. Không yêu cầu `--project-id`, vì ID chỉ tồn tại sau khi đăng ký.

## 7. Hỗ trợ subdirectory

Khuyến nghị hỗ trợ chạy command từ subdirectory:

```bash
cd /tmp/project/src/modules
forgerust project search "FileService"
```

Flow:

```text
current_dir
  -> kiểm tra current_dir
  -> kiểm tra parent
  -> tiếp tục lên parent
  -> tìm root có .forgerust/project.json
  -> canonicalize root
  -> lookup database
```

Nếu phiên bản đầu chỉ hỗ trợ đúng project root, phải trả lỗi rõ ràng khi current directory không khớp root; không được resolve mơ hồ.

## 8. Regression tests

### 8.1. Application `.env` không override control-plane DB

Fixture:

```text
tmp/project/.env:
DATABASE_URL=mysql://.../application_db

~/.config/forgerust/.env:
DATABASE_URL=mysql://.../forgerust_db
```

Chạy project command từ `tmp/project`. Assert query `projects` chạy trên `forgerust_db`, không chạy trên `application_db`.

### 8.2. `FORGERUST_DATABASE_URL` có precedence

Đặt:

```text
FORGERUST_DATABASE_URL=mysql://.../forgerust_override
```

Assert project CLI dùng URL này thay vì giá trị trong application `.env`.

### 8.3. Thiếu ForgeRust config

Khi không có `FORGERUST_DATABASE_URL` và không có `~/.config/forgerust/.env`, CLI phải trả lỗi cấu hình rõ ràng, không âm thầm dùng `DATABASE_URL` của application project.

### 8.4. Root hiện tại tự resolve ID

Fixture:

```text
projects:
  id = 2343
  root_path = /tmp/project
```

Chạy:

```bash
cd /tmp/project
forgerust project exclude add --path .env
```

Assert `project_id = 2343` và exclude pattern được ghi đúng project.

### 8.5. Các lệnh không truyền `--project-id`

Kiểm tra:

```bash
cd /tmp/project
forgerust project search "FileService"
forgerust project index status
```

Assert kết quả và các query đều dùng project `2343`.

### 8.6. Explicit ID vẫn tương thích

Chạy command với `--project-id 2343` và assert vẫn dùng control-plane database, đồng thời ID được xác minh trước khi thao tác.

### 8.7. Missing/ambiguous project

Kiểm tra lỗi khi:

- current directory chưa đăng ký;
- có nhiều row cùng canonical root;
- metadata `.forgerust/project.json` không khớp.

## 9. Audit call sites

Sau khi thay loader, kiểm tra:

```text
src/cli/commands/project.rs
src/cli/command.rs
src/config/settings.rs
src/infrastructure/database/pool.rs
```

Xác nhận:

- mọi nhánh `ProjectCommand` dùng control-plane pool;
- `resolve_project_id` dùng đúng pool;
- `FileService` dùng cùng pool và đúng project ID;
- `code_search` dùng đúng project ID;
- index queue dùng đúng database;
- worker lifecycle dùng đúng database;
- không có nhánh nào quay lại `Settings::from_env()`;
- không thay đổi behavior của command ngoài `forgerust project ...`.

## 10. Acceptance criteria

Hoàn thành khi:

```text
1. Đứng trong application project có .env DATABASE_URL=printshop.
2. Chạy `forgerust project ...`.
3. CLI không query printshop.projects.
4. CLI dùng ForgeRust control-plane database.
5. Không cần truyền --project-id tại project root.
6. Current root resolve đúng project_id.
7. Project ID được bind trong mọi query project-scoped.
8. FileService dùng cùng project_id và control-plane pool.
9. Chạy được exclude, excerpt, search, index, worker,
   activate, deactivate và restart.
10. `project create` dùng current directory khi không truyền path.
11. Lỗi missing/ambiguous project rõ ràng và bounded.
12. Không thay đổi database behavior của command ngoài
    `forgerust project ...`.
```

## 11. Thứ tự triển khai

```text
Phase 1 — Chốt config boundary
  - thêm control-plane settings loader;
  - không đọc application .env;
  - thêm FORGERUST_DATABASE_URL.

Phase 2 — Tạo project CLI pool/context
  - dùng một loader và pool thống nhất;
  - gom root/project resolution.

Phase 3 — Chuyển 9 nhóm ProjectCommand
  - thay toàn bộ Settings::from_env();
  - giữ project_id optional.

Phase 4 — Root/subdirectory discovery
  - canonicalize current directory;
  - tìm project root;
  - resolve project ID tự động.

Phase 5 — Regression tests
  - database isolation;
  - root lookup;
  - no --project-id;
  - explicit ID compatibility;
  - missing/ambiguous project.

Phase 6 — Validation
  - cargo fmt --check;
  - cargo check --all-targets;
  - test project CLI;
  - test project service/repository;
  - git diff --check.
```

## 12. Nguyên tắc không thay đổi

Không sửa `create_pool()` để tự đoán database. Pool chỉ kết nối tới URL đã được chọn đúng. Vấn đề nằm ở configuration boundary của `forgerust project ...` và việc project context chưa được gom thành một flow thống nhất.
