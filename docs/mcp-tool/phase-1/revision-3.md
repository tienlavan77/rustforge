# ForgeRust MCP Tool — Phase 1 / Revision 3
## Hướng dẫn release verification và hardening cuối Phase 1 sau Revision 2

> Ngày: 2026-12-04
>
> Nguồn: `docs/mcp-tool/phase-1/revision-2-rp.md`, `docs/mcp-tool/phase-1/plan.md`.
>
> Trạng thái R2: PASS local; remote exact-SHA CI: NOT RUN.
> Trạng thái R3: READY FOR FINAL LOCAL ACCEPTANCE AND RELEASE VERIFICATION.

## 1. Kết luận Revision 2

R2 đã có evidence production binary thật:

```text
mcp_stdio integration target;
JSON-RPC stdin/stdout;
64 KiB frame bound;
malformed/unknown/invalid request handling;
registered project root and explicit project-id resolution;
global-only policy;
project A/B isolation;
global real-file load;
project FileService load;
discovery -> load binding;
checksum/revision/source drift guards;
content/reference limits;
symlink escape;
full local suite PASS.
```

Current status:

```text
MCP Phase 1 Revision 2: PASS local
Remote exact-SHA CI: NOT RUN
```

R3 không mở HTTP/SDK hoặc dynamic registry. R3 chỉ cần xác nhận release readiness của stdio MCP Phase 1, kiểm tra các điểm dễ sai còn lại và chuẩn bị handoff cho MCP Phase 2.

## 2. Mục tiêu R3

Codex phải **chạy verification và sửa code nếu phát hiện gap**, không chỉ viết report:

```text
xác nhận exact CLI command hoạt động ngoài test harness;
xác nhận MCP stdio có thể dùng từ Agent CLI;
xác nhận global/project skill workflow qua session thật;
xác nhận protocol stdout/stderr không lẫn;
xác nhận session/process isolation;
xác nhận no-context policy không mở rộng quyền;
xác nhận static tool list/schema ổn định;
xác nhận full local regression;
đối chiếu exact implementation SHA;
chạy remote exact-SHA CI nếu đã được authorize;
```

Nếu mọi coverage đã đủ, không thêm code vô ích; chạy smoke/release checks và ghi evidence cụ thể.

## 3. Release smoke với binary thật

Dùng fixture database/project/global root đã được tạo an toàn. Không dùng project production hoặc global root thật để mutate.

### 3.1 Project-bound session

```bash
cd <registered-project-A>
forgerust mcp-server --project-root "$PWD"
```

