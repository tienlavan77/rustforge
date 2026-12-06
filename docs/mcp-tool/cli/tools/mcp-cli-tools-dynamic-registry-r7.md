# ForgeRust MCP CLI Dynamic Registry — Revision 7
## Hướng dẫn hoàn tất disposable fixture, A/B exposure và full regression

> Ngày: 2026-12-06
>
> Nguồn: `mcp-cli-tools-dynamic-registry-r6-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION / FINAL LIVE EVIDENCE

## 1. Kết luận Revision 6

R6 đã sửa đúng boundary quan trọng:

```text
mcp tools ...: local database transaction, không HTTP/token
mcp client ...: local settings, không HTTP/token
mcp admin ...: HTTP loopback + admin token
register-builtin: trusted builtin catalog, idempotent
local mutation live với HTTP tắt + token unset: PASS
admin missing-token negative control: PASS
6 test targets, 7 passed, 0 failed: PASS
mcp_stdio: 3 passed, 0 failed: PASS
```

Nhưng chưa nghiệm thu vì:

```text
disposable schema: BLOCKED (ERROR 1044 / datadir permission)
full all-target regression: NOT VERIFIED
unknown-handler live test: CHƯA CÓ
A/B local mutation/exposure flow: CHƯA CÓ
```

Trạng thái:

```text
MCP CLI dynamic tool registry / Revision 6: PARTIAL local
```

Application MariaDB đã được dùng cho live local evidence, nhưng chưa đủ thay thế disposable isolated schema cho acceptance cuối.

## 2. Mục tiêu Revision 7

R7 phải hoàn tất evidence còn thiếu mà không làm sai boundary đã chốt:

1. Tạo fixture database disposable hợp lệ hoặc cung cấp dependency rõ ràng nếu môi trường không cho phép.
2. Chạy migration/seed/local register/publish/enable trong fixture riêng.
3. Chạy unknown-handler fail-closed test trên disposable database.
4. Chạy A/B project exposure qua local CLI và MCP stdio thật.
5. Chạy full all-target regression và lấy aggregate summary đáng tin cậy.
6. Giữ `mcp tools`/`mcp client` không cần HTTP server hoặc admin token.
7. Giữ `mcp admin` bắt buộc token.
8. Tạo `mcp-cli-tools-dynamic-registry-r7-rp.md`.

Không làm:

```text
không dùng application database cho acceptance cuối nếu disposable fixture là requirement;
không xóa production/application data;
không nới quyền MariaDB account ngoài phạm vi được phép;
không sửa permission hệ thống trái phép;
không bỏ unknown-handler test;
không đánh dấu full regression PASS khi command chưa hoàn tất;
không hạ admin-token boundary;
không route local commands qua admin_execute();
không cho arbitrary shell/executable/dynamic library.
```

## 3. Disposable database recovery

### 3.1 Dependency preflight

Ghi redacted:

```text
fixture database engine/version;
account có CREATE DATABASE hay không;
fixture schema/database allocation;
datadir ownership/permission;
port/socket isolation;
readiness probe;
cleanup ownership.
```

Không ghi username/password, database URL hoặc token vào report.

### 3.2 Đường chạy hợp lệ

Chọn một phương án được phép và ghi rõ:

```text
MariaDB disposable instance do test harness/CI cung cấp;
pre-provisioned disposable schema mà test account được authorize;
container/isolated service do test environment quản lý;
```

Không dùng application schema làm disposable bằng cách đổi tên hoặc truncate. Nếu không có phương án hợp lệ:

```text
Disposable database: BLOCKED — thiếu CREATE DATABASE/instance write permission
Full integration regression: BLOCKED/NOT RUN
Status: PARTIAL local
```

Không tự ý `chmod`, `chown`, kill service hoặc xóa datadir không thuộc test run.

### 3.3 Fixture requirements

Fixture phải có:

```text
schema/instance riêng;
readiness kiểm tra connection thật;
migration chạy trước test;
bounded connection pool;
cleanup success/failure;
không stale daemon/process;
không PoolTimedOut;
```

## 4. Live local registry matrix

Trong disposable fixture, không chạy HTTP admin server và unset token:

```text
FORGERUST_MCP_ADMIN_TOKEN unset;
HTTP admin listener không chạy.
```

Chạy local commands:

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
forgerust mcp tools list --json
```

Expected:

```text
mọi local command exit thành công;
không HTTP request;
không đọc admin token;
row persistent sau process exit;
register trùng metadata idempotent;
conflicting metadata reject;
unknown builtin reject;
disable/enable state persist.
```

