# Kế hoạch điều tra và cô lập cấu hình `env` / `Settings` của ForgeRust

> Ngày: 2026-12-08
> Trạng thái: PLAN ONLY — dành cho coder triển khai
> Phạm vi: Toàn bộ điểm nạp biến môi trường (`env` / `.env` / `Settings`) trong ForgeRust CLI, MCP, Worker, Git, Skills, Migrate và Server

---

## 1. Bối cảnh và sự cố thực tế

Khi đứng trong một thư mục project ứng dụng (ví dụ `printshop` có file `.env` chứa `DATABASE_URL=mysql://.../printshop`) và chạy lệnh CLI của ForgeRust, hệ thống trả lỗi:

```text
MCP CLI command failed: error returned from database: 1146 (42S02): Table 'printshop.projects' doesn't exist
```

### Nguyên nhân gốc

Hiện tại ForgeRust đang bị **tách đôi cơ chế nạp cấu hình**:

1. **Đã tách control-plane (không đọc `.env` ở cwd):**
   - `src/cli/project_context.rs` (`control_plane_url()`, `create_project_cli_pool()`, `create_worker_cli_pool()`)
   - Đã áp dụng cho `project` và `worker`: ưu tiên `FORGERUST_DATABASE_URL`, rồi mới đọc `~/.config/forgerust/.env`, không gọi `dotenvy::dotenv()` tại thư mục hiện tại.

2. **Vẫn đang dùng `Settings::from_env()` (dễ kết nối nhầm sang database của project app):**
   - `src/cli/commands/mcp.rs` — **7 vị trí** (`:23`, `:126`, `:230`, `:369`, `:749`, `:821`, `:862`) — nguyên nhân trực tiếp gây lỗi trên.
   - `src/cli/commands/git.rs:33`
   - `src/cli/commands/skills.rs:21`
   - `src/cli/commands/migrate.rs:9` — **rủi ro nghiêm trọng**: nếu chạy `forgerust migrate` trong thư mục project app, có thể chạy nhầm migration của ForgeRust vào thẳng database của project app.
   - `src/bootstrap/startup.rs:22` (HTTP server)

Trong `src/config/settings.rs:82-91`:

- `Settings::from_env()` gọi `dotenvy::dotenv()` trước → tự động đọc `.env` của project ứng dụng hiện tại.
- Chỉ fallback đọc `~/.config/forgerust/.env` nếu `DATABASE_URL` hoặc `AUTH_JWT_SECRET` đang thiếu.
- Không đọc `FORGERUST_DATABASE_URL`.
- Các biến không có prefix (`APP_ENV`, `APP_HOST`, `APP_PORT`, `LOG_LEVEL`, `AUTH_JWT_SECRET`, `DB_MAX_CONNECTIONS`...) cũng có thể bị `.env` của project ứng dụng ghi đè ngầm.

---

## 2. Mục tiêu và bất biến bắt buộc

1. **Mọi lệnh CLI của ForgeRust phải luôn kết nối tới database control-plane của ForgeRust**, bất kể đang đứng ở thư mục project nào.
2. **Fail-closed:** Nếu thiếu cả `FORGERUST_DATABASE_URL` lẫn `~/.config/forgerust/.env`, lệnh CLI phải báo lỗi cấu hình rõ ràng; **tuyệt đối không** âm thầm đọc `DATABASE_URL` từ `./.env` của project app.
3. **Không phá vỡ** khả năng cấu hình qua biến môi trường tường minh trong test/CI và HTTP server.
4. **Không sửa `create_pool()` để tự đoán database** — pool chỉ kết nối đúng URL do lớp config cung cấp.

---

## 3. Kế hoạch thực hiện (5 giai đoạn)

### Giai đoạn 1 — Kiểm kê toàn bộ biến môi trường và điểm gọi

Kiểm tra toàn bộ `src/` và `tests/` cho các nhóm sau:

1. **Nhóm Control-plane DB:**
   - `FORGERUST_DATABASE_URL`, `DATABASE_URL`
   - `FORGERUST_DB_MAX_CONNECTIONS`, `FORGERUST_DB_ACQUIRE_TIMEOUT_SECS`
   - `DB_MAX_CONNECTIONS`, `DB_ACQUIRE_TIMEOUT_SECS`
   - `WORKER_DB_MAX_CONNECTIONS`, `WORKER_DB_ACQUIRE_TIMEOUT_SECS`
2. **Nhóm Auth / HTTP / Runtime:**
   - `APP_ENV`, `APP_HOST`, `APP_PORT`, `LOG_LEVEL`
   - `AUTH_JWT_SECRET`, `AUTH_ACCESS_TOKEN_TTL_SECONDS`, `AUTH_REFRESH_TOKEN_TTL_DAYS`
