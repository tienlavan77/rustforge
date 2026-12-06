# ForgeRust MCP CLI Config — Revision 3
## Hướng dẫn hoàn tất client evidence, project-local loading và full regression

> Ngày: 2026-12-05
>
> Nguồn: `docs/mcp-tool/mcp-cli-config-r2-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION / CLIENT VERIFICATION

## 1. Kết luận Revision 2

R2 đã xác minh phần ForgeRust adapter và stdio foundation:

```text
project-local adapter/merge: PASS targeted
project binding bằng --project-id: PASS targeted
mcp_stdio protocol/EOF: PASS — 3 tests
client tool filtering: UNSUPPORTED / NOT VERIFIED
```

Nhưng chưa đủ để kết luận client CLI dùng được:

```text
Claude actual spawn/initialize/tools/list/tools/call: NOT RUN
Codex actual spawn/initialize/tools/list/tools/call: NOT RUN
Codex project-local loading: NOT VERIFIED / NOT RUN
Project A/B actual client spawn isolation: NOT RUN
Full all-targets regression after R2: NOT RUN
```

Vì vậy:

```text
MCP CLI config / Revision 2: PARTIAL local
```

R3 phải giải quyết evidence này hoặc ghi blocker chính xác; không tiếp tục mở rộng adapter bằng giả định schema.

## 2. Mục tiêu Revision 3

Bắt buộc:

1. Xác nhận Claude Code project config được load và spawn ForgeRust MCP thật.
2. Xác nhận Codex CLI project-local config được load; nếu không hỗ trợ, ghi `UNSUPPORTED`/`NOT VERIFIED` và chọn fallback được client hỗ trợ.
3. Chạy actual client lifecycle smoke: `initialize`, `tools/list`, `tools/call`, exit/EOF.
4. Chạy project A/B client spawn isolation nếu cả client hỗ trợ project-local config.
5. Xác nhận tool allow/deny support hoặc giữ `UNSUPPORTED`, không tự phát minh field.
6. Chạy full regression sau R2 changes.
7. Tạo `docs/mcp-tool/mcp-cli-config-r3-rp.md`.

Không làm:

```text
không sửa global Claude/Codex config;
không dùng HTTP/Streamable HTTP cho CLI;
không thêm JWT cho stdio;
không dùng User-Agent/localhost làm authorization;
không biến protocol harness thành actual client evidence;
không claim Codex project-local PASS nếu `codex mcp add` chỉ ghi global config;
không tạo field allow/deny mà client không đọc.
```

## 3. Preflight và client availability

Ghi version/binary mà không ghi credential:

```bash
claude --version
codex --version
forgerust --version
```

Kiểm tra read-only:

```text
client binary tồn tại;
client có chế độ non-interactive/headless/test được document không;
project config path được client load;
config có trust/approval gate không;
ForgeRust binary path absolute và executable;
registered project fixture A/B sẵn sàng.
```

Nếu client không có hoặc không thể chạy headless:

```text
Claude actual smoke: NOT AVAILABLE / NOT RUN
Codex actual smoke: NOT AVAILABLE / NOT RUN
```

Không cài dependency, sửa global settings hoặc bypass login/trust chỉ để tạo PASS giả.

## 4. Claude Code actual smoke

Dùng temporary registered project fixture, không sửa project người dùng ngoài scope.

### 4.1 Install/config evidence

Tạo `.mcp.json` qua ForgeRust CLI hoặc adapter đã triển khai. Xác minh file có:

```text
mcpServers.forgerust;
type=stdio nếu Claude schema yêu cầu;
command absolute ForgeRust binary;
args mcp-server + --project-id A;
không literal `${PWD}`;
không token/env secret.
```

Nếu Claude CLI đã có command `claude mcp add -s project`, so sánh config được Claude tạo với config ForgeRust tạo. Không thay đổi global scope.

### 4.2 Lifecycle smoke

Chạy Claude theo test/headless mode chính thức nếu có:

```text
Claude đọc `.mcp.json`;
nhận ra server `forgerust`;
spawn đúng command/args;
MCP initialize;
notifications/initialized;
tools/list có skill tools;
tools/call skills_discover qua stdin/stdout;
client exit;
MCP child nhận EOF và thoát bounded;
không còn orphan process.
```

Nếu không thể điều khiển client headless, không dùng manual `forgerust mcp-server` làm thay thế; ghi `NOT RUN` và giữ phase `PARTIAL` cho actual client evidence.

## 5. Codex project-local evidence

R2 đã phát hiện `codex mcp add` ghi global config trong probe. R3 phải xác định sự thật:

```text
Codex CLI có đọc `.codex/config.toml` project-local không;
section name thực tế là gì;
stdio command/args syntax thực tế;
project trust/approval có chấp nhận không;
Codex có hỗ trợ per-project MCP settings không.
```

Kết quả được phân loại:

```text
SUPPORTED:
  Codex đọc project config và spawn entry thật;

