# ForgeRust MCP Tool — Phase 1 / Revision 4
## Hướng dẫn chốt Phase 1 và handoff sang MCP Phase 2

> Ngày: 2026-12-04
>
> Nguồn: `docs/mcp-tool/phase-1/revision-3-rp.md`, `docs/mcp-tool/phase-1/plan.md`, `docs/mcp-tool/plan.md`.
>
> Trạng thái R3: PASS local; remote exact-SHA CI: NOT RUN.
> Trạng thái R4: READY FOR FINAL ACCEPTANCE/HANDOFF.

## 1. Kết luận R3

MCP Phase 1 đã có production-path evidence cho:

```text
stdio JSON-RPC server;
forgerust mcp-server CLI;
project root/project ID/global-only context;
project A/B isolation;
static tools/list;
skills_discover;
skills_load;
skills_discover_and_load;
global loader/project FileService binding;
checksum/revision/status/scope guards;
content/reference bounds;
malformed/unknown/oversized request handling;
full local regression;
```

Current status:

```text
MCP Phase 1 Revision 3: PASS local
Remote exact-SHA CI: NOT RUN
Vendor Agent CLI: NOT AVAILABLE/NOT RUN
MCP Phase 2 dynamic registry: DEFERRED
MCP Phase 3 HTTP/SDK: DEFERRED
```

R4 không được mở thêm feature mới. Mục tiêu là chốt acceptance local, xác nhận tài liệu/CLI consistency, và handoff sạch sang MCP Phase 2.

## 2. Có thể chốt Phase 1 chưa?

Có thể chốt local nếu các điều kiện sau được xác nhận lại:

```text
production binary stdio smoke PASS;
project/root/explicit ID/no-context policy nhất quán;
A/B isolation PASS;
static tool schema PASS;
global/project loader boundary PASS;
negative/security matrix PASS;
full relevant local regression PASS;
working-tree/commit evidence được ghi trung thực.
```

Không được ghi `remote PASS` vì R3 báo `Remote exact-SHA CI: NOT RUN`.

Final status hợp lệ khi chưa chạy CI:

```text
MCP Phase 1: PASS local
Remote exact-SHA CI: NOT RUN
Vendor Agent CLI: NOT AVAILABLE/NOT RUN
```

## 3. R4 phải kiểm tra tính nhất quán tài liệu và CLI

Đọc và đối chiếu:

```text
docs/mcp-tool/plan.md
docs/mcp-tool/phase-1/plan.md
docs/mcp-tool/phase-1/revision-1-rp.md
docs/mcp-tool/phase-1/revision-2-rp.md
docs/mcp-tool/phase-1/revision-3-rp.md
```

Đảm bảo mọi tài liệu dùng thống nhất:

```text
MCP là plan độc lập, không phải Phase 5 của skill plan;
MCP Phase 1 = static stdio skill tools;
MCP Phase 2 = dynamic tool registry;
MCP Phase 3 = HTTP/Streamable HTTP và Agent SDK;
MCP Phase 4 = policy/admin/operations;
```

CLI help phải khớp behavior thực tế:

```bash
forgerust mcp-server --help
```

Phải mô tả rõ:

```text
--project-root;
--project-id;
no-context behavior;
global-only fallback policy nếu vẫn được hỗ trợ;
process stdio một project context;
agent không override project qua tool arguments.
```

Nếu phát hiện report/CLI/help mâu thuẫn, sửa code hoặc tài liệu và chạy lại test liên quan. Không che mâu thuẫn bằng report mới.

## 4. Final binary smoke

Chạy bằng binary thật, không chỉ gọi module function:

```bash
cargo build --bin forgerust
./target/debug/forgerust mcp-server --help
```

Nếu có fixture/config convention, chạy các case:

```bash
./target/debug/forgerust mcp-server --project-root <registered-project-root>
./target/debug/forgerust mcp-server --project-id <project-id>
```

Gửi sequence:

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}
{"jsonrpc":"2.0","method":"notifications/initialized","params":{}}
{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"skills_discover","arguments":{"query":"Rust coding","language":"rust","task":"coding","limit":5}}}
```

Assert:

```text
stdout chỉ JSON-RPC;
stderr chỉ diagnostics an toàn;
initialize/tools/list/tools/call pass;
context project đúng;
result chỉ gồm global + project hiện tại;
process EOF graceful;
```

Không dùng production database/root nếu test có thể dùng fixture. Không restart worker hoặc sửa dữ liệu thật để nghiệm thu MCP.

## 5. Final regression

Chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_stdio -- --test-threads=1 --nocapture
cargo test --test skill_load --test skill_source --test skills_agent_workflow --test skills_agent --test skills_cli --test skill_search --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
```

