# ForgeRust MCP CLI Dynamic Registry — Revision 11
## Hướng dẫn xử lý dứt điểm: chốt code, không lặp kiểm tra environment

> Ngày: 2026-12-06
>
> Nguồn: `mcp-cli-tools-dynamic-registry-r10-rp.md`.
>
> Trạng thái: FINAL CODE CLOSURE / MAINTENANCE WITH ENVIRONMENT BLOCKER

## 1. Kết luận Revision 10

R10 đã xác minh đủ boundary code local:

```text
mcp tools -> local registry transaction, không HTTP/admin token: PASS
mcp client -> local project settings: PASS
mcp admin -> HTTP loopback + admin token: PASS
builtin handler allowlist: PASS
unknown handler fail closed khi projection validate: PASS theo code
runtime stdio persistent projection, không fallback active hardcode: PASS theo code/review
mcp_stdio: 3 passed, 0 failed
EOF/no-orphan: PASS
cargo fmt --check: PASS
cargo check --all-targets: PASS
git diff --check: PASS
```

Các mục chưa có evidence chỉ bị chặn bởi environment:

```text
isolated schema: BLOCKED — ERROR 1044
project-owned datadir: BLOCKED — Errcode 13
unknown-handler isolated row: NOT VERIFIED
disabled-row isolated projection: NOT VERIFIED
A/B isolated exposure: BLOCKED
full all-target aggregate: NOT VERIFIED
```

Đây không còn là thiếu sót code đã biết. Không cần tạo thêm revision để lặp lại cùng permission blocker.

## 2. Xử lý code dứt điểm

R11 phải là closure cuối cho code, không phải một vòng test environment mới.

### 2.1 Không sửa runtime chỉ để vượt blocker

Không được:

```text
đổi production pool để né fixture;
cho phép local CLI gọi HTTP/token;
bỏ builtin handler allowlist;
cho arbitrary executable/shell/dynamic library;
fallback hardcoded active tool khi database không đọc được;
nuốt lỗi database thành tools/list rỗng;
đánh dấu test ignored;
đổi assertion để che ERROR 1044/Errcode 13.
```

### 2.2 Chỉ sửa nếu code review tìm thấy lỗi thật

Các điều kiện code closure cần giữ:

```text
McpCommand::Tools không gọi admin_execute();
McpCommand::Client không gọi admin_execute();
admin_execute() vẫn bắt buộc FORGERUST_MCP_ADMIN_TOKEN;
local `mcp tools` không đọc admin token;
local `mcp client install` không cần project ID/token cho current project;
registry projection chỉ resolve handler allowlist;
unknown handler fail closed;
active runtime state không fallback hardcoded;
project exposure được enforce ở tools/list và tools/call;
request không override project binding;
EOF graceful/no-orphan;
```

Nếu các điều kiện trên đúng, **không thêm code mới**. Chỉ cập nhật documentation/report để phân loại environment dependency.

## 3. Test closure có thể chạy ngay

Chạy đúng một lần closure validation trên môi trường hiện tại, không tạo database/datadir mới:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_cli_tools_local_mutation --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_dynamic_registry --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_dynamic_stdio --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_install_current_project --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_no_admin_token --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

Không cần lặp full all-target nếu dependency đã được xác định là blocked và không có environment thay đổi. Report phải giữ:

```text
full all-target aggregate: NOT VERIFIED — blocked by unavailable isolated fixture
```

Không copy số full regression từ revision cũ.

## 4. Acceptance phân tầng

### Code/local acceptance

Có thể chốt:

```text
MCP CLI dynamic registry — local code boundary: PASS
```

Phạm vi:

```text
local command routing;
no HTTP/no token cho mcp tools/client;
admin auth boundary;
builtin allowlist;
persistent projection design;
stdio protocol/EOF/no-orphan;
config/project scope tests đã chạy.
```

### Isolated integration acceptance

Không được chốt:

```text
MCP CLI dynamic registry — isolated integration: PASS
```

vì các bằng chứng này chưa chạy được:

```text
unknown-handler row trên isolated DB;
disabled-row projection trên isolated DB;
A/B isolated exposure;
full all-target aggregate mới.
```

Phân loại:

```text
Isolated integration: BLOCKED — environment owner dependency
```

## 5. Báo cáo và trạng thái cuối

Tạo report closure nếu workflow bắt buộc:

```text
docs/mcp-tool/cli/tools/mcp-cli-tools-dynamic-registry-r11-rp.md
```

Report phải ghi chính xác:

```text
MCP CLI dynamic registry — local code boundary: PASS
MCP CLI dynamic registry — isolated integration: BLOCKED
Full all-target aggregate: NOT VERIFIED
```

Không dùng một nhãn PASS duy nhất để che phần blocked. Không ghi `implementation incomplete` cho phần code đã xác minh; ghi rõ blocker thuộc environment.

## 6. Hướng dẫn cho environment owner

Để mở isolated integration sau này, environment owner cần cung cấp một trong:

```text
MariaDB disposable instance đã khởi tạo và cấp schema;
pre-provisioned disposable schema với quyền test account;
CI service/container có datadir và port được quản lý;
fixture harness có quyền cleanup chính instance của nó.
```

Không yêu cầu developer tự sửa permission hệ thống hoặc xóa application data.

Khi dependency sẵn sàng, chạy **một** verification task mới:

```text
fresh seed/migration;
local register/publish/enable không HTTP/token;
unknown/disabled row;
A/B stdio;
full all-target regression.
```

Đó là verification event mới, không phải lý do để tạo các revision lặp lại trong lúc môi trường không đổi.

## 7. Maintenance boundary

Sau R11:

```text
không tạo R12/R13 chỉ để kiểm tra lại ERROR 1044/Errcode 13;
không tạo revision chỉ vì vendor smoke unavailable;
không sửa code khi chỉ thiếu environment dependency;
```

Chỉ mở revision mới khi có:

```text
code/runtime change;
security/policy issue;
fixture implementation change;
isolated environment capability mới;
new regression;
client/schema capability change.
```

## 8. Kết luận

R11 được dùng để chốt code dứt điểm:

```text
MCP CLI dynamic registry — local code boundary: PASS
MCP CLI dynamic registry — isolated integration: BLOCKED
```

Không cần tiếp tục kiểm tra lặp lại. Phần code local chuyển sang maintenance mode; phần isolated integration chờ environment owner cung cấp fixture được cấp quyền.
