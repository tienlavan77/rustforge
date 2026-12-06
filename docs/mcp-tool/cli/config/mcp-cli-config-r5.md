# ForgeRust MCP CLI Config — Revision 5
## Hướng dẫn khôi phục MariaDB fixture, xác minh client thật và nghiệm thu

> Ngày: 2026-12-05
>
> Nguồn: `docs/mcp-tool/mcp-cli-config-r4-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION / FIXTURE RECOVERY AND CLIENT VERIFICATION

## 1. Kết luận Revision 4

R4 giữ đúng architecture và không giả nhận vendor compatibility:

```text
Claude `.mcp.json` schema/fixture: PASS
ForgeRust adapter/merge/scope: PASS
ForgeRust subprocess initialize/list/call/EOF: PASS
Claude actual client spawn/call: NOT RUN
Codex project-local loading: NOT VERIFIED / NOT RUN
Codex actual client spawn/call: NOT RUN
client-side tool filtering: UNSUPPORTED / NOT VERIFIED
Project A/B vendor-client isolation: NOT RUN
```

Tuy nhiên full regression vẫn thất bại:

```text
224 passed, 12 failed, 2 ignored
```

Mười hai failure tiếp tục xảy ra ở `tests/support/mcp_http.rs` khi disposable MariaDB fixture khởi tạo pool. MariaDB đã từng báo ready nhưng disposable process không ổn định và pool vẫn timeout. Vì vậy R4 không được chấp nhận là PASS.

```text
MCP CLI config / Revision 4: PARTIAL local
```

## 2. Mục tiêu Revision 5

R5 phải tập trung vào hai blocker có evidence, không mở rộng transport:

1. Khôi phục hoặc cô lập đúng MariaDB disposable fixture.
2. Chạy lại các MCP integration targets và full regression với kết quả không còn `failed`, hoặc ghi blocker môi trường một cách có thể tái hiện.
3. Nếu có môi trường an toàn, chạy actual Claude lifecycle smoke.
4. Xác định Codex project-local support; nếu version hiện tại không hỗ trợ, hoàn tất safe refusal thay vì ghi global config.
5. Giữ tool filtering ở `UNSUPPORTED`/`NOT VERIFIED` nếu chưa có schema và behavior evidence.
6. Tạo `docs/mcp-tool/mcp-cli-config-r5-rp.md` với status trung thực.

Không làm:

```text
không tăng timeout vô hạn;
không đánh dấu failure thành ignored;
không bỏ qua MCP integration targets;
không dùng application database hoặc production data làm fixture;
không restart/kill process ngoài disposable fixture được tạo riêng cho test;
không sửa global Claude/Codex settings;
không dùng HTTP/Streamable HTTP cho Claude/Codex CLI;
không phát minh allow/deny fields;
không claim actual vendor smoke từ compatibility/parser tests.
```

## 3. MariaDB disposable fixture recovery

### 3.1 Reproduce and capture lifecycle

Chạy từng target đã fail với một fixture riêng, test threads = 1:

```bash
cargo test --test mcp_admin_tools --no-fail-fast -- --test-threads=1
```

Sau đó chạy từng MCP integration target còn lại được liệt kê trong output. Với mỗi target, ghi redacted:

```text
fixture process được start bằng cơ chế nào;
process có còn sống sau `ready for connections` không;
port/socket có listen ổn định đến hết test không;
connection attempt có tới đúng disposable instance không;
pool timeout xảy ra ở connect, migration hay query;
fixture teardown có chạy khi setup thất bại không;
previous test có để lại process, task, lock hoặc connection không.
```

Không ghi URL, password, token, full command chứa secret hoặc raw database credentials vào report.

### 3.2 Sửa đúng tầng

Phân loại trước khi sửa:

```text
MariaDB binary/container unavailable -> BLOCKED;
disposable process exits unexpectedly -> FIX fixture lifecycle;
wrong readiness check -> FIX readiness probe;
wrong host/port or stale process -> FIX isolated allocation/cleanup;
pool exhausted by fixture leak -> FIX teardown/connection ownership;
application query/assertion failure -> FIX production code only if reproduced after fixture is healthy.
```

Không đổi pool production chỉ để làm test pass. Không dùng fixed shared port nếu parallel/previous run có thể chiếm port; ưu tiên ephemeral/unique disposable allocation và readiness probe thực sự kiểm tra khả năng accept connection.

### 3.3 Isolation and cleanup requirements

Fixture phải bảo đảm:

```text
instance/database riêng cho test run;
không đụng application schema;
readiness chỉ hoàn tất sau khi connection và migration setup thành công;
connection pool bounded;
cleanup trong success và failure path;
child process được wait và exit;
không leaked task/connection;
không để stale disposable server ảnh hưởng run kế tiếp.
```

Nếu môi trường không cung cấp MariaDB disposable ổn định, giữ status `BLOCKED` với dependency cụ thể. Không gọi full regression PASS khi command trả failed vì fixture.

## 4. Regression evidence bắt buộc

Sau fixture fix hoặc sau khi xác nhận blocker môi trường:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_cli_config --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_config_merge --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_config_scope --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_client_spawn --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_client_compat --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --test mcp_admin_tools --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

Report R5 phải tách:

```text
fresh tests của R5;
inherited evidence từ R3/R4;
passed/failed/ignored/blocked/not-run;
fixture root cause và thay đổi;
full regression exit status và summary mới;
client smoke status;
working tree/HEAD;
remote exact-SHA CI nếu có.
```

Nếu còn `failed`, status tối đa là:

```text
MCP CLI config / Revision 5: PARTIAL local
```

## 5. Claude Code actual smoke

Chỉ chạy nếu có test/headless mode chính thức và fixture project tạm an toàn. Không sửa project user hoặc global settings.

Evidence cần có:

```text
ForgeRust tạo `.mcp.json` project-local;
Claude nhận entry `forgerust`;
client spawn đúng executable và args `mcp-server --project-id <fixture-id>`;
initialize;
notifications/initialized;
tools/list;
tools/call một tool read-only phù hợp;
client exit đóng stdin;
child nhận EOF và exit bounded;
không orphan process;
stdout chỉ chứa MCP protocol.
```

Nếu không điều khiển được Claude headless hoặc cần login/trust tương tác:

```text
Claude actual client smoke: NOT AVAILABLE / NOT RUN
Claude vendor compatibility: NOT VERIFIED
ForgeRust subprocess/protocol harness: PASS
```

Không dùng chạy thủ công `forgerust mcp-server` thay cho Claude smoke.

## 6. Codex project-local status

R5 phải chốt một trong ba kết quả, dựa trên evidence của Codex `0.174.0` hoặc version ghi trong report:

```text
PASS runtime:
  Codex thật sự đọc `.codex/config.toml`, spawn server và hoàn tất lifecycle;

