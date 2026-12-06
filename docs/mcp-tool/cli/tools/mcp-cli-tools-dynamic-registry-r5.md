# ForgeRust MCP CLI Dynamic Registry — Revision 5
## Hướng dẫn sửa local CLI registry path, không phụ thuộc HTTP admin/token

> Ngày: 2026-12-06
>
> Nguồn: `mcp-cli-tools-dynamic-registry-r4-rp.md` và phần trao đổi về workflow CLI local.
>
> Trạng thái: READY FOR IMPLEMENTATION / LOCAL CLI REGISTRY PATH

## 1. Kết luận Revision 4

R4 đã xử lý đúng migration/runtime một phần:

```text
handler_key legacy normalization: PASS
cargo run -- migrate: PASS
baseline handler keys hợp lệ: PASS
binary stdio protocol: PASS
mcp_stdio: 3 passed, 0 failed
cargo fmt --check: PASS
cargo check --all-targets: PASS
5 contract tests: PASS
```

Nhưng R4 report đang dùng sai boundary cho mục tiêu CLI local khi ghi:

```text
chưa có live register/publish/enable qua CLI admin token;
CLI control plane cần JWT admin hợp lệ và server HTTP đang chạy;
register-builtin vẫn qua admin control plane và yêu cầu admin token.
```

Đối với workflow đã chốt, đây không phải acceptance path của `mcp tools register/publish/enable`. Phải tách:

```text
mcp tools register/publish/enable
  -> local ForgeRust CLI registry path
  -> direct local database/service transaction
  -> không cần server HTTP
  -> không cần FORGERUST_MCP_ADMIN_TOKEN
  -> không đi qua admin_execute()

mcp admin tools ...
  -> remote/trusted HTTP control plane
  -> cần server loopback đang chạy
  -> cần FORGERUST_MCP_ADMIN_TOKEN
```

Vì full regression và live local CLI mutation chưa được chứng minh, status vẫn là:

```text
MCP CLI dynamic tool registry / Revision 4: PARTIAL local
```

## 2. Mục tiêu Revision 5

R5 phải sửa/kiểm tra đúng local CLI path:

1. `mcp tools register-builtin` chạy trực tiếp local, không gọi admin HTTP.
2. `mcp tools register`, `publish`, `enable`, `disable` dùng local transaction/service.
3. Các lệnh trên không yêu cầu `FORGERUST_MCP_ADMIN_TOKEN`.
4. Các lệnh trên không yêu cầu `forgerust-server` HTTP đang chạy.
5. `mcp admin ...` vẫn giữ token boundary, không được hạ bảo mật.
6. Local CLI registry mutation vẫn có validation, transaction, idempotency, audit/concurrency phù hợp.
7. Chạy live local register/publish/enable trong disposable database không có HTTP server/token.
8. Chạy full regression mới sau khi đổi routing.
9. Tạo `mcp-cli-tools-dynamic-registry-r5-rp.md`.

## 3. Command routing bắt buộc

Tách dispatcher rõ ràng:

```text
McpCommand::Client -> local settings path
McpCommand::Tools  -> local registry path
McpCommand::Admin  -> admin_execute() + loopback + admin token
```

Không được route các command sau qua `admin_execute()`:

```bash
forgerust mcp tools handlers list
forgerust mcp tools register-builtin --builtin <key> --yes
forgerust mcp tools register ...
forgerust mcp tools publish ...
forgerust mcp tools enable ...
forgerust mcp tools disable ...
```

Chỉ route nhóm này qua admin executor:

```bash
forgerust mcp admin tools ...
forgerust mcp admin audit ...
forgerust mcp admin approval ...
```

Negative boundary tests:

```text
FORGERUST_MCP_ADMIN_TOKEN unset + no HTTP server:
  mcp tools register-builtin -> được phép chạy local;
  mcp tools publish/enable -> được phép chạy local;
  mcp client install -> được phép chạy local;
  mcp admin tools list -> reject vì thiếu token.
```

Nếu local CLI vẫn yêu cầu operator authorization, dùng cơ chế local phù hợp của application; không biến thành HTTP admin token requirement và không ghi credential vào report.

## 4. Local registry service

Tạo hoặc dùng service riêng, ví dụ:

```text
LocalToolRegistryService
  -> Settings::from_env
  -> create_pool
  -> migration/schema check
  -> handler catalog validation
  -> transaction
  -> registry row mutation
  -> bounded result
```

Service phải hỗ trợ:

```text
register built-in;
publish;
enable;
disable;
list handlers/tools;
expected revision/concurrency;
idempotent duplicate;
conflicting duplicate rejection;
audit metadata nếu schema yêu cầu.
```

Không gọi:

```text
HTTP client;
admin_execute();
FORGERUST_MCP_ADMIN_TOKEN;
forgerust-server;
```

`mcp client install` vẫn chỉ là file/config operation nhưng có thể resolve current managed project theo contract; không bị kéo vào registry admin path.

## 5. Built-in registration semantics

Built-in handler catalog vẫn là allowlist an toàn:

```text
skills_discover
skills_load
skills_discover_and_load
```

CLI local register phải:

```text
validate builtin key tồn tại;
lấy schema/capability/handler_key từ trusted catalog;
insert/update registry trong local transaction;
không nhận arbitrary executable/shell/dynamic library;
không cho caller tự cấp capability;
không cho caller override project binding;
```

Commands:

```bash
forgerust mcp tools handlers list --json

forgerust mcp tools register-builtin \
  --builtin skills_discover \
  --yes

forgerust mcp tools publish \
  --name skills_discover \
  --version 1 \
  --yes

forgerust mcp tools enable \
  --name skills_discover \
  --version 1 \
  --yes
```