Negative control:

```text
forgerust mcp admin tools list
  -> MCP admin token is required khi token unset.
```

## 5. Dynamic projection proof

Dùng chính disposable registry để chứng minh active list không hardcode:

```text
1. Enable skills_discover.
2. Start MCP stdio process bound project fixture.
3. `tools/list` có skills_discover.
4. Local CLI disable/remove row.
5. Restart MCP process.
6. `tools/list` không có skills_discover.
7. `tools/call` bị reject bounded.
8. Local CLI enable lại.
9. Restart MCP process.
10. `tools/list` có lại và `tools/call` dispatch handler.
```

Unknown handler:

```text
chèn row handler_key không thuộc built-in catalog trong disposable DB;
load projection;
row không xuất hiện trong tools/list;
call bị reject bounded;
process không panic.
```

Không tạo unknown row trong application/production database.

## 6. A/B project exposure

Tạo hai registered disposable projects:

```text
A expose skills_discover;
B không expose skills_discover.
```

Chạy local project commands không project ID nếu current-directory resolver đã có:

```bash
cd <project-a>
forgerust mcp project tools add \
  --name skills_discover \
  --version 1 \
  --yes
forgerust mcp client install --client claude
```

Hoặc dùng explicit test-only selector nếu contract hiện tại yêu cầu, nhưng report phải ghi rõ limitation. Không gọi đó là current-directory PASS nếu vẫn bắt buộc ID.

MCP stdio matrix:

```text
A process tools/list có skills_discover;
A tools/call thành công;
B process tools/list không có skills_discover;
B tools/call tool_not_allowed/tool_not_found;
A remove exposure không đổi B;
registry disable thắng A/B;
project binding không bị request override;
EOF/no orphan cho cả hai.
```

## 7. Full regression

Sau khi fixture và tests sẵn sàng, chạy trọn lệnh và chờ exit:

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

Report phải ghi fresh:

```text
exit status;
passed;
failed;
ignored + reason;
blocked + dependency;
not-run;
fixture lifecycle;
local no-token evidence;
admin negative control;
A/B stdio;
unknown handler;
```

Không dùng số `238 passed` cũ hoặc số R6 cũ nếu chưa phải output của run R7.

## 8. Nếu disposable fixture vẫn BLOCKED

Nếu environment vẫn trả `ERROR 1044` hoặc datadir `Errcode 13` và không có test-owned recovery:

```text
không sửa dữ liệu hoặc permission ngoài quyền;
không giả tạo live disposable PASS;
report chính xác BLOCKED;
local application-database evidence giữ là PASS bounded;
full all-target aggregate giữ NOT VERIFIED/BLOCKED;
status tối đa PARTIAL local.
```

Trong trường hợp này vẫn có thể nghiệm thu riêng boundary routing đã chứng minh ở R6, nhưng **không nghiệm thu dynamic registry đầy đủ**.

## 9. Report Revision 7

Tạo:

```text
docs/mcp-tool/cli/tools/mcp-cli-tools-dynamic-registry-r7-rp.md
```

Report phải tách:

```text
R6 confirmation;
disposable fixture availability/root cause;
local registry mutation no HTTP/token;
admin negative control;
seed/migration;
dynamic disabled-row projection;
unknown handler;
A/B exposure;
stdio EOF/no orphan;
full regression fresh;
passed/failed/ignored/blocked/not-run;
working tree/HEAD;
remote exact-SHA CI.
```

## 10. Acceptance Revision 7

Chỉ kết luận:

```text
MCP CLI dynamic tool registry / Revision 7: PASS local
```

khi đồng thời:

```text
disposable fixture hoặc equivalent authorized isolated fixture PASS;
local register/publish/enable chạy không HTTP/server/admin token;
admin commands vẫn reject khi token thiếu;
registry persistent điều khiển tools/list/tools/call;
disabled/unknown handler fail closed;
A/B exposure stdio PASS;
current-project install không ID/token;
EOF/no orphan PASS;
full all-target regression mới có 0 failed;
git diff --check PASS.
```

Nếu fixture bị blocked hoặc full regression chưa có aggregate summary:

```text
MCP CLI dynamic tool registry / Revision 7: PARTIAL local
```

Không mở revision mới chỉ để lặp lại vendor smoke unavailable. Chỉ mở khi có code, fixture, security, policy hoặc regression change thực tế.