NOT SUPPORTED:
  Codex version chỉ hỗ trợ global config;
  ForgeRust không ghi global config tự động;
  CLI phải báo rõ và không claim project-local Codex support;

BLOCKED:
  client có support nhưng environment/permission không cho test;

NOT VERIFIED:
  chưa đủ evidence.
```

Không biến global Codex config thành project-local evidence. Nếu fallback global được user yêu cầu trong revision riêng, phải có explicit scope/approval; không tự sửa global settings trong R3.

## 6. Project A/B isolation

Nếu Claude/Codex actual smoke available:

```text
fixture A registered với id A;
fixture B registered với id B;
install settings trong A -> args --project-id A;
install settings trong B -> args --project-id B;
start client A -> tools/call dùng A;
start client B -> tools/call dùng B;
A không overwrite settings B;
B không overwrite settings A;
client argument không đổi được project binding.
```

Nếu Codex project-local unsupported, vẫn test ForgeRust adapter A/B ở file level nhưng status phải là:

```text
Codex actual A/B client isolation: NOT APPLICABLE / NOT SUPPORTED
ForgeRust generated config isolation: PASS targeted
```

Không gọi generated TOML parse là Codex runtime isolation.

## 7. Tool allow/deny

R3 không được giả lập filtering:

```text
client schema/behavior supports allow/deny -> test actual effect;
client does not support -> UNSUPPORTED;
client schema unclear -> NOT VERIFIED.
```

Test server precedence independent of client:

```text
client allow + server enabled/policy allow -> call success candidate;
client allow + server disabled -> server rejects;
client allow + server policy deny -> server rejects;
manual tools/call bypass client -> server policy remains effective.
```

CLI command phải trả status rõ và không ghi arbitrary fields:

```text
client_tool_filter: SUPPORTED
client_tool_filter: UNSUPPORTED
client_tool_filter: NOT VERIFIED
```

## 8. Config safety and lifecycle regression

R3 phải giữ PASS các behavior R2:

```text
unrelated MCP entries preserved;
unmanaged `forgerust` collision rejected;
malformed config no partial write;
repeated install idempotent;
remove scoped to ForgeRust entry;
no global settings mutation;
EOF graceful;
stdout protocol-only;
stderr diagnostics;
no orphan process.
```

Nếu client process không thoát trong timeout:

```text
record failure;
inspect child/task lifecycle;
không kill production process;
không chuyển thành ignored.
```

## 9. Tests và validation

Tạo hoặc mở rộng targets:

```text
tests/mcp_cli_config.rs
tests/mcp_cli_config_merge.rs
tests/mcp_cli_config_scope.rs
tests/mcp_cli_client_spawn.rs
tests/mcp_cli_client_compat.rs
```

Chạy sau mọi code/config adapter change:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_cli_config --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_config_merge --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_config_scope --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_client_spawn --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_client_compat --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

Report phải tách:

```text
fresh tests;
inherited evidence;
passed;
failed;
ignored + reason;
blocked;
not run;
Claude/Codex availability;
working tree/HEAD;
remote exact-SHA CI.
```

## 10. Report Revision 3

Tạo:

```text
docs/mcp-tool/mcp-cli-config-r3-rp.md
```

Report phải có:

```text
Claude schema + actual spawn status;
Codex schema + project-local support status;
actual initialize/tools/list/tools/call;
EOF/child shutdown/no orphan;
project A/B client isolation;
tool filter SUPPORTED/UNSUPPORTED/NOT VERIFIED;
config merge/ownership;
full regression sau R3 changes;
passed/failed/ignored/blocked/not-run;
working tree/HEAD;
remote exact-SHA CI.
```

Không claim vendor client PASS từ protocol tests.

## 11. Acceptance Revision 3

Chỉ kết luận:

```text
MCP CLI config / Revision 3: PASS local
```

khi:

```text
Claude config schema và client loading PASS hoặc limitation được xác định;
Codex project-local config PASS hoặc UNSUPPORTED rõ ràng;
ít nhất protocol/stdin/stdout subprocess evidence PASS;
actual client smoke PASS nếu binary available;
project binding A/B PASS ở phạm vi được hỗ trợ;
tool filtering status trung thực;
config safety/lifecycle PASS;
full relevant regression PASS;
git diff --check PASS.
```

Nếu actual Claude/Codex smoke chưa chạy nhưng protocol/config tests PASS:

```text
MCP CLI config / Revision 3: PARTIAL local
```

Nếu Codex không hỗ trợ project-local settings, không coi đó là lỗi ForgeRust nếu adapter đã từ chối an toàn; ghi:

```text
Codex project-local MCP: NOT SUPPORTED by tested Codex version
ForgeRust Codex adapter: PASS safe refusal
```

Không tạo R4 chỉ để lặp lại việc client binary không có. Chỉ mở revision mới khi có code/schema/adapter change hoặc client capability thay đổi.
