# ForgeRust MCP CLI Config — Revision 2
## Hướng dẫn xác minh schema thực tế, tool filtering và client lifecycle

> Ngày: 2026-12-05
>
> Nguồn: `docs/mcp-tool/mcp-cli-config-r1.md` và `docs/mcp-tool/mcp-cli-config-r1-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION / CLIENT EVIDENCE

## 1. Kết luận Revision 1

Revision 1 đã xác định đúng kiến trúc:

```text
Claude/Codex project-local settings
    -> client tự spawn `forgerust mcp-server`
    -> MCP stdio theo từng project
```

Không dùng HTTP/Streamable HTTP cho CLI feature. HTTP/Streamable HTTP dành cho Agent SDK/remote clients trong kế hoạch riêng.

Các yêu cầu R1 đã được chốt:

```text
project A/B isolation;
`.mcp.json` cho Claude Code;
`.codex/config.toml` cho Codex CLI;
command/args bind project;
tool allow/deny phải dùng schema client thật hoặc ghi UNSUPPORTED;
safe merge/ownership/atomic write;
EOF phải kết thúc MCP process;
server policy vẫn là security boundary.
```

R2 phải tập trung vào evidence thực tế và không tiếp tục viết thêm transport.

## 2. Mục tiêu Revision 2

Bắt buộc thực hiện hoặc ghi rõ trạng thái:

1. Xác minh config schema/location của Claude Code phiên bản đang cài.
2. Xác minh config schema/location của Codex CLI phiên bản đang cài.
3. Kiểm tra generated entry được client parse và spawn thật.
4. Xác minh `initialize`, `notifications/initialized`, `tools/list` và `tools/call` qua subprocess do client quản lý.
5. Xác minh client-side tool allow/deny; nếu không hỗ trợ thì ghi `UNSUPPORTED`, không giả lập.
6. Xác minh client exit đóng stdin và ForgeRust MCP process thoát bounded, không orphan.
7. Xác minh config project A/B không ghi nhầm hoặc overwrite nhau.
8. Chạy relevant regression sau mọi code change và tạo `mcp-cli-config-r2-rp.md`.

Không làm trong R2:

```text
không sửa global settings;
không dùng HTTP/Streamable HTTP cho Claude/Codex CLI;
không thêm JWT HTTP cho stdio;
không thêm arbitrary filesystem/shell/network tools;
không để client allowlist bypass server policy;
không claim Claude/Codex PASS nếu binary/schema chưa thực sự chạy.
```

## 3. Preflight client availability

Trước khi sửa code hoặc ghi config thật, kiểm tra read-only:

```text
Claude Code binary/version/schema availability;
Codex CLI binary/version/schema availability;
project config path hiện tại;
quyền đọc/ghi project config;
ForgeRust binary path thực tế;
registered project root/id.
```

Không ghi credential hoặc full local config có secret vào report.

Phân loại rõ:

```text
AVAILABLE: binary và config schema có thể kiểm tra;
NOT AVAILABLE: binary không tồn tại trong environment;
BLOCKED: binary có nhưng policy/permission không cho chạy;
NOT RUN: chưa được phép hoặc chưa thực hiện.
```

Nếu client không có trong environment, không tự thêm dependency giả. Có thể hoàn thiện adapter/config fixture, nhưng report phải giữ:

```text
Claude client smoke: NOT AVAILABLE / NOT RUN
Codex client smoke: NOT AVAILABLE / NOT RUN
```

## 4. Claude Code adapter

### 4.1 Schema evidence

Xác minh bằng phiên bản Claude Code thực tế:

```text
project file `.mcp.json` được load;
root object và `mcpServers` đúng;
server name `forgerust` không xung đột;
`command` là executable path;
`args` là array đúng thứ tự;
project trust/approval không chặn server;
tool filtering field/permission mechanism thực sự được đọc.
```

Generated command phải bind deterministic, ưu tiên:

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

Không dùng literal `${PWD}` nếu client không expand shell variables. Không dùng command string chứa shell pipeline; client phải spawn executable trực tiếp.

### 4.2 Claude smoke

Nếu binary available:

```text
copy fixture `.mcp.json` vào temporary registered project;
start Claude/Codex CLI với project fixture;
confirm client recognizes `forgerust`;
confirm child command/args;
initialize;
tools/list;
tools/call skills_discover;
exit client;
wait bounded timeout;
assert child exited;
```

Nếu Claude CLI không hỗ trợ headless smoke, dùng cơ chế non-interactive/test mode chính thức nếu có; không gọi manual foreground `forgerust mcp-server` là client evidence.

## 5. Codex adapter

### 5.1 Schema evidence

Xác minh Codex CLI thực tế:

```text
`.codex/config.toml` được load ở project scope;
section/name MCP đúng;
`command` và `args` đúng TOML;
project trust/approval behavior;
tool allow/deny syntax;
client không bỏ qua entry vì field không được hỗ trợ.
```

Chỉ sau khi schema xác minh mới ghi fixture tương ứng, ví dụ:

```toml
[mcp_servers.forgerust]
command = "/absolute/path/to/forgerust"
args = ["mcp-server", "--project-id", "10"]
```

Không copy `.mcp.json` schema sang TOML. Nếu Codex không hỗ trợ per-tool deny:

```text
Codex client-side deny: UNSUPPORTED
ForgeRust server policy: vẫn enforce
```

### 5.2 Codex smoke

Nếu binary available:

```text
copy fixture `.codex/config.toml` vào temporary registered project;
start Codex CLI bằng project fixture;
confirm MCP server recognized;
confirm command/args;
initialize;
tools/list;
tools/call skills_discover;
exit client;
wait bounded timeout;
assert no orphan `forgerust mcp-server`.
```

## 6. Tool allow/deny evidence

### 6.1 Cấu hình chuẩn của ForgeRust

CLI phải giữ policy bounded:

```text
skills_discover
skills_load
skills_discover_and_load
```

Không wildcard. Không cho một tool đồng thời allow và deny; reject trước khi ghi.

### 6.2 Kiểm tra file thật

Chạy trong temporary project config, không ghi đè file user nếu chưa được phép:

```bash
forgerust mcp client tools allow --client claude --name skills_discover --project-root <fixture>
forgerust mcp client tools deny --client claude --name skills_load --project-root <fixture>
forgerust mcp client tools list --client claude --project-root <fixture> --json
```

Lặp lại cho Codex.

Phải chứng minh một trong hai kết quả:

```text
SUPPORTED:
  field/schema được client parse và tool filter có hiệu lực;

