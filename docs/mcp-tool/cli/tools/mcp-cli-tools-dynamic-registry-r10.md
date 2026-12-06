# ForgeRust MCP CLI Dynamic Registry — Revision 10
## Hướng dẫn closure có điều kiện và xử lý dependency isolated environment

> Ngày: 2026-12-06
>
> Nguồn: `mcp-cli-tools-dynamic-registry-r9-rp.md`.
>
> Trạng thái: READY FOR CLOSURE / ENVIRONMENT-DEPENDENT ACCEPTANCE

## 1. Kết luận Revision 9

R9 không có code/runtime change mới và đã xác minh các boundary local:

```text
McpCommand::Tools -> local registry executor: PASS
McpCommand::Client -> local project settings: PASS
mcp admin -> admin token boundary: PASS
builtin handler allowlist: PASS
persistent runtime projection/no hardcoded active fallback: PASS
mcp_stdio: 3 passed, 0 failed
local dynamic registry tests: PASS
local mutation/admin boundary: 2 passed, 0 failed
git diff --check: PASS
```

Nhưng các evidence sau vẫn bị environment block:

```text
isolated database/schema: BLOCKED — ERROR 1044
project-owned MariaDB datadir: BLOCKED — Errcode 13
unknown-handler isolated projection: NOT VERIFIED
disabled-row isolated projection: NOT VERIFIED
A/B isolated exposure: BLOCKED
full all-target aggregate: NOT VERIFIED
```

Vì vậy không được kết luận toàn bộ dynamic registry là PASS:

```text
MCP CLI dynamic tool registry / Revision 9: PARTIAL local — environment-blocked
```

## 2. Quyết định R10: không lặp code revision nếu không có dependency mới

R10 không được tạo thêm code chỉ để lặp lại:

```text
ERROR 1044;
Errcode 13;
MariaDB datadir unavailable;
vendor smoke unavailable.
```

Các boundary local đã đúng. Nếu environment không cung cấp isolated database mới, R10 nên là closure report với phạm vi:

```text
local CLI routing/mutation: PASS bounded;
local client install: PASS bounded;
stdio protocol/EOF/no-orphan: PASS;
admin token boundary: PASS;
isolated registry/A-B/full aggregate: BLOCKED/NOT VERIFIED.
```

Chỉ mở code change mới nếu review phát hiện một trong các lỗi thật:

```text
local `mcp tools` vẫn gọi HTTP/admin executor;
local install vẫn đòi token/project ID trái contract;
runtime còn fallback active hardcode;
unknown handler không fail closed;
policy/project isolation regression;
EOF/no-orphan regression;
security finding.
```

## 3. Boundary bắt buộc trong closure

Giữ nguyên ba path:

```text
mcp tools register/publish/enable/disable
  -> local database/service transaction
  -> không HTTP server
  -> không FORGERUST_MCP_ADMIN_TOKEN

mcp client install/status/doctor/enable/disable/remove
  -> current managed project settings
  -> không HTTP server
  -> không admin token
  -> không cần project ID cho workflow bình thường

mcp admin ...
  -> loopback HTTP control plane
  -> FORGERUST_MCP_ADMIN_TOKEN bắt buộc
```

Không sửa `admin_execute()` để bỏ authentication. Không chuyển local commands sang HTTP chỉ để lấy thêm evidence.

## 4. Nếu environment owner cung cấp isolated fixture

Chỉ khi có dependency mới hợp lệ, chạy fresh matrix trên database/instance test-owned hoặc được cấp quyền:

```text
HTTP admin server không cần chạy cho local mutations;
FORGERUST_MCP_ADMIN_TOKEN unset;
instance/schema isolated;
readiness connection thật;
cleanup success/failure;
```

Local lifecycle:

```bash
forgerust mcp tools handlers list --json
forgerust mcp tools register-builtin --builtin skills_discover --yes
forgerust mcp tools publish --name skills_discover --version 1 --yes
forgerust mcp tools enable --name skills_discover --version 1 --yes
forgerust mcp tools list --json
```

Negative control:

```text
mcp admin tools list khi token unset -> reject `MCP admin token is required`.
```

Fresh runtime matrix:

```text
registry enabled row -> stdio tools/list có tool;
disable/remove row -> restart process -> tool biến mất;
tools/call sau disable -> reject bounded;
unknown handler -> không expose, call reject, process không panic;
A expose, B không expose -> A list/call PASS, B list/call reject;
EOF/no-orphan cho A/B.
```

Full regression chỉ được gọi PASS sau khi command chạy đến exit và có aggregate mới:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_cli_tools_local_mutation --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_dynamic_registry --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_dynamic_stdio --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_project_scope --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_install_current_project --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
```

Không copy số liệu từ R6-R9.

## 5. Nếu environment tiếp tục bị chặn

Report R10 phải ghi rõ:

```text
isolated registry integration: BLOCKED — ERROR 1044 / missing authorized fixture;
project-owned datadir: BLOCKED — Errcode 13;
unknown-handler isolated projection: NOT VERIFIED;
disabled-row isolated projection: NOT VERIFIED;
A/B isolated exposure: BLOCKED;
full all-target aggregate: NOT VERIFIED.
```

Không được:

```text
xóa application data;
sửa permission hệ thống trái phép;
dùng application database để giả isolated PASS;
đổi test thành ignored;
ghi full regression PASS không có aggregate;
claim dynamic registry toàn bộ PASS.
```

Trong trường hợp này, không cần mở R11. Chuyển phần đã verify sang maintenance/blocked dependency boundary và chờ environment owner cung cấp fixture hợp lệ.

## 6. Report Revision 10

Nếu workflow yêu cầu report, tạo:

```text
docs/mcp-tool/cli/tools/mcp-cli-tools-dynamic-registry-r10-rp.md
```

Report phải tách rõ:

```text
R9 confirmation;
code boundary verification;
fresh local tests;
HTTP/token negative control;
isolated environment availability;
unknown/disabled row status;
A/B status;
full regression status;
passed/failed/ignored/blocked/not-run;
working tree/HEAD;
remote exact-SHA CI.
```

Nếu không có code change hoặc isolated environment mới, report R10 không được tạo thêm yêu cầu kỹ thuật mới.

## 7. Acceptance R10

### Khi vẫn bị environment-blocked

Kết luận trung thực:

```text
MCP CLI dynamic tool registry / Revision 10: PARTIAL local — environment-blocked
```

Phạm vi local đã xác minh:

```text
local CLI routing/mutation: PASS bounded;
client install boundary: PASS bounded;
MCP stdio/EOF/no-orphan: PASS;
admin security boundary: PASS.
```

Phạm vi chưa nghiệm thu:

```text
isolated live registry projection;
unknown-handler database row;
disposable A/B exposure;
full all-target aggregate.
```

### Khi có isolated environment và mọi test PASS

Chỉ khi đó mới kết luận:

```text
MCP CLI dynamic tool registry / Revision 10: PASS local
```

với điều kiện fresh isolated matrix và full regression đều có `0 failed`.

## 8. Maintenance boundary

Sau R10, không tạo revision tuần tự chỉ vì dependency environment chưa được cấp. Chỉ mở revision mới nếu có:

```text
isolated environment mới;
code/runtime change;
fixture change;
security/policy issue;
new regression;
client/schema capability change.
```