Report phải tách:

```text
passed
failed
ignored
blocked
```

Giữ nguyên ignored tests có điều kiện môi trường; không xóa hoặc đổi thành pass giả. Ghi rõ:

```text
R6_ISOLATED_DATABASE_URL nếu graph migration bị ignore;
worker relation fixture nếu relation test bị ignore;
compiler warnings hiện hữu.
```

## 6. Kiểm tra release evidence

R3 tham chiếu:

```text
HEAD: edbc75b4829c436c5b63e8c129c0bbf39096b010
Remote exact-SHA CI: NOT RUN
```

R4 phải xác nhận working tree/commit hiện tại trước khi report:

```bash
git status --short
git rev-parse HEAD
git diff --check
```

Không tự commit/push. Nếu chưa có authorization remote:

```text
Remote exact-SHA CI: NOT RUN
Release acceptance: local only
```

Nếu sau này được authorize remote:

```text
commit SHA chứa toàn bộ Phase 1 code/tests;
workflow chạy đúng SHA;
required jobs PASS;
workflow SHA == implementation SHA.
```

Không dùng branch name, parent SHA hoặc workflow cũ làm evidence cho thay đổi mới.

## 7. Handoff contract sang MCP Phase 2

Sau khi Phase 1 local được chốt, tạo handoff rõ ràng:

```text
MCP Phase 1 cung cấp static tool registry;
static tools hiện tại:
  skills_discover
  skills_load
  skills_discover_and_load
mỗi stdio process có một bound project context;
HTTP/SDK chưa có;
dynamic registry chưa có;
tools/list_changed chưa có.
```

MCP Phase 2 sẽ bắt đầu từ contract này:

```text
ToolRegistry;
registry revision;
ToolDefinition/version/schema hash;
Draft -> Published -> Enabled -> Draining -> Disabled -> Removed;
tool snapshot per session;
tools/list_changed;
register/publish/enable/disable/drain/remove control plane;
client capability detection.
```

Không code dynamic registry trong R4. Không thêm `tools/list_changed` chỉ để claim Phase 1 hoàn chỉnh.

## 8. Known limitations phải giữ nguyên

R4 report phải giữ trung thực:

```text
Remote exact-SHA CI: NOT RUN nếu chưa chạy;
Vendor Agent CLI: NOT AVAILABLE/NOT RUN nếu không có client cụ thể;
filesystem atomic snapshot: chưa có;
HTTP/Streamable HTTP/Agent SDK: deferred Phase 3;
dynamic registry/lifecycle/admin mutation: deferred Phase 2/4;
per-project membership authorization mới: deferred.
```

Các limitation ngoài scope không phải lý do để hạ local acceptance, nhưng không được xóa khỏi report.

## 9. Deliverable

Nếu chỉ cần chốt/handoff Phase 1, tạo:

```text
docs/mcp-tool/phase-1/revision-4-rp.md
```

Report phải có:

```text
final local status;
exact CLI/binary smoke commands;
project context policy;
static tool list/schema;
global/project isolation;
negative/security matrix;
regression passed/failed/ignored/blocked;
working-tree/HEAD evidence;
remote exact SHA/workflow hoặc NOT RUN;
Phase 2 handoff;
known limitations.
```

## 10. Acceptance R4

MCP Phase 1 / Revision 4 PASS local khi:

```text
Phase 1 R3 evidence được chạy lại hoặc trích dẫn test cụ thể;
CLI help và implementation nhất quán;
production binary stdio smoke PASS;
project/root/ID/global-only policy PASS;
static tools và schema không đổi ngoài documented contract;
project A/B isolation PASS;
global/project loader PASS;
negative/security matrix PASS;
full relevant regression PASS;
report không claim remote/vendor integration khi chưa có evidence.
```

Status cuối khi local pass:

```text
MCP Phase 1: PASS local
Remote exact-SHA CI: NOT RUN
MCP Phase 2: READY FOR IMPLEMENTATION
MCP Phase 3: DEFERRED
```

Nếu binary smoke hoặc regression không pass:

```text
MCP Phase 1: PARTIAL/BLOCKED
```