Gửi protocol sequence:

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}
{"jsonrpc":"2.0","method":"notifications/initialized","params":{}}
{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"skills_discover","arguments":{"query":"Rust coding","language":"rust","task":"coding","limit":5}}}
```

Assert:

```text
initialize thành công;
tools/list có skills_discover, skills_load, skills_discover_and_load;
project_context.project_id = A;
search chỉ có global + A;
không có project B;
stdout parse được từng JSON-RPC frame;
stderr không chứa secret hoặc toàn bộ skill content.
```

Nếu `forgerust` binary cần database URL/config riêng, dùng config test/release được document; không sửa database production.

### 3.2 Explicit ID ngoài cwd

```bash
cd /tmp
forgerust mcp-server --project-id <A>
```

Assert session bind A, không bind `/tmp`, và request không thể truyền `project_id = B` để override.

### 3.3 Global-only

```bash
cd <unregistered-temporary-directory>
forgerust mcp-server
```

Theo R2 policy, assert:

```text
session khởi tạo global-only;
skill discovery chỉ trả project_id IS NULL;
project-specific skill không xuất hiện;
```

Nếu product thay đổi policy thành reject unregistered cwd, cập nhật CLI help/test/report đồng bộ; không để behavior khác nhau giữa code và report.

## 4. Agent CLI compatibility

MCP Phase 1 phục vụ Agent CLI qua stdio. Xác nhận cấu hình client thực tế hoặc fixture tương đương:

```json
{
  "mcpServers": {
    "forgerust-skills": {
      "command": "forgerust",
      "args": ["mcp-server", "--project-root", "<project-root>"]
    }
  }
}
```

Kiểm tra:

```text
client khởi động process;
initialize handshake pass;
tools/list được client nhận;
skills_discover_and_load gọi được;
server không in banner vào stdout;
EOF/termination không làm client treo;
project context giữ nguyên suốt session.
```

Nếu không có Agent CLI cụ thể trong repository, dùng JSON-RPC stdio harness và ghi rõ:

```text
MCP protocol compatibility: PASS local harness
Vendor Agent CLI compatibility: NOT AVAILABLE/NOT RUN
```

Không claim vendor integration PASS từ protocol unit test.

## 5. Session isolation và process safety

Bổ sung/chạy test:

```text
hai process stdio A/B đồng thời;
A discover/load global + A;
B discover/load global + B;
A không thấy B;
B không thấy A;
context không dùng process-global mutable project ID;
request nối tiếp không làm đổi session context;
process lỗi một session không làm lộ context session khác;
```

Nếu một MCP process chỉ hỗ trợ một stdio session, ghi rõ lifecycle:

```text
one process = one bound session/project;
multiple projects = multiple processes;
```

Không cố nhồi nhiều project vào một stdio session.

## 6. Tool schema và compatibility freeze

Chụp/kiểm tra `tools/list` schema của Phase 1:

```text
skills_discover
skills_load
skills_discover_and_load
```

Assert:

```text
name ổn định;
required fields đúng;
additionalProperties policy đúng;
limit/content/reference bounds có trong schema hoặc server enforcement;
project_id không phải caller-controlled field;
description hướng dẫn discover/load trước khi code;
```

Ghi schema hash/version trong report nếu codebase có hỗ trợ. Không đổi breaking schema trong R3; breaking changes dành cho phase/tool version sau.

## 7. Negative/security release matrix

Chạy qua binary/MCP boundary:

```text
malformed JSON -> JSON-RPC parse error, không panic;
unknown method -> method-not-found;
unknown tool -> tool-not-found;
wrong argument type -> invalid_request;
frame > 64 KiB -> bounded error/connection policy rõ;
absolute/traversal path -> reject;
symlink escape -> reject;
source missing -> stale/not-found;
checksum drift -> checksum mismatch;
revision drift -> revision mismatch;
project override -> reject;
secret/path/SQL không leak response/stderr;
external URL không fetch;
```

Không đánh dấu PASS nếu chỉ đọc implementation mà chưa có test hoặc command evidence.

## 8. Regression và known limitations

Chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_stdio -- --test-threads=1 --nocapture
cargo test --test skill_load --test skill_source --test skills_agent_workflow --test skills_agent --test skills_cli --test skill_search --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Report phải tách:

```text
passed
failed
ignored
blocked
```

Giữ nguyên ignored tests có điều kiện môi trường; không xóa để làm xanh giả. Ghi rõ các limitation:

```text
remote CI nếu chưa chạy;
filesystem atomic snapshot chưa có;
HTTP/SDK chưa triển khai;
dynamic registry chưa triển khai;
vendor Agent CLI chưa có/không chạy;
```

Không biến limitation đã biết thành lỗi của Phase 1 nếu nằm ngoài scope, nhưng phải ghi rõ để Phase 2/3 tiếp nhận.

## 9. Exact-SHA remote verification

Chỉ commit/push/trigger remote khi người dùng hoặc repository workflow đã authorize.

Khi được authorize:

```text
xác định commit SHA chứa toàn bộ MCP Phase 1 implementation/tests;
đảm bảo working tree chỉ có thay đổi intended;
chạy required CI workflow trên exact SHA;
đối chiếu workflow SHA == implementation SHA;
kiểm tra required jobs success;
ghi workflow/job ID trong report.
```

Không dùng:

```text
branch name;
parent SHA;
R1/R2 local report;
workflow chạy trước khi code R2;
```

để claim remote acceptance.

Nếu chưa chạy:

```text
Remote exact-SHA CI: NOT RUN
Release acceptance: local only
```

## 10. Handoff sang phase kế tiếp

Sau khi R3 pass local, Phase 1 có thể handoff:

```text
MCP Phase 2 — Dynamic Tool Registry và tool lifecycle
```

Phase 2 sẽ xử lý:

```text
ToolRegistry revision;
register/publish/enable/disable/drain/remove;
tool snapshot;
tools/list_changed;
client capability detection;
admin lifecycle CLI.
```

Không triển khai các phần trên trong R3.

## 11. Deliverable

Tạo report:

```text
docs/mcp-tool/phase-1/revision-3-rp.md
```

Report phải có:

```text
exact commit/working-tree state;
release smoke commands;
project-bound/global-only/explicit-ID evidence;
Agent CLI compatibility evidence hoặc NOT AVAILABLE;
session isolation;
tools/list schema evidence;
negative/security matrix;
full local validation;
ignored/blocked tests;
known limitations;
remote exact SHA/workflow hoặc NOT RUN;
Phase 1 final acceptance.
```

## 12. Acceptance R3

MCP Phase 1 / Revision 3 PASS local khi:

```text
binary stdio release smoke pass;
project root/explicit ID/no-context policy nhất quán;
Agent CLI protocol compatibility pass hoặc được ghi rõ NOT AVAILABLE;
project A/B isolation pass;
global/project loader binding pass;
static tool schema ổn định;
negative/error/security matrix pass;
full relevant local regression pass;
report có command/result cụ thể.
```

Final status nếu chưa có remote:

```text
MCP Phase 1: PASS local
Remote exact-SHA: NOT RUN
MCP Phase 2 dynamic registry: DEFERRED
MCP Phase 3 HTTP/SDK: DEFERRED
```

Nếu production binary smoke chưa chạy được:

```text
MCP unit/integration tests: PASS
MCP release smoke: PARTIAL/BLOCKED
MCP Phase 1 / Revision 3: PARTIAL
```
