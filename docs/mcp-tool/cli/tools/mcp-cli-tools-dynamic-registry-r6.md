# ForgeRust MCP CLI Dynamic Registry — Revision 6
## Hướng dẫn tiếp tục sau khi thiếu report R5 và chốt local CLI mutation boundary

> Ngày: 2026-12-06
>
> Nguồn dự kiến: `mcp-cli-tools-dynamic-registry-r5-rp.md`.
>
> Trạng thái: BLOCKED — R5 REPORT NOT FOUND / READY FOR IMPLEMENTATION

## 1. Kiểm tra Revision 5

File được yêu cầu:

```text
docs/mcp-tool/cli/tools/mcp-cli-tools-dynamic-registry-r5-rp.md
```

Hiện file này **không tồn tại**, nên không có evidence để nghiệm thu R5. Không được suy đoán R5 đã chạy hoặc copy số liệu từ R4.

Trạng thái bắt buộc:

```text
MCP CLI dynamic tool registry / Revision 5: NOT VERIFIED
```

Và do thiếu report:

```text
không được kết luận PASS local;
không được gọi local register/publish/enable đã hoạt động;
không được gọi full regression PASS;
không được gọi HTTP/token boundary đã được sửa.
```

## 2. Boundary phải giữ đúng theo yêu cầu

R6 phải xác minh ba path tách biệt:

```text
mcp client install/status/doctor/enable/disable/remove
  -> local project settings
  -> không HTTP server
  -> không FORGERUST_MCP_ADMIN_TOKEN

mcp tools register/publish/enable/disable
  -> local registry transaction/service
  -> không HTTP server
  -> không FORGERUST_MCP_ADMIN_TOKEN
  -> không đi qua `admin_execute()`

mcp admin tools/approval/audit/...
  -> trusted HTTP control plane
  -> loopback + FORGERUST_MCP_ADMIN_TOKEN bắt buộc
```

Không được sửa bằng cách bỏ token khỏi `mcp admin`. Chỉ local `mcp tools` và `mcp client` mới được miễn HTTP/token theo workflow đã chốt.

## 3. R6 phải triển khai hoặc xác minh local registry path

### 3.1 Command routing

Kiểm tra dispatcher và executor:

```text
McpCommand::Tools -> local registry executor;
McpCommand::Client -> local settings executor;
McpCommand::Admin -> `admin_execute()`;
```

Các command sau không được tạo HTTP request:

```bash
forgerust mcp tools handlers list --json
forgerust mcp tools register-builtin --builtin skills_discover --yes
forgerust mcp tools register ...
forgerust mcp tools publish ...
forgerust mcp tools enable ...
forgerust mcp tools disable ...
```

Chúng phải dùng local Settings/database/service transaction. Không đọc `FORGERUST_MCP_ADMIN_TOKEN`.

### 3.2 Local mutation semantics

Local registry service phải hỗ trợ:

```text
register built-in handler;
publish;
enable/disable;
list handlers/tools;
validation;
transaction atomic;
idempotent duplicate;
conflicting duplicate rejection;
revision/concurrency nếu schema yêu cầu;
audit metadata bounded nếu contract yêu cầu.
```

Không nhận hoặc thực thi:

```text
arbitrary shell;
arbitrary executable path;
dynamic library;
agent-provided capability;
project override trong tool call.
```

Built-in handler catalog vẫn là allowlist Rust:

```text
skills_discover
skills_load
skills_discover_and_load
```

## 4. Live local evidence bắt buộc

Dùng disposable MariaDB/database test riêng. Không chạy `forgerust-server` HTTP. Không set token:

```text
FORGERUST_MCP_ADMIN_TOKEN unset;
```

Chạy local commands:

```bash
forgerust mcp tools handlers list --json
forgerust mcp tools register-builtin --builtin skills_discover --yes
forgerust mcp tools publish --name skills_discover --version 1 --yes
forgerust mcp tools enable --name skills_discover --version 1 --yes
```

Evidence phải chứng minh:

```text
command exit thành công;
không có HTTP request;
không cần admin token;
registry row còn tồn tại sau process exit;
register lại cùng metadata idempotent;
conflicting metadata bị reject;
unknown builtin bị reject;
disabled row không được runtime expose.
```

Nếu local command vẫn gọi HTTP hoặc báo thiếu token:

```text
local CLI registry mutation: FAIL / NOT IMPLEMENTED
```

Không chuyển sang `mcp admin` để tạo PASS thay thế.

## 5. Dynamic runtime proof

Để chứng minh active tool state không còn hardcode:

```text
1. Seed/register `skills_discover` trong disposable registry.
2. Khởi động MCP stdio process.
3. Gọi `tools/list`, xác nhận tool xuất hiện.
4. Disable hoặc remove row bằng local CLI.
5. Restart MCP process.
6. Gọi `tools/list`, xác nhận tool biến mất.
7. Gọi `tools/call`, xác nhận bị reject bounded.
8. Enable lại bằng local CLI.
9. Restart process và xác nhận tool xuất hiện/call lại được.
```

Unknown handler test:

```text
row handler_key không thuộc built-in catalog;
projection không expose row;
tools/call bị reject bounded;
process không panic.
```

Chỉ làm trên disposable database. Không sửa production registry.

## 6. Project exposure và install

Đứng trong project managed:

```bash
cd /path/to/managed-project
forgerust mcp project tools add \
  --name skills_discover \
  --version 1 \
  --yes

forgerust mcp client install --client claude
```

Cả hai path đều phải:

```text
không cần --project-id cho current-directory workflow;
không cần --project-root cho workflow bình thường;
không cần FORGERUST_MCP_ADMIN_TOKEN;
không cần HTTP server.
```

Project A/B phải được kiểm tra:

```text
A expose -> A tools/list/call được;
B không expose -> B không thấy/call được;
A install không ghi settings B;
client settings không cấp quyền vượt registry/exposure.
```

## 7. Admin negative control

Giữ test đối chứng:

```text
FORGERUST_MCP_ADMIN_TOKEN unset;
`mcp admin tools list` -> reject `MCP admin token is required`;
`mcp tools register-builtin` -> không reject vì thiếu token;
`mcp client install` -> không reject vì thiếu token.
```

Đây là bằng chứng hai boundary được tách, không phải lý do để bỏ authentication khỏi admin path.

## 8. Filesystem/database fixture

R5 phải ghi rõ nếu gặp quota hoặc MariaDB blocker:

```text
filesystem quota -> BLOCKED;
MariaDB unavailable -> BLOCKED;
PoolTimedOut -> FAILED/BLOCKED tùy root cause;
```

Không được:

```text
đánh dấu ignored;
xóa dữ liệu ngoài disposable fixture;
đổi test để giảm coverage;
copy số pass cũ;
gọi full regression PASS khi còn failed.
```

## 9. Tests và validation

Tạo hoặc mở rộng:

```text
tests/mcp_cli_tools_local_mutation.rs
tests/mcp_cli_tools_register_builtin.rs
tests/mcp_cli_tools_dynamic_registry.rs
tests/mcp_cli_tools_dynamic_stdio.rs
tests/mcp_cli_no_admin_token.rs
tests/mcp_cli_install_current_project.rs
```

Coverage:

```text
local tools mutation no HTTP/no token;
admin command missing-token rejection;
client install missing-token success;
seed/backfill fresh + legacy;
register/publish/enable/disable persistence;
duplicate/conflict/unknown handler;
disabled-row tools/list/tools/call;
A/B exposure;
EOF/no orphan;
full regression.
```

Chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_cli_tools_local_mutation --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_register_builtin --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_dynamic_registry --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_dynamic_stdio --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_no_admin_token --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_install_current_project --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

## 10. Report R6

Sau khi triển khai/chạy thật, tạo:

```text
docs/mcp-tool/cli/tools/mcp-cli-tools-dynamic-registry-r6-rp.md
```

Report phải có:

```text
R5 report missing và status NOT VERIFIED;
local routing proof;
HTTP server absent proof;
admin token unset proof;
local register/publish/enable fresh results;
admin negative control;
registry persistence;
dynamic tools/list/tools/call;
unknown handler;
A/B exposure;
EOF/no orphan;
full regression mới;
passed/failed/ignored/blocked/not-run;
working tree/HEAD.
```

## 11. Acceptance R6

Chỉ kết luận:

```text
MCP CLI dynamic tool registry / Revision 6: PASS local
```

khi đồng thời:

```text
R5 implementation/report gap đã được xử lý;
local mcp tools mutation chạy không HTTP/server/token;
mcp client install chạy không HTTP/server/token/project ID;
mcp admin vẫn yêu cầu token;
persistent registry điều khiển runtime;
unknown/arbitrary handler fail closed;
A/B tools/list/tools/call isolation PASS;
EOF/no orphan PASS;
full regression mới có 0 failed;
git diff --check PASS.
```

Nếu report R5 vẫn thiếu hoặc local tools mutation vẫn phụ thuộc admin HTTP/token:

```text
MCP CLI dynamic tool registry / Revision 6: PARTIAL local
```
