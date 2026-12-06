# ForgeRust Skills Repair — Agent Test Guide
## Hướng dẫn agent chạy thử MCP CLI skill tools và ghi kết quả

> Ngày: 2026-12-06
>
> Scope: MCP CLI stdio runtime đang dùng thực tế.
>
> Không test HTTP/Streamable HTTP vì chưa tích hợp vào ForgeRust application server.

## 1. Mục tiêu

Agent phải chạy thử workflow thật:

```text
forgerust mcp-server --project-id <project>
  -> initialize
  -> tools/list
  -> skills_discover
  -> lấy evidence skill_id/checksum/revision
  -> skills_load trong cùng session
  -> kiểm tra content
  -> đóng stdin
  -> kiểm tra EOF/no-orphan
```

Agent không được chỉ đọc code rồi ghi PASS. Mọi kết luận phải dựa trên command/test đã chạy đến exit.

## 2. Quy tắc an toàn

Không được:

```text
xóa hoặc sửa skill/database rows để làm test pass;
đổi permission hệ thống;
restart/kill process không thuộc test;
ghi token, password, DATABASE_URL hoặc Authorization header vào report;
claim Claude/Codex vendor smoke khi chưa chạy client thật;
claim HTTP/Streamable HTTP integration;
đổi test thành ignored để che failure.
```

Có thể dùng database fixture hiện hữu hoặc application database chỉ cho read-only smoke. Nếu test mutation cần fixture riêng mà environment không có quyền, ghi `BLOCKED`, không bypass.

## 3. Chuẩn bị

Đứng tại repository root và kiểm tra:

```bash
git status --short
cargo fmt --check
cargo check --all-targets
```

Xác định project ID được phép test. Nếu dùng project 10, không ghi credential hoặc connection URL vào report:

```text
project_id = 10
```

Kiểm tra tool registry và exposure nếu command local được phép:

```bash
cargo run -- mcp tools list --json
cargo run -- mcp project tools list --project-id 10 --json
```

Expected:

```text
skills_discover enabled và exposed;
skills_load enabled và exposed;
skills_discover_and_load enabled và exposed nếu test tool này.
```

Nếu exposure chưa có và fixture cho phép mutation, dùng:

```bash
cargo run -- mcp project tools add --project-id 10 --name skills_discover --version 1 --yes
cargo run -- mcp project tools add --project-id 10 --name skills_load --version 1 --yes
cargo run -- mcp project tools add --project-id 10 --name skills_discover_and_load --version 1 --yes
```

Nếu mutation bị chặn, ghi rõ blocker.

## 4. Test automated bằng binary thật

Chạy các test runtime đã có:

```bash
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_agent_spawn --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_dynamic_stdio --no-fail-fast -- --test-threads=1
```

Chạy domain tests liên quan:

```bash
cargo test --test skill_search --no-fail-fast -- --test-threads=1
cargo test --test skill_load --no-fail-fast -- --test-threads=1
cargo test --test skills_agent --no-fail-fast -- --test-threads=1
cargo test --test skills_agent_workflow --no-fail-fast -- --test-threads=1
cargo test --test skill_source --no-fail-fast -- --test-threads=1
```

Agent phải chờ từng command kết thúc và ghi:

```text
command;
exit status;
passed;
failed;
ignored;
blocked/not run;
relevant assertion.
```

## 5. Manual stdio smoke

Nếu cần kiểm tra trực tiếp binary, gửi initialize và tools/list:

```bash
printf '%s\n' \
'{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"repair-smoke","version":"1"}}}' \
'{"jsonrpc":"2.0","method":"notifications/initialized","params":{}}' \
'{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}' \
| cargo run -- mcp-server --project-id 10
```

Expected:

```text
initialize response có serverInfo.name = forgerust;
tools/list có skills_discover;
tools/list có skills_load;
tools/list có skills_discover_and_load nếu tool đã enabled/exposed;
stdout chỉ chứa JSON-RPC response/notification hợp lệ.
```

## 6. Test discovery và load trong cùng session

Ưu tiên dùng tool kết hợp:

```bash
printf '%s\n' \
'{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"repair-smoke","version":"1"}}}' \
'{"jsonrpc":"2.0","method":"notifications/initialized","params":{}}' \
'{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"skills_discover_and_load","arguments":{"query":"Rust","language":"rust","limit":5,"include_references":true,"reference_limit":5}}}' \
| cargo run -- mcp-server --project-id 10
```

Expected successful result:

```text
JSON-RPC error không xuất hiện;
structuredContent có skill_id > 0;
scope là global hoặc project;
content không rỗng;
content_checksum có giá trị;
references bounded;
không lộ absolute source path.
```

Nếu tool kết hợp không được expose, chạy `skills_discover` trước. Lấy từ result đầu tiên:

```text
skill_id
scope
content_checksum
source_revision
```

Sau đó gửi `skills_load` trong cùng process/session với các evidence đó. Không tự đoán hoặc hardcode checksum.

## 7. Acceptance assertions

Discovery PASS chỉ khi:

```text
query Rust trả được result phù hợp nếu catalog có global Rust skill;
metadata language thiếu không tự làm mất result khi content/name phù hợp;
global đứng trước project;
project khác không xuất hiện;
result có skill_id/checksum/revision evidence.
```

Load PASS chỉ khi:

```text
load dùng skill_id từ discovery cùng session;
content trả về và checksum verify;
revision đúng;
checksum sai bị reject;
revision sai bị reject;
references bounded;
project skill không đọc ngoài FileService root.
```

Process PASS chỉ khi:

```text
stdin đóng làm process kết thúc bounded;
không orphan child;
stdout không có diagnostic text ngoài protocol.
```

## 8. Live MCP client policy

Không cần reinstall settings hoặc restart Claude/Codex sau mỗi lần test tool.

Nếu có session đang chạy:

```text
gọi skills_discover trong session hiện tại;
lấy evidence;
gọi skills_load cùng session;
ghi live-session result riêng.
```

Chỉ fresh-spawn/restart khi kiểm tra:

```text
startup project binding;
registry projection;
EOF/no-orphan;
đổi project context.
```

Nếu không có giao diện live-session, ghi:

```text
live MCP session discovery: NOT AVAILABLE
live MCP session load: NOT AVAILABLE
```

Không coi đó là failure của fresh stdio test.

## 9. Cập nhật report

Sau khi chạy xong, cập nhật trực tiếp:

```text
docs/skills/repair-phase/report.md
```

Ghi thêm section `Agent test run` với mẫu:

```text
Date: 2026-12-06
Project scope: project 10
Transport: MCP CLI stdio

Automated:
  mcp_stdio: PASS/FAIL/BLOCKED, counts
  mcp_cli_tools_agent_spawn: PASS/FAIL/BLOCKED, counts
  mcp_cli_tools_dynamic_stdio: PASS/FAIL/BLOCKED, counts
  skill_search: PASS/FAIL/BLOCKED, counts
  skill_load: PASS/FAIL/BLOCKED, counts
  skills_agent: PASS/FAIL/BLOCKED, counts
  skills_agent_workflow: PASS/FAIL/BLOCKED, counts
  skill_source: PASS/FAIL/BLOCKED, counts

Manual:
  initialize/tools-list: PASS/FAIL/NOT RUN
  skills_discover: PASS/FAIL/NOT RUN
  skills_load: PASS/FAIL/NOT RUN
  EOF/no-orphan: PASS/FAIL/NOT RUN

Live session:
  discovery: PASS/NOT AVAILABLE
  load: PASS/NOT AVAILABLE

Overall:
  PASS bounded / PARTIAL / BLOCKED / NOT VERIFIED
```

Không ghi `PASS` nếu command chưa exit, có failure, hoặc chỉ có inherited evidence. Không ghi credential, token, database URL hoặc raw sensitive content vào report.

## 10. Kết quả cần báo về

Agent phải trả lời ngắn gọn sau khi hoàn tất:

```text
Files changed:
Commands run:
Fresh counts:
Discovery result:
Load result:
Global-first result:
Project isolation result:
EOF/no-orphan result:
Live session status:
Blockers:
Final bounded status:
```
