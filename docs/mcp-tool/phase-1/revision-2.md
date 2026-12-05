# ForgeRust MCP Tool — Phase 1 / Revision 2
## Hướng dẫn hardening và nghiệm thu MCP stdio sau Revision 1

> Ngày: 2026-12-04
>
> Nguồn: `docs/mcp-tool/phase-1/revision-1-rp.md`, `docs/mcp-tool/phase-1/plan.md`.
>
> Trạng thái R1: PASS local; remote exact-SHA CI: NOT RUN.
> Trạng thái R2: READY FOR IMPLEMENTATION AND ACCEPTANCE HARDENING.

## 1. Kết luận Revision 1

R1 đã triển khai:

```text
MCP JSON-RPC stdio server;
forgerust mcp-server;
--project-root/--project-id;
McpSessionContext bất biến;
initialize/initialized/ping/tools/list/tools/call;
skills_discover;
skills_load;
skills_discover_and_load;
global/project loader boundary;
checksum/revision/status/scope/content/reference guards;
bounded response;
```

Evidence hiện có:

```text
cargo fmt: PASS
cargo check --all-targets: PASS
MCP server unit tests: PASS
skill_search: PASS
skills_agent_workflow: PASS
skills_cli: PASS
skill_load: PASS
skill_source: PASS
cargo test --all-targets: PASS
Remote exact-SHA CI: NOT RUN
```

## 2. Khoảng trống cần đóng

R1 chưa chứng minh đầy đủ bằng production-binary/integration path:

```text
mcp-server process thật nhận JSON-RPC qua stdin và trả response qua stdout;
project root auto-resolution trên registered project thật;
--project-id ngoài cwd bind đúng project;
global-only no-context behavior có contract rõ;
project A search/load không thấy project B qua MCP boundary;
global skill load thật qua configured root từ MCP;
project skill load thật qua FileService(project A) từ MCP;
skills_discover -> skills_load identity binding;
malformed/unknown JSON-RPC không làm process panic hoặc leak log vào stdout;
full MCP integration test target;
```

R2 phải **code/test nếu coverage còn thiếu**, không chỉ đọc report và ghi PASS.

## 3. Quyết định cần chốt: no-context mode

R1 ghi:

```text
không truyền context -> thử resolve current project;
nếu không resolve được -> cho phép global-only session.
```

R2 phải chốt behavior rõ và test đúng một policy. Khuyến nghị:

```text
forgerust mcp-server từ registered project root
  -> bind project_id chính xác;

forgerust mcp-server --project-root <registered-root>
  -> bind project_id chính xác;

forgerust mcp-server --project-id N
  -> bind project N sau validation;

forgerust mcp-server từ unregistered cwd không có explicit context
  -> global-only chỉ khi caller/server policy cho phép và report rõ;
  -> không được ngầm coi là unrestricted all-project.
```

Nếu security policy yêu cầu MCP luôn project-bound:

```text
unregistered cwd + no explicit context -> reject;
```

Chọn behavior theo product contract hiện tại, ghi vào CLI help, test và report. Không để fallback global-only là behavior ngầm định.

## 4. Production CLI integration test

Tạo test gọi binary `CARGO_BIN_EXE_forgerust` hoặc harness tương đương, không chỉ gọi module function.

### 4.1 Bootstrap

