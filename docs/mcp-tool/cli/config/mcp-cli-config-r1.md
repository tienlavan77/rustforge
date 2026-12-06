# ForgeRust MCP CLI Config — Revision 1
## Hướng dẫn hoàn thiện project-local settings, tool allow/deny và client spawn evidence

> Ngày: 2026-12-05
>
> Nguồn: `docs/mcp-tool/mcp-cli-config-plan-rp.md` và `docs/mcp-tool/mcp-cli-config-report.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Kết luận report hiện tại

Implementation đã có project-local settings cho:

```text
Claude Code: .mcp.json
Codex CLI: .codex/config.toml
Global settings: không sửa
```

Các validation hiện có PASS:

```text
cargo fmt --check
cargo check --all-targets
CLI help parsing
git diff --check
```

Nhưng chưa đủ để claim Claude/Codex dùng được end-to-end vì:

```text
actual client spawn smoke: NOT RUN
production deployment evidence: NOT RUN
```

R1 phải ưu tiên kiểm tra behavior thật của file settings và lifecycle process, không chỉ kiểm tra compile hoặc file được tạo.

## 2. Mục tiêu Revision 1

Bắt buộc hoàn thành hoặc ghi blocker rõ ràng:

1. Xác minh `.mcp.json` đúng schema Claude Code thực tế.
2. Xác minh `.codex/config.toml` đúng schema Codex CLI thực tế.
3. Kiểm tra command/args được client spawn đúng, không truyền literal `${PWD}` sai.
4. Kiểm tra project A/B binding và không ghi nhầm settings.
5. Kiểm tra tool allow/deny trong file settings hoặc ghi `UNSUPPORTED` đúng theo client.
6. Kiểm tra enable/disable/remove chỉ sửa ForgeRust-owned entry.
7. Kiểm tra EOF/shutdown: client thoát thì `forgerust mcp-server` thoát, không orphan process.
8. Chạy lại relevant regression và tạo `mcp-cli-config-r1-rp.md`.

Không làm trong R1:

```text
không sửa global Claude/Codex settings;
không dùng HTTP/Streamable HTTP cho CLI feature;
không tích hợp CLI vào forgerust-server HTTP;
không thêm JWT HTTP cho stdio;
không mở arbitrary filesystem/shell/network tool;
không thay đổi ToolRegistry bằng client allow/deny;
không claim client compatibility nếu client binary/schema chưa được kiểm tra.
```

## 3. Client config contract phải xác minh bằng client thật

### 3.1 Claude Code

Kiểm tra trong environment/phiên bản đang dùng:

```text
project config location: `.mcp.json`;
root JSON shape;
mcp server key/name;
stdio command field;
args array;
enabled/disabled semantics;
tool allow/deny field hoặc permission mechanism;
```

Fixture tối thiểu:

```json
{
  "mcpServers": {
    "forgerust": {
      "command": "/absolute/path/to/forgerust",
      "args": ["mcp-server", "--project-id", "10"]
    }
  }
}
```

Không commit path máy cá nhân nếu repository không yêu cầu. Test có thể dùng temporary absolute binary path. Không dùng `${PWD}` trừ khi Claude Code thực sự expand biến đó; nếu client spawn trực tiếp thì dùng absolute project root hoặc project ID.

### 3.2 Codex CLI

Kiểm tra bằng Codex CLI/schema thực tế:

```text
`.codex/config.toml` có được đọc ở project scope không;
section MCP đúng tên;
command/args syntax đúng TOML;
project trust/approval behavior;
tool allow/deny syntax;
```

Ví dụ chỉ dùng sau khi schema đã xác minh:

```toml
[mcp_servers.forgerust]
command = "/absolute/path/to/forgerust"
args = ["mcp-server", "--project-id", "10"]
```

Không dùng schema Claude cho Codex. Nếu Codex version không hỗ trợ một field, adapter phải bỏ field đó và ghi `UNSUPPORTED`, không ghi TOML có field vô hiệu.

## 4. Tool allow/deny trong settings

Đây là acceptance bắt buộc, không chỉ là CLI help.

### 4.1 Policy chuẩn

ForgeRust phải quản lý policy nội bộ bounded:

```text
allowed:
  skills_discover
  skills_load
  skills_discover_and_load

denied:
  các tool bị tắt trong client settings
