# ForgeRust MCP CLI — Kế hoạch sửa workflow install theo current project

> Ngày: 2026-12-06
>
> Phạm vi: sửa `forgerust mcp client install` để người dùng đứng trong bất kỳ thư mục nào, chạy một lệnh và nhận settings MCP đúng project.
>
> Trạng thái: PLAN — cần triển khai và kiểm thử.

## 1. Yêu cầu chính

Workflow người dùng cần là:

```bash
cd /path/to/forgerust-managed-project
forgerust mcp client install --client claude
```

Hoặc:

```bash
forgerust mcp client install --client codex
forgerust mcp client install --client all
```

Lệnh phải:

```text
lấy current working directory;
canonicalize root;
kiểm tra root có đúng là project ForgeRust đang quản lý không;
từ chối nếu không phải project managed;
ghi settings MCP project-local đúng thư mục;
bind MCP server với project root đã xác minh;
không yêu cầu người dùng nhập project ID;
không yêu cầu MCP admin token;
không gọi HTTP admin control plane;
không sửa global Claude/Codex settings.
```

## 2. Phân biệt hai loại command

### Local project settings

Các command này là file/settings workflow và không được yêu cầu admin token:

```bash
forgerust mcp client install --client <claude|codex|all>
forgerust mcp client status --client <claude|codex|all>
forgerust mcp client doctor --client <claude|codex|all>
forgerust mcp client enable --client <claude|codex|all>
forgerust mcp client disable --client <claude|codex|all>
forgerust mcp client remove --client <claude|codex|all>
```

Các command này có thể đọc ForgeRust database/configuration để xác minh current project, nhưng:

```text
không đọc `FORGERUST_MCP_ADMIN_TOKEN`;
không gọi `mcp admin` HTTP endpoint;
không cần server HTTP đang chạy;
không mutate ToolRegistry hoặc admin policy.
```

### Trusted admin control plane

Chỉ nhóm này mới yêu cầu admin authorization:

```bash
forgerust mcp admin tools ...
forgerust mcp admin audit ...
forgerust mcp admin approval ...
```

Không route `mcp client install` hoặc project-local settings qua `admin_execute`.

## 3. Current defect cần sửa

`client_execute()` hiện đang resolve project và ghi settings trong cùng flow, nhưng implementation/contract còn buộc người dùng dùng `--project-id` trong hướng dẫn và entry args. Cần thống nhất lại:

```text
input của install: current directory;
project lookup: root -> registered project;
settings output: project-local;
MCP binding: canonical project root hoặc cơ chế client đã xác minh;
admin auth: không dùng.
```

`mcp-server` vẫn phải validate root và resolve registered project khi client spawn. Việc install thành công không thay thế server-side validation.

## 4. CLI contract mới

### Install từ current directory

```bash
cd /path/to/project
forgerust mcp client install --client claude
```

Không bắt buộc:

```text
--project-id;
--project-root;
FORGERUST_MCP_ADMIN_TOKEN.
```

`--project-root`/`--project-id` có thể tiếp tục tồn tại cho các use case operator/script nếu cần tương thích, nhưng không được là required path của install bình thường. Nếu user truyền chúng, phải validate cùng contract và không làm mất default current-directory behavior.

### Optional flags

Giữ các flag an toàn:

```bash
forgerust mcp client install --client claude --dry-run
forgerust mcp client install --client claude --json
forgerust mcp client install --client claude --yes
```

`--dry-run` phải resolve và validate project nhưng không ghi settings. `--json` không trả token, password, database URL hoặc sensitive absolute paths ngoài metadata cần thiết.

## 5. Project resolution

Tạo hoặc dùng một service rõ ràng, ví dụ:

```text
resolve_current_managed_project()
```

Flow:

```text
current_dir()
  -> canonicalize()
  -> tìm exact registered project root
  -> nếu không có: lỗi bounded, không ghi file
  -> nếu có: trả project identity + canonical root
```

Rules:

```text
symlink/path normalization phải deterministic;
root phải khớp một project duy nhất;
unregistered root -> reject;
ambiguous root -> reject;
project lookup failure -> reject trước write;
không tự register project;
không fallback sang global skills hoặc project khác;
```

Lỗi không được lộ secret hoặc raw database details:

```text
Current directory is not a ForgeRust-managed project
Project root is ambiguous
ForgeRust project lookup is unavailable
```

## 6. Settings entry và project binding

Sau khi resolve current project, adapter ghi entry vào project-local settings.

Claude:

```text
<current-project>/.mcp.json
```

Codex:

```text
<current-project>/.codex/config.toml
```

Entry phải dùng executable absolute đã resolve và project binding deterministic. Ưu tiên root đã canonicalize nếu client thật sự truyền working directory/root đúng; nếu client không bảo đảm cwd hoặc không hỗ trợ root binding, dùng project ID nội bộ được lấy tự động từ database — người dùng không phải nhập ID.

Ví dụ contract logic:

```text
user command: không có --project-id;
ForgeRust lookup: tìm được id 10 từ current root;
settings args: được tạo tự động theo adapter;
server: validate lại binding khi spawn.
```

Không dùng literal `${PWD}` hoặc shell interpolation chưa được client xác minh. Không ghi token/JWT/database password vào settings.

## 7. Failure behavior