3. **Nhóm MCP / Skills / Worker:**
   - `FORGERUST_GLOBAL_SKILLS_ROOT`
   - `FORGERUST_MCP_ADMIN_TOKEN`
   - `FORGERUST_MANAGED_WORKER`
   - Các biến test-only (`FORGERUST_MCP_OPERATOR_TEST`, `FORGERUST_MCP_OPERATOR_FILE`, `FORGERUST_CODE_READ_DAEMON_TEST_TIMEOUT_MS`)
4. **Mọi điểm gọi `dotenvy`:** `dotenvy::dotenv()`, `dotenvy::from_path(...)`, `dotenvy::from_filename(...)`.

**Đầu ra:** Bảng kiểm kê `(Command / Entrypoint) × (File:Line) × (Loader) × (Trạng thái cô lập)`.

---

### Giai đoạn 2 — Phân loại theo ngữ cảnh chạy (Execution Boundary)

| Ngữ cảnh | Lệnh / Entrypoint | Nguồn cấu hình được phép | Cấm |
| --- | --- | --- | --- |
| **CLI vận hành từ bất kỳ project nào** | `project`, `mcp`, `mcp-server`, `git`, `skills`, `worker`, `migrate` | Env `FORGERUST_*` > `$FORGERUST_CONFIG_FILE` (nếu có) > `~/.config/forgerust/.env` | **Cấm** gọi `dotenvy::dotenv()` đọc `./.env` ở cwd; **cấm** fallback sang `DATABASE_URL` từ `./.env` của project app |
| **HTTP Server / Dev / Test của repo ForgeRust** | `forgerust serve` (`src/bootstrap/startup.rs`), integration tests | Ưu tiên `FORGERUST_DATABASE_URL` > `~/.config/forgerust/.env` (hoặc config file chỉ định); giữ tương thích cho test suite hiện tại | Không để `./.env` của project app ngoài ghi đè control-plane |

---

### Giai đoạn 3 — Chuẩn hóa 1 lớp Control-plane Config dùng chung

Hợp nhất logic đang tách rời giữa `src/cli/project_context.rs` và `src/config/settings.rs`:

1. **Thứ tự ưu tiên (precedence) chuẩn cho Control-plane:**
   ```text
   1. Process env có prefix FORGERUST_* (vd: FORGERUST_DATABASE_URL, FORGERUST_GLOBAL_SKILLS_ROOT, ...)
   2. File cấu hình control-plane: $FORGERUST_CONFIG_FILE (nếu set) hoặc ~/.config/forgerust/.env
      (đọc bằng dotenvy::from_path_iter, hỗ trợ cả FORGERUST_DATABASE_URL và DATABASE_URL bên trong file config của ForgeRust, xử lý chuẩn quotes/comment `#`)
   3. Nếu không tìm thấy -> trả lỗi cấu hình rõ ràng (fail-closed)
   ```
2. **Tách API rõ ràng trong `src/config/settings.rs`:**
   - Thêm loader control-plane (ví dụ `ControlPlaneSettings::load()` hoặc `DatabaseSettings::from_control_plane()`):
     - Trả `DatabaseSettings` (và `global_skills_root` nếu cần cho `skills`/`mcp-server`).
     - **Không** bắt buộc `AUTH_JWT_SECRET` đối với các lệnh CLI chỉ cần kết nối database control-plane.
     - **Không** gọi `dotenvy::dotenv()`.
   - Giữ `Settings::from_env()` cho HTTP server (`src/bootstrap/startup.rs`) và các test cấu hình hiện tại, nhưng cập nhật để:
     - Ưu tiên `FORGERUST_DATABASE_URL` nếu có;
     - Tránh đọc nhầm `.env` của project app khi không mong muốn.
3. **Kiểm tra lan truyền env sang subprocess:**
   - `src/modules/projects/worker_manager.rs::launch` đã truyền `FORGERUST_DATABASE_URL` cho worker con — kiểm tra lại để đảm bảo không còn chỗ spawn nào khác bỏ sót (`mcp-server`, `code_read_daemon`, v.v.).
   - Kiểm tra `forgerust mcp client install` / `forgerust mcp project ...` xem cấu hình ghi vào Claude/Codex có phụ thuộc `DATABASE_URL` ở cwd hay không.

---

### Giai đoạn 4 — Chuyển đổi từng lệnh CLI (Audit & Refactor)

Chuyển toàn bộ các call site còn dùng `Settings::from_env()` sang loader control-plane dùng chung:

1. **`src/cli/commands/mcp.rs`** (7 vị trí: `:23`, `:126`, `:230`, `:369`, `:749`, `:821`, `:862`):
   - `mcp-server` (stdio): dùng control-plane pool + `FORGERUST_GLOBAL_SKILLS_ROOT` từ env hoặc `~/.config/forgerust/.env`.
   - `mcp project ...`, `mcp client ...`, `mcp tools ...`, admin CLI: dùng control-plane pool.
   - Đảm bảo `mcp-server` chạy từ root của project `printshop` vẫn bind đúng `project_id` của `printshop` trong database ForgeRust, không query `printshop.projects`.
2. **`src/cli/commands/git.rs`** (`:33`): chuyển sang control-plane pool.
3. **`src/cli/commands/skills.rs`** (`:21`): chuyển sang control-plane pool + đọc `FORGERUST_GLOBAL_SKILLS_ROOT` từ env hoặc `~/.config/forgerust/.env`.
4. **`src/cli/commands/migrate.rs`** (`:9`): chuyển sang control-plane pool (**ưu tiên cao** để ngăn tuyệt đối việc chạy migration lên database của project app).
5. **`src/cli/project_context.rs`**: bỏ parser `.env` viết tay trùng lặp, dùng chung loader control-plane chuẩn từ `src/config/settings.rs`.
6. **`src/bootstrap/startup.rs`** (`:22`): kiểm tra và ghi nhận rõ behavior của HTTP server.

---

### Giai đoạn 5 — Bộ test hồi quy bắt buộc (Regression Matrix)

Tạo test dùng thư mục tạm giả lập một project ứng dụng có file `.env` "độc hại":

```env
DATABASE_URL=mysql://invalid:invalid@127.0.0.1:3306/printshop
AUTH_JWT_SECRET=wrong-app-secret
APP_PORT=9999
```

Các test cần có:

1. **Isolation theo từng nhóm CLI** (chạy với `current_dir` là thư mục có `.env` của `printshop`):
   - `forgerust mcp ...` (kể cả `mcp-server`, `mcp project ...`, `mcp client ...`) → kết nối đúng DB ForgeRust, không báo `printshop.projects doesn't exist`.
   - `forgerust project ...` → kết nối đúng DB ForgeRust.
   - `forgerust git ...` → kết nối đúng DB ForgeRust.
   - `forgerust skills ...` → kết nối đúng DB ForgeRust và đọc đúng `FORGERUST_GLOBAL_SKILLS_ROOT`.
   - `forgerust worker ...` → kết nối đúng DB ForgeRust.
   - `forgerust migrate` → chạy trên DB ForgeRust, không chạm `printshop`.
2. **Precedence & Fail-closed:**
   - `FORGERUST_DATABASE_URL` + `./.env` (`printshop`) → dùng `FORGERUST_DATABASE_URL`.
   - Không có `FORGERUST_DATABASE_URL`, có `~/.config/forgerust/.env` + `./.env` (`printshop`) → dùng `~/.config/forgerust/.env`.
   - Thiếu cả `FORGERUST_DATABASE_URL` lẫn `~/.config/forgerust/.env`, chỉ có `./.env` (`printshop`) → trả lỗi cấu hình rõ ràng, **không** kết nối vào `printshop`.
3. **Parser `.env` control-plane:**
   - Xử lý đúng comment `#`, dòng trống, quotes đơn/kép, `FORGERUST_DATABASE_URL` ưu tiên hơn `DATABASE_URL` trong cùng file `~/.config/forgerust/.env`.

---

## 4. Lệnh validation sau khi coder triển khai

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test config_test --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_cli_tools_local_mutation --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test worker_watcher --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

(Kèm test suite mới dành riêng cho env/config isolation.)

---

## 5. Definition of Done

1. Không còn lệnh CLI nào (`project`, `mcp`, `mcp-server`, `git`, `skills`, `worker`, `migrate`) gọi `dotenvy::dotenv()` lên thư mục hiện tại.
2. Đứng trong project có `.env` trỏ `DATABASE_URL=mysql://.../printshop`, mọi lệnh CLI ForgeRust đều dùng database control-plane của ForgeRust.
3. Không còn xuất hiện lỗi `Table 'printshop.projects' doesn't exist` khi chạy `forgerust mcp ...`, `forgerust project ...`, `forgerust git ...`, `forgerust skills ...`, `forgerust migrate`.
4. Thiếu cấu hình control-plane thì fail-closed với thông báo lỗi rõ ràng, không fallback sang `.env` của project app.
5. `src/cli/project_context.rs` và `src/config/settings.rs` dùng chung một nguồn chân lý cho control-plane config.
6. Toàn bộ test cũ và test hồi quy isolation mới đều PASS, báo cáo rõ `passed / failed / ignored`.
