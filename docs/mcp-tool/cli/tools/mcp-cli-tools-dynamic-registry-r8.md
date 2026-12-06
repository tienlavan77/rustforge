# ForgeRust MCP CLI Dynamic Registry — Revision 8
## Hướng dẫn chốt blocker fixture, A/B evidence và quyết định nghiệm thu

> Ngày: 2026-12-06
>
> Nguồn: `mcp-cli-tools-dynamic-registry-r7-rp.md`.
>
> Trạng thái: READY FOR FINAL ISOLATED-ENVIRONMENT VERIFICATION

## 1. Kết luận Revision 7

R7 đã xác nhận các phần local quan trọng:

```text
local mcp tools mutation không HTTP/token: PASS
mcp client local path không HTTP/token: PASS
mcp admin thiếu token: PASS negative control
mcp_stdio: 3 passed, 0 failed
local mutation/dynamic registry targets: 7 passed, 0 failed
handler allowlist/no arbitrary execution: PASS
EOF/no-orphan: PASS
```

Nhưng chưa nghiệm thu đầy đủ:

```text
disposable database/schema: BLOCKED — ERROR 1044
project-owned MariaDB datadir: BLOCKED — Errcode 13
A/B live exposure target: BLOCKED
live unknown-row projection trên isolated DB: NOT VERIFIED
full all-target aggregate: NOT VERIFIED
```

Trạng thái:

```text
MCP CLI dynamic tool registry / Revision 7: PARTIAL local
```

Không được đổi thành PASS chỉ vì application database path và unit/contract tests đã pass.

## 2. Mục tiêu Revision 8

R8 phải xử lý theo một trong hai đường hợp lệ, không lặp vô hạn cùng một lỗi permission:

### Đường A — Có isolated database được cấp quyền

Dùng một trong:

```text
MariaDB disposable instance do CI/test harness quản lý;
pre-provisioned disposable schema được cấp quyền cho test account;
container/service riêng do environment owner quản lý;
```

Sau đó chạy fresh migration, local registry mutation, unknown handler và A/B stdio.

### Đường B — Môi trường không thể cấp isolated database

Không tự ý sửa permission hoặc dữ liệu. Khi đó:

```text
local CLI routing/mutation: có thể nghiệm thu bounded;
stdio protocol/EOF: có thể nghiệm thu bounded;
isolated A/B registry evidence: BLOCKED;
full all-target regression: BLOCKED/NOT VERIFIED nếu fixture targets không chạy;
feature tổng thể: PARTIAL local.
```

Không mở thêm revision chỉ để lặp lại `ERROR 1044`/`Errcode 13` nếu không có dependency environment mới.

## 3. Preflight environment

Trước khi code/test:

```text
xác nhận database instance/schema test được cấp;
xác nhận test account có quyền cần thiết;
xác nhận temp volume có quota và write permission;
xác nhận HTTP admin server không cần chạy cho `mcp tools`;
xác nhận `FORGERUST_MCP_ADMIN_TOKEN` unset cho local mutation test.
```

Ghi report dạng redacted:

```text
isolated DB: AVAILABLE/BLOCKED;
CREATE DATABASE: AVAILABLE/NOT AVAILABLE;
datadir ownership: test-owned/externally managed;
filesystem quota: PASS/BLOCKED;
```

Không ghi username/password, token, database URL hoặc sensitive path.

## 4. Local CLI boundary — phải giữ nguyên

R8 không được quay lại cách đánh giá sai ở R4:

```text
mcp tools register/publish/enable/disable
  -> local DB/service transaction
  -> không HTTP server
  -> không admin token

mcp client install/status/doctor/enable/disable/remove
  -> local settings/current-project path
  -> không HTTP server
  -> không admin token

mcp admin ...
  -> HTTP control plane
  -> admin token bắt buộc
```

Test negative control:

```text
FORGERUST_MCP_ADMIN_TOKEN unset;
HTTP server tắt;
mcp tools register-builtin -> PASS local;
mcp tools publish/enable -> PASS local;
mcp client install -> PASS local;
mcp admin tools list -> reject token required.
```

Không sửa `admin_execute()` để bỏ token.

## 5. Isolated database test

Nếu Đường A khả dụng, chạy trong database/schema riêng:

```text
migration/seed/backfill hoàn tất;
ba baseline rows có handler_key hợp lệ;
register/publish/enable local transaction;
duplicate idempotent;
conflict/unknown handler reject;
disabled row persist;
cleanup success/failure.
```

Không khởi động `forgerust-server` HTTP cho local registry mutation. Không dùng application schema thay isolated fixture.

Nếu fixture không khả dụng, ghi rõ:

```text
isolated registry integration: BLOCKED — dependency environment
```

và không giả lập kết quả.

## 6. Dynamic projection và unknown handler

Với isolated registry:

```text
1. Enable `skills_discover`.
2. Start MCP stdio process.
3. `tools/list` có `skills_discover`.
4. Local CLI disable/remove row.
5. Restart process.
6. `tools/list` không có tool.
7. `tools/call` reject bounded.
8. Enable lại.
9. Restart và xác nhận tool/call hoạt động.
```

Unknown handler row chỉ được tạo trong disposable DB:

```text
handler_key không thuộc builtin catalog;
projection không expose row;
tools/call reject;
process không panic.
```

Nếu chỉ có contract test mà chưa có isolated DB, status là `NOT VERIFIED`, không phải PASS live.

## 7. A/B exposure matrix

Dùng hai project fixture đã registered trong isolated environment:

```text
A expose `skills_discover`;
B không expose `skills_discover`.
```

Chạy local project commands và MCP stdio thật:

```text
A tools/list có tool;
A tools/call dispatch đúng handler;
B tools/list không có tool;
B tools/call tool_not_allowed/tool_not_found;
remove A không đổi B;
registry disable thắng cả A/B;
request không đổi bound project;
EOF/no-orphan cho cả hai.
```

Nếu current-directory resolver chưa hỗ trợ project tools selector, được dùng explicit selector trong test nhưng report phải ghi limitation; không claim current-directory flow PASS nếu vẫn yêu cầu project ID.

## 8. Full regression

Chạy đầy đủ sau khi isolated fixture hoặc test harness được cung cấp:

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

Phải đợi command kết thúc và ghi fresh:

```text
exit status;
passed;
failed;
ignored + reason;
blocked + dependency;
not-run;
fixture lifecycle;
A/B matrix;
unknown handler;
local no-token/admin negative control.
```

Không dùng số `238 passed` hoặc số R7 cũ thay cho output R8.

## 9. Acceptance decision

### Nếu Đường A hoàn tất

Có thể kết luận:

```text
MCP CLI dynamic tool registry / Revision 8: PASS local
```

chỉ khi:

```text
isolated fixture PASS;
local register/publish/enable không HTTP/token;
admin token boundary PASS;
persistent registry điều khiển runtime;
disabled/unknown handler fail closed;
A/B stdio list/call PASS;
current-project install không ID/token;
EOF/no-orphan PASS;
full all-target regression mới có 0 failed;
git diff --check PASS.
```

### Nếu Đường B vẫn xảy ra

Kết luận trung thực:

```text
MCP CLI dynamic tool registry / Revision 8: PARTIAL local
```

Có thể ghi riêng các phần đã PASS:

```text
local CLI routing/mutation: PASS bounded trên application DB;
MCP stdio protocol/EOF: PASS;
admin token boundary: PASS;
isolated A/B/unknown-row/full regression: BLOCKED/NOT VERIFIED.
```

Không gọi toàn bộ dynamic registry PASS.

## 10. Report Revision 8

Tạo:

```text
docs/mcp-tool/cli/tools/mcp-cli-tools-dynamic-registry-r8-rp.md
```

Report phải có:

```text
R7 confirmation;
Đường A hoặc Đường B;
environment dependency status;
local no-HTTP/no-token evidence;
admin negative control;
seed/migration;
dynamic disabled-row projection;
unknown handler;
A/B exposure;
EOF/no-orphan;
full regression fresh hoặc BLOCKED;
passed/failed/ignored/blocked/not-run;
working tree/HEAD;
remote exact-SHA CI.
```

## 11. Không tạo revision lặp lại vô hạn

Nếu sau R8 không có isolated environment mới, không mở R9 chỉ để lặp lại:

```text
ERROR 1044;
Errcode 13;
MariaDB datadir unavailable;
vendor smoke unavailable.
```

Chỉ mở revision mới khi có:

```text
code/runtime change;
fixture/environment capability mới;
security/policy issue;
new regression;
client/schema change.
```