UNSUPPORTED:
  tested Codex version chỉ đọc global MCP config hoặc bỏ qua project-local file;
  ForgeRust safe refusal PASS và không ghi global config;

BLOCKED/NOT VERIFIED:
  có khả năng support nhưng environment, permission hoặc trust gate chưa cho test.
```

Parser/TOML generation chỉ chứng minh file hợp lệ, không chứng minh Codex load file. Nếu unsupported, không tạo fallback global tự động trong R5.

## 7. Tool filtering và project isolation

Giữ nguyên boundary R4:

```text
không có schema/behavior evidence -> client-side tool filtering: UNSUPPORTED hoặc NOT VERIFIED;
không ghi `allowedTools`, `deniedTools`, `tools.allow`, `tools.deny` giả;
server ToolRegistry/capability/status/project policy là enforcement boundary;
client config không mutate persistent registry/admin policy.
```

Rerun hoặc giữ evidence cho adapter-level isolation:

```text
project A args bind A;
project B args bind B;
A/B config không overwrite;
unregistered root và root/id mismatch bị reject;
agent arguments không đổi được bound project;
EOF graceful và no orphan.
```

Nếu Claude actual smoke chạy được, test A/B bằng hai project tạm. Nếu Codex unsupported, ghi:

```text
Codex actual A/B isolation: NOT APPLICABLE / NOT SUPPORTED
ForgeRust generated-config isolation: PASS targeted
```

## 8. Report Revision 5

Tạo:

```text
docs/mcp-tool/mcp-cli-config-r5-rp.md
```

Report phải có:

```text
R4 confirmation;
MariaDB fixture reproduction và root cause/fix hoặc BLOCKED dependency;
full regression mới với số passed/failed/ignored;
Claude schema và actual smoke;
Codex project-local status;
tool filtering status;
project A/B isolation scope;
EOF/lifecycle/no-orphan evidence;
fresh/inherited/blocked/not-run classification;
working tree/HEAD;
remote exact-SHA CI.
```

Không đưa credential, database URL, token, Authorization header, private key, skill content hoặc raw sensitive path vào report.

## 9. Acceptance Revision 5

Chỉ kết luận:

```text
MCP CLI config / Revision 5: PASS local
```

khi:

```text
fixture MariaDB đã healthy và full all-target regression mới có 0 failed;
hoặc mọi test liên quan chạy được đều 0 failed và blocker còn lại được phân loại BLOCKED, không bị che;
config/merge/scope/lifecycle/stdio targeted tests PASS;
Claude smoke PASS hoặc NOT AVAILABLE/NOT RUN ghi rõ;
Codex project-local PASS hoặc UNSUPPORTED/safe refusal rõ ràng;
tool filtering status trung thực;
git diff --check PASS.
```

Nếu fixture vẫn timeout, vẫn có failed test, hoặc client capability chưa thể xác định:

```text
MCP CLI config / Revision 5: PARTIAL local
```

Không mở revision mới chỉ để lặp lại thiếu vendor binary. Chỉ mở revision mới nếu có code/fixture/schema/adapter change, hoặc có client capability/environment evidence mới cần xử lý.