Expected local flow:

```text
command exit 0;
row persistent trong disposable DB;
không có HTTP request;
không cần admin token;
MCP restart đọc row;
tools/list phản ánh row;
tools/call dispatch builtin handler.
```

## 6. Migration và seed

Giữ migration R4 đã normalize legacy handler keys:

```text
SkillsDiscover -> skills_discover
SkillsLoad -> skills_load
SkillsDiscoverAndLoad -> skills_discover_and_load
```

R5 phải xác định rõ seed behavior:

```text
migration/persistence initialization seed idempotent;
không duplicate `(name, version)`;
handler_key và legacy handler nhất quán;
row invalid fail closed;
server startup không âm thầm gọi admin HTTP;
```

Test database mới và database có legacy rows. Không dùng HTTP server để chứng minh migration/seed.

## 7. Live local test matrix

Dùng disposable MariaDB và **không khởi động `forgerust-server` HTTP**. Unset token trong test process:

```text
FORGERUST_MCP_ADMIN_TOKEN không tồn tại;
```

Chạy:

```bash
forgerust mcp tools handlers list --json
forgerust mcp tools register-builtin --builtin skills_discover --yes
forgerust mcp tools publish --name skills_discover --version 1 --yes
forgerust mcp tools enable --name skills_discover --version 1 --yes
```

Kiểm tra:

```text
registry row tồn tại sau process exit;
register cùng metadata lần hai idempotent;
conflict metadata bị reject;
unknown builtin bị reject;
disabled row không xuất hiện trong runtime list;
```

Sau đó chạy MCP stdio process thật:

```text
initialize;
tools/list;
tools/call skills_discover;
EOF;
bounded exit;
no orphan.
```

Admin negative control chạy riêng, không cần HTTP success:

```text
mcp admin không có token -> reject MCP admin token required;
mcp tools local không có token -> không reject vì thiếu token.
```

## 8. Unknown handler fail closed

Trên disposable database בלבד:

```text
tạo row handler_key không thuộc built-in catalog;
load projection;
row không được expose;
tools/call bị reject bounded;
process không panic;
```

Không sửa production database để tạo unknown handler test. Không dùng arbitrary executable để chứng minh dynamic registry.

## 9. Project exposure và current-project install

Sau local registry lifecycle:

```bash
cd /path/to/managed-project
forgerust mcp project tools add \
  --name skills_discover \
  --version 1 \
  --yes

forgerust mcp client install --client claude
```

Không cần:

```text
--project-id;
--project-root;
FORGERUST_MCP_ADMIN_TOKEN;
forgerust-server HTTP.
```

Kiểm tra A/B:

```text
project A expose -> A tools/list/call được;
project B không expose -> B không thấy/call được;
install từ A không ghi settings B;
client settings không cấp quyền ngoài registry/exposure.
```

## 10. Tests bắt buộc

Tạo hoặc mở rộng:

```text
tests/mcp_cli_tools_dynamic_registry.rs
tests/mcp_cli_tools_register_builtin.rs
tests/mcp_cli_tools_local_mutation.rs
tests/mcp_cli_tools_registry_migration.rs
tests/mcp_cli_tools_dynamic_stdio.rs
tests/mcp_cli_no_admin_token.rs
tests/mcp_cli_install_current_project.rs
```

Coverage:

```text
local register/publish/enable không HTTP/token;
admin command vẫn reject khi thiếu token;
HTTP server không chạy vẫn local mutation PASS;
seed/backfill fresh và legacy;
duplicate/idempotency/conflict;
unknown handler fail closed;
disabled-row projection;
stdio tools/list/tools/call;
A/B exposure;
current-project install no-token/no-ID;
EOF/no orphan;
full regression.
```

## 11. Validation

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_cli_tools_dynamic_registry --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_register_builtin --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_local_mutation --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_registry_migration --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_dynamic_stdio --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_no_admin_token --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_install_current_project --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

Report phải tách:

```text
local CLI mutation fresh evidence;
admin-token negative control;
HTTP server absent evidence;
seed/migration;
registry projection;
stdio list/call;
A/B isolation;
passed/failed/ignored/blocked/not-run;
quota/fixture status;
vendor smoke.
```

Nếu local CLI vẫn gọi HTTP hoặc cần token, status tối đa là:

```text
MCP CLI dynamic tool registry / Revision 5: PARTIAL local
```

## 12. Report Revision 5

Tạo:

```text
docs/mcp-tool/cli/tools/mcp-cli-tools-dynamic-registry-r5-rp.md
```

Report phải ghi rõ hai boundary đối lập:

```text
mcp tools register/publish/enable: local, no HTTP, no admin token;
mcp client install: local settings, no HTTP, no admin token;
mcp admin ...: HTTP control plane, admin token required.
```

Không dùng câu “live register/publish/enable cần server/token” để đánh giá local CLI feature; đó chỉ là path `mcp admin`.

## 13. Acceptance Revision 5

Chỉ kết luận:

```text
MCP CLI dynamic tool registry / Revision 5: PASS local
```

khi:

```text
local tools register/publish/enable chạy không HTTP/server/token;
active runtime list lấy từ persistent registry;
seed/backfill live PASS;
unknown/arbitrary handler bị reject;
tools/list/tools/call stdio phản ánh registry;
project A/B isolation PASS;
client install current project không ID/token;
mcp admin token boundary vẫn giữ;
EOF/no orphan PASS;
full regression mới có 0 failed;
git diff --check PASS.
```

Nếu chỉ có admin HTTP lifecycle evidence mà chưa có local CLI mutation evidence:

```text
MCP CLI dynamic tool registry / Revision 5: PARTIAL local
```
