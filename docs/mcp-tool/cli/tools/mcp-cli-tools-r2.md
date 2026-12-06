# ForgeRust MCP CLI Tools — Revision 2
## Hướng dẫn triển khai project exposure để Agent CLI thật sự dùng được tool

> Ngày: 2026-12-05
>
> Nguồn: `docs/mcp-tool/cli/tools/mcp-cli-tools-r1-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION / PROJECT EXPOSURE

## 1. Kết luận Revision 1

R1 đã triển khai đúng boundary an toàn nhưng chưa hoàn thành mục tiêu sử dụng:

```text
`forgerust mcp tools ...` catalog/lifecycle alias: PASS compile/contract
`mcp project tools list|add|remove` command contract: PASS
project exposure mutation: UNSUPPORTED / CONFIRMATION_REQUIRED
persistent project exposure policy: CHƯA CÓ
client settings: không bị mutate bởi project exposure command
server registry/capability policy: vẫn authoritative
MCP stdio/full regression inherited: 236 passed, 0 failed, 2 ignored
actual Claude/Codex vendor smoke: NOT AVAILABLE / NOT RUN
```

R1 không được nghiệm thu là `PASS` vì Agent CLI chưa có đường hoàn chỉnh để chọn một tool đã enable cho project và nhận tool đó qua `tools/list`/`tools/call`.

```text
MCP CLI tool exposure / Revision 1: PARTIAL local
```

## 2. Mục tiêu Revision 2

R2 phải triển khai persistent project exposure policy, hoặc chứng minh bằng safe refusal rằng thiết kế này không được hỗ trợ. Mục tiêu chính là workflow sau phải có behavior thật:

```bash
forgerust mcp tools list --json
forgerust mcp project tools add --project-id <id> --name <name> --version <version> --yes
forgerust mcp project tools list --project-id <id> --json
forgerust mcp client install --client claude --project-id <id>
# Claude/Codex MCP session -> tools/list -> tools/call
```

Bắt buộc:

1. Thêm schema/storage/API cho project exposure, hoặc ghi rõ lý do blocked/unsupported.
2. `add`/`remove` phải mutate đúng project, không mutate global ToolRegistry.
3. MCP registry snapshot phải lọc theo project exposure trước khi trả `tools/list`.
4. `tools/call` phải enforce cùng project exposure, không chỉ lọc trên output.
5. Project A không thấy hoặc gọi được tool chỉ expose cho project B.
6. Tool global chưa `published/enabled` không thể được expose.
7. Agent CLI thấy tool sau session mới hoặc `notifications/tools/list_changed`/refresh behavior được xác minh.
8. Tạo `mcp-cli-tools-r2-rp.md` với fresh evidence và status trung thực.

## 3. Phân biệt registry, lifecycle và exposure

Giữ ba tầng độc lập:

```text
ToolRegistry:
  tool definition/name/version/capability/status.

Lifecycle:
  draft -> published -> enabled -> disabled/draining/removed.

Project exposure:
  project_id + tool name/version + exposure status.
```

`project tools add` chỉ thêm exposure cho project đã đăng ký. Nó không tự publish, enable hoặc thay đổi global tool status.

Ngược lại:

```text
registry disabled -> mọi project call bị reject;
project exposure absent -> tool không xuất hiện trong project tools/list;
project exposure present + registry enabled -> tool có thể xuất hiện;
client settings -> không cấp thêm quyền.
```

## 4. Persistence và API contract

Thiết kế storage phải có uniqueness và concurrency rõ ràng. Có thể dùng bảng mới hoặc cơ chế tương đương, nhưng tối thiểu cần biểu diễn:

```text
project_id;
tool_name;
tool_version;
status/exposed;
created_at/updated_at;
revision hoặc optimistic-concurrency marker;
actor/audit reference nếu hệ thống audit yêu cầu.
```

Bắt buộc:

```text
unique(project_id, tool_name, tool_version);
foreign key hoặc validation tới registered project;
foreign key/validation tới tool registry;
add idempotent;
remove idempotent hoặc trả not_found rõ;
project khác không bị update;
transaction atomic;
```

Không ghi token, password, JWT, database URL, raw skill content hoặc executable tùy ý vào exposure policy.

Nếu dùng HTTP control-plane endpoint nội bộ, endpoint phải:

```text
trusted operator/project authorization;
validate project ownership/scope;
validate tool lifecycle;
write audit event;
redact secrets;
không được gọi từ agent `tools/call`.
```

`forgerust mcp project tools ...` phải sử dụng cùng policy boundary; không bypass qua file settings.

## 5. CLI behavior

### List

```bash
forgerust mcp project tools list --project-id 10 --json
```

Phải trả bounded metadata:

```json
{
  "project_id": 10,
  "tools": [
    {
      "name": "skills_discover",
      "version": "1",
      "exposed": true,
      "registry_status": "enabled"
    }
  ]
}
```

Không expose hidden source path hoặc skill content.

### Add

```bash
forgerust mcp project tools add \
  --project-id 10 \
  --name skills_discover \
  --version 1 \
  --yes
```

Validation:

```text
project 10 tồn tại và được phép quản lý;
tool/version tồn tại;
tool đã published và enabled;
project exposure chưa có hoặc add là idempotent;
--dry-run không ghi;
thiếu --yes/confirmation không ghi mutation;
```

Nếu tool chưa enabled, trả lỗi rõ:

```text
Tool must be published and enabled before project exposure
```

Không tự động enable global tool bằng `project tools add`.

### Remove

```bash
forgerust mcp project tools remove \
  --project-id 10 \
  --name skills_discover \
  --version 1 \
  --yes