### Đứng ngoài project managed

```bash
cd /tmp/unmanaged-project
forgerust mcp client install --client claude
```

Expected:

```text
exit non-zero;
Current directory is not a ForgeRust-managed project;
`.mcp.json` không được tạo hoặc thay đổi;
`.codex/config.toml` không được tạo hoặc thay đổi;
global settings không đổi.
```

### Database/config không khả dụng

Đây là lỗi preflight local, không được yêu cầu admin token như fallback:

```text
ForgeRust project lookup is unavailable
```

Không tự ghi settings không có project binding chỉ để command thành công.

### Existing settings

```text
unrelated MCP entries được giữ nguyên;
unmanaged `forgerust` entry không bị overwrite;
malformed config không partial-write;
atomic write;
```

## 8. Status, doctor, enable, disable, remove

Các command này dùng current directory nếu không truyền selector:

```bash
forgerust mcp client status --client claude
forgerust mcp client doctor --client claude
forgerust mcp client enable --client claude
forgerust mcp client disable --client claude
forgerust mcp client remove --client claude
```

Chúng phải:

```text
resolve current managed project trước;
đọc đúng settings trong project đó;
không đọc/sửa global settings;
không gọi admin HTTP;
không yêu cầu admin token;
```

Nếu chưa cài entry, `status`/`doctor` phải trả trạng thái bounded; `disable/remove` không được tạo file mới.

## 9. Tool exposure không bị trộn vào install

`install` chỉ cài settings. Nó không tự:

```text
register tool;
publish/enable global tool;
add/remove project exposure;
mutate ToolRegistry;
```

Tool workflow riêng:

```bash
forgerust mcp project tools list --project-id <id>
forgerust mcp project tools add --project-id <id> --name <name> --version <version> --yes
```

Nếu muốn workflow hoàn toàn không nhập project ID, cần bổ sung cùng current-directory default cho `mcp project tools` ở revision riêng hoặc trong cùng implementation plan:

```bash
cd /path/to/project
forgerust mcp project tools add --name <name> --version <version> --yes
```

Khi đó project ID được resolve từ current root, nhưng vẫn không cần admin token nếu user có project permission. Không dùng `client tools allow/deny` để thay thế server exposure.

## 10. Code boundary cần sửa

Các khu vực chính:

```text
src/cli/command.rs
  -> help/contract, selector optional và current-dir default.

src/cli/commands/mcp.rs
  -> client settings không đi qua admin_execute;
  -> resolve current managed project;
  -> command path/args không yêu cầu user project ID.

src/cli/dispatcher.rs
  -> giữ client path tách admin path.

project resolver/service
  -> canonical current root -> exact registered project.

client config adapters
  -> Claude `.mcp.json`;
  -> Codex `.codex/config.toml`;
  -> safe merge/atomic write.
```

Không sửa `admin_execute()` để bỏ token. Admin token vẫn phải bắt buộc cho `mcp admin`.

## 11. Tests bắt buộc

Tạo hoặc mở rộng tests:

```text
tests/mcp_cli_install_current_project.rs
tests/mcp_cli_config_merge.rs
tests/mcp_cli_project_resolution.rs
tests/mcp_cli_no_admin_token.rs
tests/mcp_cli_unmanaged_reject.rs
```

Coverage:

```text
install từ current registered project cho Claude;
install từ current registered project cho Codex;
install --client all;
không truyền project ID;
FORGERUST_MCP_ADMIN_TOKEN không được set vẫn install được;
admin endpoint không bị gọi;
unmanaged current directory bị reject;
symlink/canonical root resolve đúng;
A install không ghi B;
existing unrelated entries preserved;
unmanaged ForgeRust collision rejected;
dry-run không ghi;
malformed config không partial-write;
MCP entry args bind project đã resolve;
server spawn validate lại binding;
status/doctor/enable/disable/remove cùng current-dir contract.
```

Test `mcp admin` riêng để bảo đảm token boundary không bị hạ:

```text
mcp admin không có token -> reject;
mcp client install không có token -> không reject vì thiếu token.
```

## 12. Validation

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_cli_install_current_project --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_config_merge --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_project_resolution --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_no_admin_token --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_unmanaged_reject --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_agent_spawn --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
```

Report phải tách:

```text
fresh install/current-dir evidence;
no-admin-token evidence;
unmanaged rejection;
settings merge;
server stdio lifecycle;
admin token negative control;
passed/failed/ignored/blocked/not-run;
```

## 13. Acceptance

Chỉ kết luận:

```text
MCP CLI install / current project: PASS local
```

khi:

```text
đứng trong registered project và chạy install không cần --project-id;
không cần --project-root cho workflow bình thường;
không cần FORGERUST_MCP_ADMIN_TOKEN;
không gọi admin HTTP;
settings đúng file/project;
MCP args bind đúng project đã resolve;
unmanaged project bị reject trước write;
Claude/Codex adapter merge an toàn;
admin commands vẫn bắt buộc token;
full relevant regression không failed;
git diff --check PASS.
```

Nếu vẫn cần project ID hoặc admin token cho install:

```text
MCP CLI install / current project: PARTIAL local
```

Không được ghi `PASS` chỉ vì file settings được tạo; phải chứng minh đúng current-project resolution và token boundary.