Gửi JSON-RPC lines qua stdin:

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}
{"jsonrpc":"2.0","method":"notifications/initialized","params":{}}
{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}
{"jsonrpc":"2.0","id":3,"method":"ping","params":{}}
```

Assert:

```text
process khởi động thành công;
stdout chỉ chứa JSON-RPC response/notification hợp lệ;
không có banner/log/debug text trong stdout;
initialize trả server capabilities/tool capability đúng contract;
tools/list có đúng ba static tools;
ping trả success;
process không panic.
```

Diagnostics stderr có thể tồn tại nhưng không được chứa secret/content đầy đủ.

### 4.2 Project root resolution

Tạo fixture project đã registered:

```text
project A root
project A/.agents/skills/project-a/SKILL.md
```

Chạy:

```bash
forgerust mcp-server --project-root <project-A-root>
```

hoặc chạy process với cwd là project A nếu contract hỗ trợ.

Gọi `skills_discover` và assert:

```text
project_context.project_id = A;
project-specific result A xuất hiện;
global result xuất hiện nếu catalog có;
project B không xuất hiện.
```

### 4.3 Explicit project ID

Chạy từ cwd ngoài project A:

```bash
forgerust mcp-server --project-id A
```

Assert session bind A, không bind cwd và không cho tool request đổi sang B.

### 4.4 Unknown/ambiguous context

Assert:

```text
unknown --project-id -> process/initialization error rõ;
unknown --project-root -> error rõ;
ambiguous canonical root -> yêu cầu --project-id;
metadata ID mismatch -> reject;
```

Không chạy tiếp tools/list như một session project hợp lệ sau lỗi context.

## 5. MCP skill workflow integration

Gọi tools qua JSON-RPC `tools/call`, không gọi private function.

### 5.1 `skills_discover`

Input:

```json
{
  "name": "skills_discover",
  "arguments": {
    "query": "Rust CLI",
    "language": "rust",
    "task": "coding",
    "limit": 8
  }
}
```

Assert:

```text
result có metadata skill_id/scope/project_id/checksum/source_revision;
project A chỉ nhận global + A;
ordering deterministic;
limit server-side;
không trả full content hoặc absolute source root.
```

### 5.2 `skills_load` global

Tạo configured global root:

```text
<global-root>/forgerust-coder/SKILL.md
<global-root>/forgerust-coder/references/invariants.md
```

Catalog row:

```text
project_id = NULL;
source_scope = global;
relative source_path;
active;
checksum/revision đúng.
```

Gọi `skills_load` bằng identity từ discovery. Assert:

```text
content là file global thật;
references đúng global directory;
project_id output = null;
checksum/revision khớp;
GlobalSkillSourceLoader được dùng;
FileService(project A) không được dùng để đọc global.
```

### 5.3 `skills_load` project

Tạo project A/B fixture và catalog row riêng. Gọi từ session A. Assert:

```text
project A result load qua FileService(A);
project_id output = A;
project B skill không được load;
source_scope không bị input override;
```

## 6. Search -> load binding

R1 đã có guard, R2 phải chứng minh qua MCP call sequence:

```text
1. gọi skills_discover;
2. giữ skill_id/scope/checksum/revision result;
3. gọi skills_load bằng identity hợp lệ;
4. nhận SkillDocument.
```

Negative cases:

```text
skill_id không thuộc result/context -> reject;
scope global/project giả -> reject;
project_id khác trusted session -> reject;
expected_checksum giả -> SkillChecksumMismatch;
expected_revision cũ -> SkillRevisionMismatch;
status stale/deleted/invalid -> reject;
valid locator nhưng source missing -> typed stale/not-found;
DB projection cũ không che valid locator failure.
```

Không convert các lỗi trên thành empty search result hoặc `no_matching_skill`.

## 7. JSON-RPC và process hardening

Bổ sung integration tests:

```text
malformed JSON -> parse error, process không panic;
unknown method -> method-not-found;
unknown tool -> tool-not-found;
missing required argument -> invalid_request;
wrong JSON type -> invalid_request;
extra/untrusted root field -> reject/ignore theo schema, không đọc path;
large query/content/reference -> bounded error;
EOF -> graceful shutdown;
multiple sequential requests -> session context không đổi;
concurrent tool tasks nếu hỗ trợ -> context không bị cross-talk.
```

Protocol rules:

```text
stdout chỉ JSON-RPC;
stderr cho diagnostics;
không serialize database error/host absolute path/secret;
MCP response không trả raw FileService handle hoặc internal path.
```

## 8. Tool descriptions cho agent

R2 phải kiểm tra `tools/list` output có description đủ để agent dùng đúng:

```text
Before coding/review/refactoring, call skills_discover_and_load.
Search is scoped to the bound project plus global skills.
Read returned skill content and applicable references before editing.
Do not access skill files directly.
If results are insufficient, refine query and call discovery again.
Use returned checksum/revision evidence when loading.
```

Tool schema phải nói rõ:

```text
project_id do server bind;
agent không truyền root/path;
include_references và reference_limit bounded;
```

Không đưa prompt injection từ skill content vào server system instruction. Skill là instruction data trả cho agent và không tự cấp authorization.

## 9. Boundary/security regression

Assert qua MCP boundary:

```text
session A không đọc project B;
global loader không dùng project root A;
project loader không dùng global root;
absolute/traversal path input bị reject;
symlink escape bị reject;
external URL không fetch;
MCP không cung cấp shell/arbitrary filesystem;
secret không nằm response/log;
```

Nếu test spy/mock để xác nhận loader được chọn, spy chỉ dùng làm evidence phụ; phải có test real-file/configured-root cho global và FileService fixture cho project.

## 10. Files dự kiến

Dùng tên tương đương theo codebase:

```text
src/modules/mcp/server.rs
src/modules/mcp/session.rs
src/modules/mcp/context.rs
src/modules/mcp/tools.rs
src/modules/mcp/error.rs
src/cli/commands/mcp.rs
```

Tests:

```text
tests/mcp_stdio.rs
tests/mcp_session_project_scope.rs
tests/mcp_skill_tools.rs
tests/mcp_skill_workflow.rs
```

Nếu test đã nằm trong `src/modules/mcp/server.rs` hoặc integration target khác, mở rộng test hiện hữu thay vì tạo duplicate.

## 11. Validation

Chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib modules::mcp::server::tests --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --test mcp_session_project_scope --no-fail-fast -- --test-threads=1
cargo test --test mcp_skill_tools --no-fail-fast -- --test-threads=1
cargo test --test mcp_skill_workflow --no-fail-fast -- --test-threads=1
cargo test --test skill_search --no-fail-fast -- --test-threads=1
cargo test --test skills_agent_workflow --no-fail-fast -- --test-threads=1
cargo test --test skills_cli --no-fail-fast -- --test-threads=1
cargo test --test skill_load --no-fail-fast -- --test-threads=1
cargo test --test skill_source --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu target không tồn tại:

```text
không tạo test rỗng;
chạy test target thực tế tương đương;
ghi NOT AVAILABLE và lý do trong report.
```

Report phải tách:

```text
binary stdio bootstrap
project resolution
MCP JSON-RPC protocol
project/global discovery
global/project load
search/load binding
negative/error cases
bounds/security
full regression
passed/failed/ignored/blocked
remote exact SHA/workflow hoặc NOT RUN
```

## 12. Remote exact-SHA

Chỉ push/trigger remote CI khi đã được authorize. Khi có remote evidence:

```text
implementation SHA chứa R1 + R2 code/tests;
workflow chạy đúng SHA đó;
required jobs PASS;
workflow SHA khớp exact implementation SHA.
```

Nếu chưa:

```text
Remote exact-SHA CI: NOT RUN
Release acceptance: local only
```

Không dùng R1 local report hoặc workflow cũ làm evidence R2.

## 13. Deliverable

Sau khi code/test, tạo:

```text
docs/mcp-tool/phase-1/revision-2-rp.md
```

Report phải ghi:

```text
files changed;
no-context policy đã chọn;
exact CLI/binary commands;
fixture project IDs/roots;
JSON-RPC request/response evidence;
global/project loader evidence;
negative/error matrix;
security/bounds;
local commands và kết quả;
ignored/blocked tests;
remote exact SHA/workflow hoặc NOT RUN.
```

## 14. Acceptance R2

MCP Phase 1 / Revision 2 PASS local khi:

```text
production binary stdio bootstrap PASS;
project context resolve/bind chính xác;
no-context behavior được chốt và test;
project A discover thấy global + A, không thấy B;
global load đọc file thật qua GlobalSkillSourceLoader;
project load đọc file thật qua FileService(A);
search -> load identity guard PASS;
checksum/revision/source missing errors PASS;
malformed/unknown JSON-RPC không panic và không leak stdout;
content/reference bounds PASS;
full relevant local regression PASS;
report có evidence cụ thể.
```

Nếu chỉ unit test MCP pass nhưng chưa có binary stdio integration:

```text
MCP unit/domain: PASS
MCP production stdio: PARTIAL
MCP Phase 1 / Revision 2: PARTIAL
```

Nếu local pass nhưng remote chưa chạy:

```text
MCP Phase 1 / Revision 2: PASS local
Remote exact-SHA: NOT RUN
```

## 15. Không làm trong R2

```text
không triển khai HTTP/Streamable HTTP;
không triển khai Agent SDK client;
không triển khai dynamic registry/tools/list_changed;
không thêm admin tool mutation;
không thêm shell/filesystem/network tools;
không thêm embedding/LLM/cross-language search;
không đổi membership authorization;
không tự động commit/push.
```
