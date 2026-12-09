# Báo cáo cô lập cấu hình ForgeRust

Ngày thực hiện: 2026-12-08. Tài liệu triển khai: `docs/config/env-isolation-audit.md`.

Trạng thái: **COMPLETED — triển khai và nghiệm thu local cho phạm vi env isolation**. Full regression kết thúc thành công với **310 passed / 0 failed / 1 ignored** trên 81 Cargo target. Một test migration R6 có sẵn vẫn bị ignored; không tính test đó là đã nghiệm thu.

## Kết quả triển khai

Đã triển khai cả năm giai đoạn: kiểm kê, phân loại boundary CLI/HTTP, tạo loader chung, chuyển các CLI và thêm regression matrix bằng subprocess thật. CLI không tự đọc `.env` tại thư mục hiện tại và không dùng biến process `DATABASE_URL` của ứng dụng để chọn database. `create_pool()` giữ nguyên trách nhiệm kết nối theo cấu hình truyền vào.

CLI vận hành dùng `ControlPlaneSettings::load()`, chỉ yêu cầu cấu hình database, không yêu cầu JWT secret hoặc port HTTP hợp lệ. HTTP giữ `Settings::from_env()` với alias process tường minh để tương thích test/CI.

## Nguồn cấu hình và thứ tự ưu tiên

### CLI, MCP stdio/daemon, Skills, Git, migration và worker

1. Process environment có prefix `FORGERUST_*`.
2. Nội dung file `$FORGERUST_CONFIG_FILE` nếu được chỉ định; nếu không, đọc `~/.config/forgerust/.env`.
3. Trong file tin cậy, key có prefix ưu tiên key cũ không có prefix.
4. Thiếu URL control-plane: trả lỗi rõ ràng trước khi kết nối, không fallback sang process `DATABASE_URL` hoặc `.env` của ứng dụng.

File chỉ định thay thế file HOME, không merge hai file. File chỉ định rỗng, không đọc được hoặc sai cú pháp đều gây lỗi; không ngầm fallback. Default file HOME có thể không tồn tại nếu cấu hình được cung cấp qua process có prefix.

Loader không thay đổi environment process. Cấu hình file không bị bơm sang subprocess như các biến toàn cục.

### HTTP server

Thứ tự: process có prefix → alias process cũ được truyền tường minh → key có prefix trong file tin cậy → key cũ trong file tin cậy → mặc định nếu setting đó cho phép. Ví dụ `FORGERUST_DATABASE_URL` thắng `DATABASE_URL`; khi chỉ truyền `DATABASE_URL` cho HTTP/test, alias này vẫn hoạt động. HTTP cũng không tự tìm `.env` tại cwd.

HTTP vẫn yêu cầu JWT secret và kiểm tra host, port, logging, auth TTL. Các key TTL thực tế là `AUTH_ACCESS_TOKEN_TTL_SECS` và `AUTH_REFRESH_TOKEN_TTL_SECS`, với prefix `FORGERUST_` tương ứng; không thêm alias `_SECONDS` hoặc `_DAYS` giả định.

## Kiểm kê entrypoint và loader sau sửa

Các dòng tham chiếu là vị trí tại thời điểm triển khai; tên function là định danh chính.

| Command / boundary | File:line | Loader / nguồn | Kết quả |
| --- | --- | --- | --- |
| Loader chung | `src/config/control_plane.rs:18` | `ControlPlaneSettings::load`, `ConfigSource` | Tách process/file, không dò cwd |
| HTTP config | `src/config/settings.rs:84` | `Settings::from_env` dùng `ConfigSource` | Giữ alias process HTTP tường minh |
| HTTP bootstrap | `src/bootstrap/startup.rs:22` | `Settings::from_env` | Call site production duy nhất còn dùng HTTP settings |
| Project CLI | `src/cli/project_context.rs:18` | `create_project_cli_pool` | Control-plane, không yêu cầu auth HTTP |
| Worker CLI | `src/cli/project_context.rs:25` | `create_worker_cli_pool` | Cùng URL control-plane, giới hạn pool worker riêng |
| MCP daemon/bridge | `src/cli/commands/mcp.rs:23` | `ControlPlaneSettings::load` | Không phụ thuộc `.env` ứng dụng |
| MCP local tools | `src/cli/commands/mcp.rs:126` | `ControlPlaneSettings::load` | Mutation local dùng đúng control-plane |
| MCP project | `src/cli/commands/mcp.rs:230` | `ControlPlaneSettings::load` | Giữ project scope |
| MCP client install/status | `src/cli/commands/mcp.rs:369` | `ControlPlaneSettings::load` | File client nằm trong project |
| MCP stdio server | `src/cli/commands/mcp.rs:749` | `ControlPlaneSettings::load` | Không đòi JWT của HTTP server |
| MCP admin DB operations | `src/cli/commands/mcp.rs:821,862` | `ControlPlaneSettings::load` | Cùng loader với CLI khác |
| MCP admin credential | `src/cli/commands/mcp.rs:793` | `mcp_admin_token` | Process prefix hoặc file tin cậy; auth admin vẫn giữ |
| Git CLI | `src/cli/commands/git.rs:33` | `ControlPlaneSettings::load` | Không dùng database ứng dụng |
| Skills CLI | `src/cli/commands/skills.rs:21` | `ControlPlaneSettings::load` | DB và global skills root từ cấu hình tin cậy |
| Migration CLI | `src/cli/commands/migrate.rs:12` | `ControlPlaneSettings::load` | Không chạy migration theo generic process URL |
| Global skill source | `src/modules/skills/source_loader.rs:114` | `configured_global_skills_root` | Không cần mutate process env để đọc root từ file |
| Worker spawn | `src/modules/projects/worker_manager.rs:100` | URL từ pool cha → `FORGERUST_DATABASE_URL` | Child không tự chọn lại database từ cwd |
| Bootstrap config file | `src/modules/files/service.rs:33` | `FileService::read_control_plane_env` | Đọc bounded, crate-private, không cần pool |
| MCP test operator | `src/modules/mcp/server.rs:207` | `is_production_runtime` + test flags có prefix | Guard production dùng nguồn tin cậy |
| Code-read daemon test hook | `src/modules/tools/code_read_daemon.rs:24,216` | Cùng guard runtime | Lỗi cấu hình khóa hook test |

