# ForgeRust MCP CLI Config — Revision 4
## Hướng dẫn xử lý full regression failure, client smoke boundary và nghiệm thu

> Ngày: 2026-12-05
>
> Nguồn: `docs/mcp-tool/mcp-cli-config-r3-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION / REGRESSION RECOVERY

## 1. Kết luận Revision 3

R3 đã xác minh được nhiều phần local:

```text
Claude `.mcp.json` schema: PASS
ForgeRust adapter/merge/scope: PASS
ForgeRust child EOF lifecycle: PASS
MCP stdio protocol harness: PASS
Codex project-local loading: NOT VERIFIED / NOT RUN
Claude actual client smoke: NOT RUN
Codex actual client smoke: NOT RUN
client-side tool filtering: NOT VERIFIED / UNSUPPORTED
```

Nhưng full regression sau R3 không đạt:

```text
224 passed, 12 failed, 2 ignored
```

Mười hai failure là `PoolTimedOut` ở MCP integration fixtures. Dù được ghi nhận là fixture startup failure chứ không phải assertion failure, chúng vẫn là test failures và không được bỏ qua.

Trạng thái bắt buộc:

```text
MCP CLI config / Revision 3: PARTIAL local
```

## 2. Mục tiêu Revision 4

R4 phải xử lý theo thứ tự:

1. Xác định nguyên nhân và sửa fixture/database pool timeout nếu thuộc code/test harness của R3.
2. Chạy lại các MCP integration targets bị fail và full all-target regression.
3. Giữ child EOF lifecycle và config adapter tests PASS.
4. Xác nhận Claude/Codex smoke status trung thực; không dùng protocol harness thay vendor-client smoke.
5. Xác định Codex project-local support bằng evidence thật hoặc ghi safe refusal.
6. Tạo `mcp-cli-config-r4-rp.md`.

Không làm trong R4:

```text
không đánh dấu 12 failures thành ignored;
không tăng timeout vô hạn hoặc giảm coverage để che fixture failure;
không dùng test database application đang chạy nếu gây data risk;
không sửa global Claude/Codex config;
không dùng HTTP/Streamable HTTP cho CLI feature;
không phát minh field allow/deny;
không claim vendor smoke PASS khi chưa chạy client thật.
```

## 3. Điều tra `PoolTimedOut`

### 3.1 Reproduce deterministic

Chạy các target fail riêng lẻ với test threads = 1 và database fixture rõ ràng:

```bash
cargo test --test <failed-target> --no-fail-fast -- --test-threads=1
```

Ghi lại redacted:

```text
fixture database URL có được cấp qua environment không;
MariaDB disposable server có đang listen không;
account có quyền/schema đúng không;
max_connections/pool_size/connection_timeout;
migration setup hoàn tất hay chưa;
fixture cleanup/drop bị giữ lock hay không;
previous test có rò connection/task không;
```

Không ghi database URL/password vào report.

### 3.2 Phân loại nguyên nhân

Phải phân biệt:

```text
environment unavailable -> BLOCKED/NOT RUN, có dependency cụ thể;
fixture bug/resource leak -> FIX code/test harness;
application regression -> FIX production code;
transient infrastructure issue -> rerun có kiểm soát và ghi evidence;
```

Không gọi test suite PASS nếu còn `failed`. Nếu môi trường không thể cung cấp fixture, report giữ `BLOCKED`, không sửa test để bỏ qua.

### 3.3 Fixture isolation

Dùng disposable MariaDB riêng cho test MCP CLI/config hoặc cơ chế pre-provisioned schema an toàn:

```text
không xóa application schema;
connection pool bounded;
cleanup sau mỗi test;
no leaked task/connection;
unique database/schema per run nếu cần;
```

Nếu code R3 không thay đổi production runtime, ưu tiên sửa test support/fixture isolation thay vì nới pool production vô lý.

## 4. Full regression acceptance

Sau khi xử lý timeout:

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

Report phải ghi rõ:

```text
passed;
failed;
ignored + reason;
blocked + dependency;
PoolTimedOut root cause/fix;
fresh vs inherited evidence;
working tree/HEAD;
remote exact-SHA CI.
```

Không copy `224 passed` cũ sau khi code/test fixture thay đổi. Full regression mới phải có `0 failed` để đạt acceptance.

## 5. Claude Code smoke boundary

R3 ghi Claude actual smoke `NOT RUN`. R4 phải chọn một kết quả có evidence:

### Nếu binary và headless/test mode available

Chạy trên temporary registered project:

```text
Claude đọc `.mcp.json`;
recognize `forgerust`;
spawn command + args;
initialize;
notifications/initialized;
tools/list;
tools/call skills_discover;
exit;
MCP child nhận EOF và exit bounded;
không orphan process.
```

Không dùng manual `forgerust mcp-server` foreground thay thế.

### Nếu không có safe client smoke

Ghi rõ:

```text
Claude actual client smoke: NOT AVAILABLE / NOT RUN
```

và tách với protocol/subprocess harness:

```text
ForgeRust protocol/child harness: PASS
Claude vendor client compatibility: NOT VERIFIED
```

## 6. Codex project-local support

R3 đã thấy `codex mcp add` ghi global config và chưa verify `.codex/config.toml`. R4 phải không suy đoán:

```text
Codex version có đọc `.codex/config.toml` project-local không;
entry section thực tế;
command/args thực tế;
trust/approval behavior;
per-tool filter support.
```

Kết quả hợp lệ:

```text
Codex project-local: PASS runtime
hoặc
Codex project-local: UNSUPPORTED by tested version
hoặc
Codex project-local: BLOCKED/NOT RUN vì environment/permission.
```

Nếu unsupported:

```text
không sửa global config tự động;
ForgeRust adapter safe refusal: PASS;
Codex client usage: NOT AVAILABLE for project-local mode.
```

Không gọi generated TOML parser PASS là Codex runtime PASS.

## 7. Tool allow/deny

R4 phải giữ behavior R3:

```text
Claude/Codex filtering chưa có schema evidence -> UNSUPPORTED;
CLI không ghi `allowedTools`, `deniedTools`, `tools.allow`, `tools.deny` giả;
server ToolRegistry/capability policy vẫn enforce;
client allow không bypass server deny;
```

Nếu có schema thật được xác minh, test actual behavior; nếu không, report:

```text
client-side tool filtering: UNSUPPORTED / NOT VERIFIED
```

Đây không phải lý do để thay đổi server policy hoặc mở admin mutation cho agent.

## 8. Project A/B và lifecycle

R4 phải rerun targeted tests:

```text
project A generated args -> A;
project B generated args -> B;
A/B settings không overwrite;
root/id mismatch reject;
client exit -> EOF;
MCP process bounded exit;
no orphan;
stdout protocol-only;
stderr diagnostics.
```

Dùng process wait/barrier/pipe close; không dùng sleep làm synchronization chính.

## 9. Report Revision 4

Tạo:

```text
docs/mcp-tool/mcp-cli-config-r4-rp.md
```

Report phải gồm:

```text
R3 confirmation;
PoolTimedOut root cause and fix or blocked dependency;
full regression mới;
Claude schema/actual smoke;
Codex project-local status;
tool filter status;
project A/B scope;
EOF/lifecycle;
fresh/inherited validation;
passed/failed/ignored/blocked/not-run;
working tree/HEAD;
remote exact-SHA CI.
```

Không dùng nhãn PASS cho target chỉ mới compile hoặc parser fixture nếu actual client chưa chạy.

## 10. Acceptance Revision 4

Chỉ kết luận:

```text
MCP CLI config / Revision 4: PASS local
```

khi đồng thời:

```text
PoolTimedOut failures đã được sửa và full all-target regression mới có 0 failed;
Claude smoke PASS hoặc NOT AVAILABLE/NOT RUN ghi trung thực;
Codex project-local PASS hoặc UNSUPPORTED/safe refusal rõ ràng;
config merge/scope/lifecycle PASS;
tool filtering SUPPORTED hoặc UNSUPPORTED không giả lập;
MCP stdio regression PASS;
git diff --check PASS.
```

Nếu môi trường MariaDB hoặc vendor client không khả dụng, phải tách hai trường hợp:

```text
local code/fixture tests chạy được, không còn failed -> có thể PASS local với dependency boundary rõ;
fixture test bị BLOCKED hoặc còn failure -> PARTIAL local, không gọi full regression PASS.
```

Nếu chỉ thiếu vendor binaries nhưng mọi local code/fixture tests PASS, có thể nghiệm thu local với boundary rõ:

```text
Vendor client smoke: NOT AVAILABLE / NOT RUN
```

Không tạo revision tiếp theo chỉ để lặp lại thiếu binary; chỉ mở revision mới khi có code/schema/adapter change hoặc client capability mới.