```

Remove chỉ xóa exposure của project 10. Nó không:

```text
disable global tool;
xóa registry definition;
xóa settings Claude/Codex;
ảnh hưởng project 11.
```

## 6. MCP server enforcement

Khi tạo MCP session, server phải xác định project context một lần từ `--project-id`/registered root. Sau đó:

```text
registry snapshot
  -> filter enabled tools
  -> filter tools exposed cho bound project
  -> tools/list trả danh sách đã lọc
```

Khi `tools/call`:

```text
validate tool name/version;
validate registry status;
validate capability;
validate project exposure của bound project;
reject project argument override;
chạy handler trong project context immutable.
```

Không chỉ lọc `tools/list` rồi để `tools/call` gọi được tool không expose. Test bắt buộc:

```text
project A expose T -> A tools/list có T, A call có thể thành công;
project B không expose T -> B tools/list không có T, B call bị reject;
registry disable T -> cả A và B call bị reject;
request argument cố đổi project -> reject;
```

Lỗi phải bounded, không lộ nội bộ:

```text
tool_not_found
tool_not_allowed
tool_disabled
project_context_mismatch
```

## 7. Refresh và lifecycle

Sau mutation exposure trong khi session đang chạy, chọn và document một behavior:

```text
server gửi `notifications/tools/list_changed`;
hoặc session mới mới thấy thay đổi;
hoặc client phải restart và status nói rõ.
```

Không claim live refresh nếu chưa có test. MCP stdio process vẫn phải:

```text
stdout chỉ JSON-RPC;
stderr diagnostics;
EOF graceful;
no orphan;
project binding bất biến.
```

Tool list không được phụ thuộc vào client-side allow/deny; server exposure là đường chính để Agent CLI sử dụng tool.

## 8. Security và authorization

Project exposure không được trở thành đường tắt để agent tự cấp quyền:

```text
agent `tools/call` không được gọi registry mutation;
agent không được add/remove exposure;
client settings không mutate database policy;
project_id từ request body không override process binding;
user chỉ quản lý project được authorize;
operator lifecycle mutation vẫn cần trusted authorization.
```

Không mở arbitrary tool execution. Tool mới vẫn phải có handler được allowlist/registry map, capability rõ ràng và project scope.

Baseline hiện tại:

```text
skills_discover
skills_load
skills_discover_and_load
```

R2 không được dùng manifest để cho chạy arbitrary shell/script/network mà không có handler và policy riêng.

## 9. Tests bắt buộc

Tạo hoặc mở rộng:

```text
tests/mcp_cli_tools_project_scope.rs
tests/mcp_cli_tools_lifecycle.rs
tests/mcp_cli_tools_agent_spawn.rs
tests/mcp_http_project_tools.rs
```

Coverage tối thiểu:

```text
migration/schema tạo exposure policy;
list project A/B độc lập;
add enabled tool thành công;
add draft/published/disabled tool bị reject;
add duplicate idempotent;
remove chỉ ảnh hưởng target project;
wrong/unregistered project bị reject;
unauthorized project mutation bị reject;
dry-run không mutate;
confirmation thiếu không mutate;
registry disable làm mọi project call reject;
tools/list lọc đúng exposure;
tools/call enforce exposure;
request không override bound project;
notifications/refresh hoặc session-restart contract;
MCP stdio EOF/no orphan;
existing config merge vẫn PASS;
MariaDB fixture lifecycle không timeout.
```

Tách evidence:

```text
storage/API tests;
ForgeRust MCP subprocess tests;
Claude actual client smoke;
Codex actual client smoke;
NOT AVAILABLE/NOT RUN/UNSUPPORTED/BLOCKED.
```

## 10. Validation

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_cli_tools_project_scope --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_lifecycle --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_agent_spawn --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_project_tools --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

Report phải ghi số mới, không copy số `236 passed` cũ nếu code/schema thay đổi. Nếu MariaDB fixture hoặc vendor client không khả dụng:

```text
fixture blocked -> BLOCKED, không gọi full regression PASS;
vendor binary unavailable -> NOT AVAILABLE / NOT RUN;
```

## 11. Report Revision 2

Tạo:

```text
docs/mcp-tool/cli/tools/mcp-cli-tools-r2-rp.md
```

Report phải có:

```text
R1 confirmation;
exposure schema/migration/API;
CLI list/add/remove behavior;
project A/B isolation;
registry-vs-exposure lifecycle;
tools/list filtering;
tools/call enforcement;
refresh/session behavior;
audit/authorization;
MCP subprocess/EOF evidence;
full regression mới;
passed/failed/ignored/blocked/not-run;
Claude/Codex actual smoke boundary;
working tree/HEAD;
remote exact-SHA CI.
```

## 12. Acceptance Revision 2

Chỉ kết luận:

```text
MCP CLI tool exposure / Revision 2: PASS local
```

khi đồng thời:

```text
project exposure persistence hoạt động;
add/remove scoped đúng và có authorization;
registry lifecycle không bị bypass;
tools/list chỉ trả tool hợp lệ cho bound project;
tools/call enforce cùng policy;
Agent CLI subprocess nhận tools/list/call hoặc limitation được ghi rõ;
A/B không leak tool/context;
EOF/no orphan PASS;
full relevant regression mới không failed;
client smoke status trung thực;
git diff --check PASS.
```

Nếu exposure vẫn `UNSUPPORTED`, hoặc chỉ command contract/registry alias PASS mà chưa có persistent policy và MCP enforcement:

```text
MCP CLI tool exposure / Revision 2: PARTIAL local
```

Không nghiệm thu chỉ vì `mcp tools list` hoặc `mcp admin tools register` chạy được. Mục tiêu là Agent CLI thực sự thấy và gọi được tool theo project policy.