```

Tool identity dùng version nếu client hỗ trợ:

```text
skills_discover@1
skills_load@1
skills_discover_and_load@1
```

Không wildcard allow. Không để tool vừa allow vừa deny; reject conflict trước khi ghi.

### 4.2 File settings phải biểu diễn policy đúng schema

Khi chạy:

```bash
forgerust mcp client tools allow --client claude --name skills_discover
forgerust mcp client tools deny --client claude --name skills_load
```

CLI phải cập nhật đúng field mà Claude Code thực tế đọc. Với Codex cũng vậy.

Không được tự tạo field như:

```json
"allowedTools": [...]
"deniedTools": [...]
```

hoặc:

```toml
tools.allow = [...]
tools.deny = [...]
```

nếu client không hỗ trợ. Nếu client không có denylist:

```text
client-side deny: UNSUPPORTED
```

và server-side capability policy vẫn là authorization boundary.

### 4.3 Semantics phải test

```text
server entry disabled -> client không spawn MCP process;
tool denied -> client không expose/gọi tool nếu client hỗ trợ filter;
tool allowed -> client có thể gọi, server vẫn kiểm tra status/policy;
client allow nhưng server disabled -> tool_disabled;
client deny bị bypass bằng request thủ công -> server vẫn enforce;
```

Nếu client không expose tool filtering, CLI chỉ được báo trạng thái `UNSUPPORTED`, không claim deny đã có hiệu lực.

## 5. Project resolution và isolation

Test bằng ít nhất hai registered project:

```text
install từ project A -> args bind A;
install từ project B -> args bind B;
A không overwrite `.mcp.json`/`.codex/config.toml` của B;
--project-id A từ cwd B -> behavior documented và không ghi nhầm root;
root unregistered -> reject;
ambiguous root -> reject;
```

Mỗi generated entry phải bind deterministic:

```text
--project-id <registered-id>
```

hoặc:

```text
--project-root <canonical-registered-root>
```

Khuyến nghị dùng `--project-id` trong generated settings vì không phụ thuộc shell expansion/path variable. Nếu dùng root, path phải là giá trị đã canonicalize, không nhận root từ agent tool call.

## 6. Safe merge, ownership và rollback

CLI phải:

```text
đọc file trước khi sửa;
preserve MCP servers không thuộc ForgeRust;
refuse overwrite unmanaged `forgerust` entry;
backup managed entry trước update/remove;
write temporary file + atomic rename;
preserve restrictive permissions;
remove đúng ForgeRust entry;
không xóa toàn bộ settings.
```

Test:

```text
malformed JSON/TOML -> stable error, file gốc giữ nguyên;
unwritable file -> stable error, không partial write;
existing unrelated server -> vẫn còn;
unmanaged name collision -> reject;
repeated install -> idempotent;
remove rồi install -> restore đúng entry;
```

Không ghi token/JWT/password/database URL vào settings hoặc backup.

## 7. Process lifecycle và EOF

Client smoke phải theo dõi process thật:

```text
start Claude/Codex với project config;
client spawn `forgerust mcp-server`;
initialize;
notifications/initialized;
tools/list;
tools/call skills_discover;
client exit;
stdin đóng/EOF tới server;
server process thoát trong timeout hữu hạn;
không có orphan `forgerust mcp-server`;
```

Nếu client binary không có hoặc không thể chạy headless:

```text
Claude spawn smoke: NOT AVAILABLE / NOT RUN
Codex spawn smoke: NOT AVAILABLE / NOT RUN
```

Không dùng việc `forgerust mcp-server` chạy foreground thủ công làm bằng chứng client spawn. Không dùng HTTP server process thay cho stdio lifecycle test.

MCP server phải giữ:

```text
stdout chỉ JSON-RPC;
stderr diagnostics;
EOF graceful;
child task shutdown bounded;
no panic/hang/orphan.
```

## 8. Enable/disable/remove server entry

```bash
forgerust mcp client enable --client all
forgerust mcp client disable --client claude
forgerust mcp client remove --client codex
```

Xác minh:

```text
enable -> client đọc/spawn entry;
disable -> client không spawn nhưng backup/managed metadata còn;
remove -> chỉ xóa ForgeRust-owned entry sau confirmation;
không ảnh hưởng server HTTP, ToolRegistry, database hoặc project khác.
```

## 9. Tests và validation

Tạo hoặc mở rộng:

```text
tests/mcp_cli_config.rs
tests/mcp_cli_config_merge.rs
tests/mcp_cli_config_scope.rs
tests/mcp_cli_client_spawn.rs
```

Chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_cli_config --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_config_merge --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_config_scope --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_client_spawn --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

Nếu R1 chỉ sửa documentation hoặc client fixture mà không sửa Rust code, report phải phân biệt fresh checks và inherited runtime evidence.

## 10. Report Revision 1

Tạo:

```text
docs/mcp-tool/mcp-cli-config-r1-rp.md
```

Report phải ghi:

```text
Claude `.mcp.json` schema/status;
Codex `.codex/config.toml` schema/status;
actual generated command/args;
project A/B isolation;
tool allow/deny actual support hoặc UNSUPPORTED;
safe merge/ownership/rollback;
client spawn/EOF/shutdown;
Claude actual smoke;
Codex actual smoke;
passed/failed/ignored/blocked/not-run;
working tree/HEAD;
remote exact-SHA CI.
```

Không ghi client PASS chỉ vì `cargo check` hoặc CLI help parsing PASS.

## 11. Acceptance Revision 1

Chỉ kết luận:

```text
MCP CLI config / Revision 1: PASS local
```

khi:

```text
Claude project settings đúng schema hoặc status unsupported được ghi rõ;
Codex project settings đúng schema hoặc status unsupported được ghi rõ;
project A/B generated args bind đúng;
tool allow/deny được biểu diễn đúng schema hoặc UNSUPPORTED trung thực;
config merge/atomic write/ownership PASS;
client spawn/initialize/tools/list/tools/call/EOF PASS nếu binary available;
MCP stdio regression PASS;
full relevant regression PASS;
git diff --check PASS.
```

Nếu actual client spawn chưa chạy:

```text
MCP CLI config / Revision 1: PARTIAL local
```

Nếu client không có trong environment:

```text
Claude client: NOT AVAILABLE / NOT RUN
Codex client: NOT AVAILABLE / NOT RUN
MCP CLI config: PASS local only if protocol/config evidence otherwise complete; vendor client compatibility remains unverified
```

Không tạo revision tiếp theo chỉ để lặp lại `NOT AVAILABLE`; chỉ mở revision mới khi code/schema/adapter thay đổi hoặc client binary được cấp.
