# ForgeRust MCP CLI Tools — Revision 3
## Hướng dẫn nghiệm thu live project exposure, stdio enforcement và full regression

> Ngày: 2026-12-05
>
> Nguồn: `docs/mcp-tool/cli/tools/mcp-cli-tools-r2-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION / LIVE EXPOSURE VERIFICATION

## 1. Kết luận Revision 2

R2 đã triển khai persistence và CLI mutation qua `mcp_tool_policies`:

```text
mcp project tools list: PASS contract
mcp project tools add/remove: PASS contract và transaction path
add chỉ nhận registry tool enabled: PASS theo implementation report
add idempotent/remove scoped: PASS theo implementation report
MCP HTTP tools/list + tools/call policy boundary: PASS inherited/implementation
mcp_cli_tools_project_scope: PASS
MCP stdio/config targeted tests: PASS
```

Nhưng chưa đủ để nghiệm thu:

```text
Full project A/B live exposure: NOT RUN
Fresh live tools/list/tools/call sau R2 persistence change: NOT RUN
Full all-target regression sau R2: NOT RUN
Claude/Codex actual vendor smoke: NOT AVAILABLE / NOT RUN
```

Vì vậy:

```text
MCP CLI tool exposure / Revision 2: PARTIAL local
```

Không được gọi R2 là PASS chỉ vì policy row đã ghi thành công hoặc HTTP tests inherited đã PASS. Cần chứng minh đúng data path mà Agent CLI stdio sử dụng.

## 2. Mục tiêu Revision 3

R3 chỉ tập trung vào evidence và regression, không mở rộng thêm command nếu implementation hiện tại đủ:

1. Xác nhận migration/schema `mcp_tool_policies` được áp dụng trong disposable database.
2. Tạo hai registered projects A/B và hai tool exposure state khác nhau.
3. Chạy ForgeRust MCP **stdio** process thật cho A và B.
4. Xác nhận `tools/list` và `tools/call` đều enforce project exposure, không chỉ HTTP.
5. Xác nhận remove/disable/registry lifecycle không để stale tool lọt qua.
6. Chạy full all-target regression mới sau R2 changes.
7. Ghi rõ vendor smoke boundary; không biến subprocess harness thành Claude/Codex smoke.
8. Tạo `mcp-cli-tools-r3-rp.md`.

Không làm:

```text
không dùng HTTP evidence để thay stdio evidence;
không dùng inherited test thay fresh test sau policy change;
không gọi project exposure add thành global register/enable;
không cho agent tools/call mutate exposure hoặc registry;
không sửa global Claude/Codex settings;
không đưa token, database URL hoặc raw skill content vào report;
không đánh dấu ignored/blocked thành PASS;
không bỏ qua full regression failure.
```

## 3. Fresh disposable database và migration

Dùng disposable MariaDB lifecycle riêng, không dùng production/application schema.

Kiểm tra:

```text
migration `20261205000600_mcp_project_exposure` apply thành công;
mcp_tool_policies hỗ trợ scope project và project_id;
unique/project/tool/version constraint hoạt động;
foreign-key hoặc validation project/tool hoạt động;
policy rows commit atomically;
rollback khi validation/mutation failure;
fixture cleanup trong success và failure path;
không PoolTimedOut hoặc stale disposable process.
```

Không ghi credential hoặc full database URL vào report. Nếu fixture unavailable:

```text
Migration/live integration: BLOCKED
Full regression: không được gọi PASS nếu command còn failed
```

## 4. Project A/B live exposure matrix

Tạo hai registered temporary projects và dùng tool baseline đã tồn tại, không cần thêm arbitrary handler mới:

```text
Tool T = một tool registry enabled, ví dụ skills_discover
Project A: expose T
Project B: không expose T
```

Chạy các bước:

```bash
forgerust mcp project tools add \
  --project-id <A> \
  --name skills_discover \
  --version 1 \
  --yes

forgerust mcp project tools list --project-id <A> --json
forgerust mcp project tools list --project-id <B> --json
```

Expected:

```text
A list có T với exposed=true;
B list không có T;
add lần hai cho A idempotent;
remove A không thay đổi B;
project không tồn tại bị reject;
thiếu --yes/dry-run không mutate;
```

Nếu policy mặc định expose mọi enabled tool, phải document và test default đó nhất quán. Không vừa claim explicit exposure vừa để tool tự xuất hiện ở project chưa add.

## 5. ForgeRust stdio enforcement

Đây là evidence bắt buộc mới của R3. Khởi động hai process độc lập:

```text
MCP process A -> `mcp-server --project-id A`
MCP process B -> `mcp-server --project-id B`
```

Qua stdin/stdout JSON-RPC, xác nhận:

```text
initialize;
notifications/initialized;
tools/list;
tools/call skills_discover;
EOF -> bounded exit;
no orphan;
stdout protocol-only;
stderr diagnostics-only.
```

Expected matrix:

```text
A expose T:
  A tools/list có T;
  A tools/call T được server cho phép nếu capability/policy hợp lệ.

B không expose T:
  B tools/list không có T;
  B tools/call T bị reject với lỗi bounded (`tool_not_allowed` hoặc `tool_not_found`).