Nhóm key được thống nhất: `FORGERUST_DATABASE_URL`, `FORGERUST_DB_MAX_CONNECTIONS`, `FORGERUST_DB_ACQUIRE_TIMEOUT_SECS`, `FORGERUST_WORKER_DB_MAX_CONNECTIONS`, `FORGERUST_WORKER_DB_ACQUIRE_TIMEOUT_SECS`, `FORGERUST_MAX_ACTIVE_WORKERS`, `FORGERUST_GLOBAL_SKILLS_ROOT`, `FORGERUST_MCP_ADMIN_TOKEN`, cùng các key HTTP/runtime có prefix. Key cũ chỉ được CLI chấp nhận bên trong file cấu hình ForgeRust tin cậy.

`FORGERUST_MANAGED_WORKER`, `FORGERUST_MCP_OPERATOR_TEST`, `FORGERUST_MCP_OPERATOR_FILE` và `FORGERUST_CODE_READ_DAEMON_TEST_TIMEOUT_MS` vẫn là cờ điều khiển process riêng, không dùng để chọn URL database. `HOME` xác định user-config; `PATH` phục vụ tìm executable. Không thay đổi credential hoặc database của ứng dụng.

## FileService và subprocess

Đọc file cấu hình bootstrap đi qua method crate-private của FileService, không gọi I/O trực tiếp trong loader. Method này chỉ phục vụ file operator chọn hoặc file cấu hình user cố định; không được expose cho project client và không mở rộng quyền đọc project ra ngoài root.

Giới hạn file là 64 KiB. Dùng `dotenvy::from_read_iter` trên bytes đã đọc qua FileService, thay cho ví dụ `from_path_iter` trong kế hoạch, để giữ cùng parser dotenv và giới hạn I/O. Hỗ trợ comment, dòng trống, quotes và `export`; key trùng giữ giá trị đầu tiên. Lỗi parser/URL không in credential hoặc giá trị input.

Worker do server quản lý nhận URL từ pool cha và hai giới hạn pool worker qua biến có prefix; worker CLI dùng cùng loader và giới hạn riêng. Test xác nhận generic URL sai không ghi đè được database của parent. Daemon/bridge/stdio nạp cùng nguồn tin cậy, không cần autodiscovery cwd.

MCP client config tiếp tục ghi trong `.codex/config.toml` hoặc `.mcp.json` của project qua FileService, giữ project ID và không nhúng database credential. Child đọc cấu hình control-plane từ environment có prefix hoặc user-config của chính operator.

## Kiểm thử và bằng chứng

Fixture nằm trong `.forgerust/tmp`; subprocess isolation dùng `env_clear`, HOME riêng, `.env` ứng dụng và generic process URL đối nghịch, không cần JWT cho CLI.

`tests/env_isolation.rs` có 5 test functions, gồm một probe subprocess và bốn acceptance tests:

- Parser, quotes/comments, ưu tiên process/file và tương thích HTTP alias.
- File cấu hình thiếu, sai cú pháp, quá lớn, URL sai và fail-closed.
- Các nhóm CLI project/worker, MCP tools/project/client/stdio/daemon, Git, Skills, migrate đều từ chối cấu hình chỉ có database ứng dụng.
- Live CLI matrix chạy migrate, project, MCP tools/client/status, Git dry-run, global Skills scan/search, MCP initialize và worker start/stop với disposable control-plane và database ứng dụng riêng chưa migrate.

Database ứng dụng test chỉ có `app_sentinel`; sau toàn bộ flow vẫn chỉ có bảng đó và giá trị `2343`. Cleanup chỉ xóa các schema UUID do chính fixture tạo. Không xóa database của người dùng hoặc dừng worker đang vận hành.

Bộ hồi quy tập trung đã chạy đạt:

| Target | Passed | Failed | Ignored |
| --- | ---: | ---: | ---: |
| `config_test` | 11 | 0 | 0 |
| `env_isolation` | 5 | 0 | 0 |
| `mcp_stdio` | 4 | 0 | 0 |
| `mcp_cli_tools_local_mutation` | 13 | 0 | 0 |
| `mcp_cli_tools_agent_spawn` | 1 | 0 | 0 |
| `code_read` | 11 | 0 | 0 |
| `code_read_daemon_process` | 1 | 0 | 0 |
| `worker_startup` | 4 | 0 | 0 |
| `worker_watcher` | 9 | 0 | 0 |
| Tổng | 59 | 0 | 0 |

Đã sửa assertion số builtin cũ trong `mcp_cli_tools_local_mutation`: registry hiện có thêm `code_read`. Test nay kiểm tra đủ danh sách builtin thực tế và số row tương ứng; giữ kiểm tra idempotency/isolation, không thay registry production để chiều test. Helper subprocess mutation/agent-spawn truyền URL test bằng `FORGERUST_DATABASE_URL` thay vì generic `DATABASE_URL`.

Validation cuối trên code sau sửa:

| Kiểm tra | Kết quả |
| --- | --- |
| `cargo fmt --check` | PASS |
| `cargo check --all-targets` | PASS; còn warning có sẵn về unused code/variables/dependency |
| `git diff --check` | PASS |
| `cargo test --all-targets --no-fail-fast -- --test-threads=1` | PASS, exit 0; **310 passed / 0 failed / 1 ignored**, 81 target |
| Config unit tests trong `src/config/control_plane.rs` | **9 passed**, thuộc 85 unit test thư viện đã đạt |
| Env isolation subprocess acceptance | **5 passed / 0 failed / 0 ignored** |

Tổng 310 tính mỗi Cargo target một lần, không cộng trùng summary của test subprocess lồng trong `mcp_http_isolation`. Test ignored là `graph_reconciliation::migration_up_down_and_atomic_retry`, yêu cầu `R6_ISOLATED_DATABASE_URL` trỏ tới database disposable mới. Không gỡ `#[ignore]` hoặc chạy up/down migration lên database đang sử dụng.

Full regression ban đầu phát hiện 6 target lỗi. Đã sửa fixture và assertion rồi chạy lại **toàn bộ** all-target thành công, không chỉ ghép kết quả các lần chạy riêng:

- `projects_api`, `search_api`, `search_code`: truyền URL database fixture bằng prefix cho CLI/server con; tạo root và `.forgerust/project.json` qua FileService trong `.forgerust/tmp`, giữ kiểm tra metadata/project scope của production.
- `mcp_http_isolation`: cập nhật test theo contract hiện hành của Skills là đọc snapshot đã ingest. Test xác nhận sửa/xóa source không âm thầm thay snapshot; ingest lại làm checksum cũ bị từ chối, discovery/load mới trả nội dung mới. Không sửa production loader hoặc bỏ guard checksum.
- `mcp_policy`: kiểm tra riêng global session trả `project_context_required` và bound session từ chối project override bằng `project_context_mismatch`.
- `skills_api`: dùng slug/query UUID riêng, cleanup đúng slug fixture, tránh kết quả global tồn tại sẵn chiếm toàn bộ limit và tránh xóa skill global không thuộc fixture.

Log lần chạy cuối: `.forgerust/tmp/env-isolation-all-targets-final.log`. Các log bổ trợ: `.forgerust/tmp/env-isolation-targeted.log`, `.forgerust/tmp/env-isolation-fixture-regression.log`, `.forgerust/tmp/env-isolation-legacy-contracts.log`, `.forgerust/tmp/env-isolation-check.log`. Inventory tham chiếu env: `.forgerust/tmp/env-audit-inventory.txt`. Đây là bằng chứng local, chưa phải remote CI.

Đã dùng MCP `code_search → code_read` kiểm tra loader, project/worker pool và global skill root. Một số method mới trong impl FileService chưa được index (`symbol_not_found`); dùng đọc trực tiếp đúng file đã xác định để review diff, không coi kết quả search rỗng là bằng chứng source đã được kiểm tra qua MCP.

## Cách cấu hình sau thay đổi

Đặt URL ForgeRust trong process có prefix:

```bash
export FORGERUST_DATABASE_URL='mysql://USER:PASSWORD@127.0.0.1:3306/forgerust'
forgerust project worker --project-id 2343
```

Hoặc dùng `~/.config/forgerust/.env`, với `DATABASE_URL` hoặc `FORGERUST_DATABASE_URL` bên trong file đó. Muốn chọn file khác:

```bash
export FORGERUST_CONFIG_FILE='/absolute/path/to/forgerust.env'
forgerust mcp client install --client codex --project-id 2343
```

Khi phát triển server và muốn dùng `.env` tại repo ForgeRust, chỉ định tường minh:

```bash
FORGERUST_CONFIG_FILE="$PWD/.env" cargo run
```

Không còn tự nạp `.env` theo cwd. Generic process `DATABASE_URL` riêng chỉ đủ cho HTTP/test, không đủ cho CLI vận hành. Bản binary đã cài trước audit chưa được cập nhật trong task này; cần build/install bản mới để CLI ngoài PATH có hành vi mới.
