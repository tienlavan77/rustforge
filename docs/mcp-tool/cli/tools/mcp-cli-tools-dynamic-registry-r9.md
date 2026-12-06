# ForgeRust MCP CLI Dynamic Registry — Revision 9
## Hướng dẫn closure khi isolated database bị chặn dai dẳng

> Ngày: 2026-12-06
>
> Nguồn: `mcp-cli-tools-dynamic-registry-r8-rp.md`.
>
> Trạng thái: READY FOR CLOSURE / NO-FALSE-PASS POLICY

## 1. Kết luận Revision 8

R8 đã hoàn tất kiểm tra Đường B một cách trung thực:

```text
mcp tools local routing/mutation không HTTP/token: PASS bounded
mcp client local path không HTTP/token: PASS bounded
mcp admin thiếu token: PASS negative control
mcp_stdio: 3 passed, 0 failed
local dynamic mutation tests: 3 targets, 4 passed, 0 failed
cargo fmt --check: PASS
git diff --check: PASS
```

Nhưng môi trường không cung cấp isolated database:

```text
CREATE DATABASE -> ERROR 1044
project-owned MariaDB datadir -> Errcode 13
fresh isolated migration/seed/register -> BLOCKED
unknown-handler isolated projection -> NOT VERIFIED
disabled-row isolated projection -> NOT VERIFIED
A/B isolated exposure -> BLOCKED
full all-target aggregate mới -> NOT VERIFIED
```

Trạng thái tổng thể:

```text
MCP CLI dynamic tool registry / Revision 8: PARTIAL local
```

Không có evidence mới trong R8 để nâng thành PASS.

## 2. Quyết định R9

R9 không được tiếp tục lặp cùng một vòng sửa code để vượt giới hạn môi trường. Có hai kết quả hợp lệ:

### Environment vẫn bị chặn

Đóng implementation local với boundary rõ:

```text
local CLI routing/mutation: PASS bounded;
local stdio protocol/EOF: PASS;
admin token separation: PASS;
isolated database integration: BLOCKED;
A/B live exposure trên isolated fixture: BLOCKED;
full all-target aggregate: NOT VERIFIED;
MCP CLI dynamic registry: PARTIAL local / environment-blocked.
```

### Có isolated environment mới

Chỉ khi test harness/CI cung cấp database/schema hoặc instance riêng có quyền hợp lệ, mới chạy fresh isolated verification theo Section 5-8.

Không tự ý:

```text
sửa chmod/chown hệ thống;
xóa application database/data/logs;
dùng application DB để giả disposable PASS;
bỏ test/đổi thành ignored;
đánh dấu full regression PASS khi command chưa có aggregate summary.
```

## 3. Boundary local phải giữ nguyên

```text
mcp tools register/publish/enable/disable
  -> local database/service transaction
  -> không HTTP server
  -> không FORGERUST_MCP_ADMIN_TOKEN

mcp client install/status/doctor/enable/disable/remove
  -> local project settings
  -> current managed project
  -> không HTTP server/token/project ID cho workflow bình thường

mcp admin ...
  -> HTTP control plane
  -> loopback + FORGERUST_MCP_ADMIN_TOKEN bắt buộc
```

Không sửa `admin_execute()` để làm local path thành công. Không route local commands qua admin HTTP chỉ để có evidence.

## 4. Code review/verification trước closure

Không cần thêm runtime code nếu các điều kiện sau đã đúng:

```text
McpCommand::Tools không gọi admin_execute();
McpCommand::Client không gọi admin_execute();
admin_execute() vẫn reject khi token thiếu;
builtin handler chỉ resolve từ allowlist;
unknown handler fail closed;
registry projection không fallback active list hardcode;
client install dùng current managed project;
project exposure không cấp global permission;
MCP stdio giữ EOF/no-orphan.
```

Nếu một điều kiện chưa đúng, tạo code change cụ thể và mở revision mới với test tương ứng. Không gọi R9 là closure nếu routing boundary còn sai.

## 5. Khi có isolated environment: fresh acceptance matrix

Chỉ chạy khi dependency đã có thật:

```text
FORGERUST_MCP_ADMIN_TOKEN unset cho local registry tests;
HTTP admin server tắt;
database/schema/instance test-owned hoặc được cấp quyền;
```

Chạy local mutations:

```bash
forgerust mcp tools handlers list --json
forgerust mcp tools register-builtin --builtin skills_discover --yes
forgerust mcp tools publish --name skills_discover --version 1 --yes
forgerust mcp tools enable --name skills_discover --version 1 --yes
forgerust mcp tools list --json
```

Phải xác minh:

```text
row tồn tại sau process exit;
register cùng metadata idempotent;
conflict reject;
unknown builtin reject;
disable/enable persistence;
```

Admin negative control:

```text
mcp admin tools list không token -> reject token required.
```

## 6. Dynamic projection và unknown handler

Trong isolated DB:

```text
enable skills_discover -> process restart -> tools/list có tool;
disable/remove -> process restart -> tools/list không có tool;
tools/call sau disable -> reject bounded;
enable lại -> list/call hoạt động;
unknown handler_key -> không expose, call reject, process không panic.
```

Đây là evidence cần thiết để chứng minh database registry điều khiển runtime thay vì hardcoded active definitions.

## 7. A/B exposure

Trong isolated environment:

```text
project A expose skills_discover;
project B không expose skills_discover;
```

Expected:

```text
A tools/list có tool và call được;
B tools/list không có tool và call bị reject;
remove A không đổi B;
registry disable thắng A/B;
request không override project binding;
EOF/no-orphan cho cả hai child.
```

Nếu current-directory resolver cho project tools chưa hoàn chỉnh, ghi limitation cụ thể; không claim no-ID workflow PASS.

## 8. Full regression và report

Khi có isolated environment hoặc khi chỉ đóng theo Đường B, report phải tách rõ:

```text
fresh pass/fail;
inherited pass;
blocked dependency;
not-run;
ignored + reason;
local no-token evidence;
admin negative control;
full all-target aggregate nếu có.
```

Validation khi có fixture:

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
git status --short
git rev-parse HEAD
```

Không copy `238 passed` hoặc số cũ khác. Chỉ ghi số của command đã exit hoàn tất.

## 9. Report Revision 9

Tạo:

```text
docs/mcp-tool/cli/tools/mcp-cli-tools-dynamic-registry-r9-rp.md
```

Nếu môi trường vẫn bị chặn, report nên là closure report và ghi:

```text
R8 confirmation;
no new code change nếu boundary đã đúng;
local bounded evidence;
ERROR 1044/Errcode 13 dependency classification;
unknown/A-B/full regression boundary;
why not PASS;
maintenance/blocked status;
```

Nếu isolated environment đã có, report ghi thêm fresh matrix Sections 5-7.

## 10. Acceptance R9

### Isolated environment vẫn unavailable

Không được kết luận toàn bộ dynamic registry PASS. Kết luận trung thực:

```text
MCP CLI dynamic tool registry / Revision 9: PARTIAL local — environment-blocked
```

Có thể đóng phần code local ở boundary:

```text
local CLI path: implementation verified;
local stdio protocol: PASS;
admin security boundary: PASS.
```

Không mở R10 chỉ để lặp lại cùng dependency thiếu quyền.

### Isolated environment available và tests pass

Chỉ khi đó mới kết luận:

```text
MCP CLI dynamic tool registry / Revision 9: PASS local
```

với điều kiện:

```text
isolated seed/migration/register lifecycle PASS;
database projection controls tools/list/tools/call;
unknown handler fail closed;
A/B exposure PASS;
local no-token path PASS;
admin token negative control PASS;
EOF/no-orphan PASS;
full all-target regression mới có 0 failed;
git diff --check PASS.
```

## 11. Không tạo revision tuần tự không có thay đổi

Sau R9, chỉ mở revision mới khi có:

```text
isolated test environment mới;
code/runtime change;
fixture change;
security/policy issue;
new regression;
client/schema capability change.
```

Không mở revision mới chỉ vì vendor smoke unavailable hoặc cùng `ERROR 1044`/`Errcode 13` chưa thay đổi.