UNSUPPORTED:
  client không có semantics allow/deny tương ứng;
  CLI không ghi field giả;
  server-side policy vẫn là enforcement thật.
```

Không đánh dấu PASS chỉ vì JSON/TOML chứa tên tool. Phải kiểm tra client behavior hoặc ghi `UNSUPPORTED`.

### 6.3 Server policy precedence

Test:

```text
client allow + server tool enabled/policy allow -> call có thể thành công;
client allow + server tool disabled -> server reject;
client allow + server capability deny -> server reject;
client deny -> client không call nếu filtering supported;
manual tools/call bypass client -> server vẫn reject khi policy deny.
```

Client settings không mutate `ToolRegistry`, registry revision hoặc persistent admin policy.

## 7. Project A/B isolation

Dùng hai registered temporary projects:

```text
install project A -> generated args chỉ bind A;
install project B -> generated args chỉ bind B;
A config không sửa B config;
B config không sửa A config;
`--project-id A` từ cwd B ghi đúng target đã chọn hoặc reject theo contract;
unregistered root -> reject;
ambiguous root -> reject;
```

Sau khi spawn:

```text
MCP process A tools/load chỉ dùng project A context;
MCP process B tools/load chỉ dùng project B context;
không có process-global project override;
agent argument không đổi được binding.
```

Không dùng production project data để tạo isolation fixture nếu chưa có authorization.

## 8. Config merge và lifecycle regression

Bắt buộc test:

```text
existing unrelated MCP server preserved;
unmanaged `forgerust` collision rejected;
managed entry update idempotent;
malformed JSON/TOML giữ nguyên file gốc;
unwritable path không tạo partial file;
remove chỉ xóa ForgeRust entry;
disable làm client không spawn;
enable làm client có thể spawn;
```

Lifecycle:

```text
client spawn -> MCP process alive;
client exit -> stdin EOF;
MCP process exits within bounded timeout;
child tasks join;
no orphan process;
stdout không có diagnostic text;
stderr không làm hỏng JSON-RPC.
```

Không dùng `sleep` làm synchronization chính; dùng process wait, pipe close, barrier hoặc timeout có kiểm soát.

## 9. Code locations và implementation boundary

CLI parser hiện có `McpCommand`/`McpAdminCommand`. Mở rộng command theo module hiện tại, không đặt client config logic vào admin mutation service.

Tách service responsibilities:

```text
ProjectResolver       -> registered root/id validation
ClientConfigAdapter   -> Claude/Codex schema read/write
McpSettingsManager    -> merge/ownership/atomic write
ToolFilterPolicy      -> allow/deny validation
ClientDoctor          -> status/read-only diagnostics
```

Không để adapter:

```text
sửa database registry;
đổi server capability policy;
đọc skill content;
đọc arbitrary filesystem ngoài config path/project root đã được xác minh;
log token/path/secret.
```

## 10. Tests và validation

Tạo hoặc mở rộng targets tương đương:

```text
tests/mcp_cli_config.rs
tests/mcp_cli_config_merge.rs
tests/mcp_cli_config_scope.rs
tests/mcp_cli_client_spawn.rs
```

Chạy sau code changes:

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

Nếu không có actual Claude/Codex binary, report không được gọi full client smoke PASS.

## 11. Report Revision 2

Tạo:

```text
docs/mcp-tool/mcp-cli-config-r2-rp.md
```

Report phải tách:

```text
Claude schema/version/status;
Codex schema/version/status;
generated command/args;
project A/B isolation;
tool allow/deny SUPPORTED hoặc UNSUPPORTED;
config merge/ownership/rollback;
client spawn/initialize/tools/list/tools/call/EOF;
Claude actual smoke;
Codex actual smoke;
protocol harness;
fresh/inherited validation;
passed/failed/ignored/blocked/not-run;
working tree/HEAD;
remote exact-SHA CI.
```

Không copy `cargo check PASS` thành client compatibility PASS.

## 12. Acceptance Revision 2

Chỉ kết luận:

```text
MCP CLI config / Revision 2: PASS local
```

khi:

```text
Claude config schema đã xác minh hoặc UNSUPPORTED ghi rõ;
Codex config schema đã xác minh hoặc UNSUPPORTED ghi rõ;
project A/B command/args bind đúng;
allow/deny hoạt động thật hoặc UNSUPPORTED trung thực;
safe merge/ownership/atomic write PASS;
client subprocess lifecycle PASS nếu binary available;
initialize/tools/list/tools/call PASS qua configured client hoặc protocol fallback được tách rõ;
MCP stdio regression PASS;
full relevant regression PASS;
git diff --check PASS.
```

Nếu actual client spawn chưa chạy:

```text
MCP CLI config / Revision 2: PARTIAL local
```

Nếu binary không có trong environment, ghi:

```text
Claude client: NOT AVAILABLE / NOT RUN
Codex client: NOT AVAILABLE / NOT RUN
```

Không tạo revision tiếp theo chỉ để lặp lại thiếu binary. Chỉ mở revision mới khi có code/schema/adapter change hoặc client binary được cung cấp.