Registry disable T:
  A và B không call được T dù exposure row còn tồn tại.

Call argument chứa project khác:
  bị reject; không đổi binding của process.
```

Đặc biệt kiểm tra implementation không chỉ lọc HTTP route. `run_stdio` phải dùng cùng project exposure admission/policy trước `tools/list` và `tools/call`.

## 6. HTTP parity và refresh behavior

Sau stdio evidence, rerun HTTP parity để tránh regression:

```text
HTTP project A/B tools/list và tools/call cùng kết quả policy như stdio;
HTTP session không thể chọn project khác bằng request body;
registry disable có hiệu lực trên cả hai transport.
```

Chọn một refresh contract và test đúng contract đó:

```text
session mới thấy exposure change;
hoặc notifications/tools/list_changed được gửi và client refresh;
hoặc server yêu cầu restart session và status nói rõ.
```

Không claim live update nếu chỉ session mới nhận policy.

## 7. CLI mutation và authorization

Fresh tests phải kiểm tra:

```text
list không mutate;
add/remove yêu cầu project scope hợp lệ;
project owner không mutate project khác;
operator/global registry lifecycle không bị gọi ngầm bởi project add;
add disabled/unpublished tool bị reject;
remove exposure không disable global tool;
failed transaction không để partial row;
audit event có metadata bounded nếu contract yêu cầu;
```

Nếu command hiện chỉ có `--yes`, xác nhận confirmation behavior thực tế. `--dry-run` phải trả planned mutation nhưng không ghi row.

Agent MCP tools không được gọi các command này để tự cấp quyền. `tools/call` chỉ sử dụng snapshot/policy đã được server resolve.

## 8. Tests và validation

Tạo hoặc mở rộng các target tương ứng:

```text
tests/mcp_cli_tools_project_scope.rs
tests/mcp_cli_tools_lifecycle.rs
tests/mcp_cli_tools_agent_spawn.rs
tests/mcp_http_project_tools.rs
tests/mcp_stdio.rs
```

Coverage fresh tối thiểu:

```text
migration applies;
A/B list isolation;
add/remove/idempotency;
dry-run/confirmation/authorization;
registry lifecycle vs exposure;
stdio tools/list filtering;
stdio tools/call enforcement;
HTTP/stdio parity;
wrong project argument reject;
notifications/session refresh contract;
EOF/no orphan;
MariaDB fixture cleanup.
```

Chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_cli_tools_project_scope --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_lifecycle --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_agent_spawn --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_project_tools --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

Report phải ghi số fresh mới:

```text
passed;
failed;
ignored + reason;
blocked + dependency;
not-run;
fixture lifecycle;
HTTP vs stdio evidence;
Claude/Codex vendor evidence.
```

Không copy `236 passed, 0 failed, 2 ignored` nếu có code/schema/test thay đổi. Nếu full command còn failed, status không thể là PASS.

## 9. Vendor client boundary

R3 không bắt buộc phải claim Claude/Codex runtime nếu binary/headless mode không available:

```text
ForgeRust stdio subprocess exposure: PASS hoặc FAIL theo fresh test;
Claude actual client smoke: NOT AVAILABLE / NOT RUN nếu chưa chạy;
Codex actual client smoke: NOT AVAILABLE / NOT RUN hoặc UNSUPPORTED;
```

Nếu vendor smoke chạy được an toàn, cần chứng minh client thật đọc settings và nhận tool vừa expose. Không sửa global config. Nếu không chạy được, tách rõ vendor boundary khỏi PASS của ForgeRust stdio.

## 10. Report Revision 3

Tạo:

```text
docs/mcp-tool/cli/tools/mcp-cli-tools-r3-rp.md
```

Report phải gồm:

```text
R2 confirmation;
migration/schema evidence;
A/B exposure rows/list;
CLI add/remove fresh results;
stdio tools/list/tools/call fresh results;
HTTP parity;
registry lifecycle precedence;
refresh/session behavior;
authorization/audit;
EOF/no orphan;
full regression mới;
passed/failed/ignored/blocked/not-run;
Claude/Codex smoke boundary;
working tree/HEAD;
remote exact-SHA CI.
```

## 11. Acceptance Revision 3

Chỉ kết luận:

```text
MCP CLI tool exposure / Revision 3: PASS local
```

khi đồng thời:

```text
persistent exposure policy thật sự đọc/ghi được;
A/B isolation fresh PASS;
stdio tools/list lọc đúng project;
stdio tools/call enforce đúng project;
HTTP parity không regression;
registry disabled vẫn thắng exposure;
wrong project override bị reject;
EOF/no orphan PASS;
full relevant regression mới có 0 failed;
vendor smoke status trung thực;
git diff --check PASS.
```

Nếu policy persistence có nhưng stdio enforcement chưa chứng minh, hoặc full regression chưa chạy:

```text
MCP CLI tool exposure / Revision 3: PARTIAL local
```

Mục tiêu nghiệm thu không phải chỉ là command `add` trả success; mục tiêu là Agent CLI process thật sự nhận và gọi được tool đúng project policy.
