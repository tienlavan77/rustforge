# ForgeRust MCP Tool — Phase 1 / Revision 6
## Hướng dẫn chốt handoff Phase 1 và chuẩn bị thực thi Dynamic Tool Registry

> Ngày: 2026-12-04
>
> Nguồn: `docs/mcp-tool/phase-1/revision-5-rp.md`, `docs/mcp-tool/plan.md`, `docs/mcp-tool/phase-1/plan.md`.
>
> Trạng thái R5: PASS local; remote exact-SHA CI: NOT RUN; release commit: NOT AVAILABLE.
> Trạng thái R6: FINAL LOCAL CLOSEOUT / PHASE 2 HANDOFF.

## 1. Kết luận R5

R5 đã xác nhận:

```text
working tree/HEAD evidence trung thực;
CLI và plan terminology nhất quán;
production binary stdio smoke PASS;
project/root/ID/global-only policy PASS;
static tools/schema PASS;
A/B isolation PASS;
negative/security matrix PASS;
full local suite PASS;
MCP Phase 2 handoff table đã có.
```

Current status:

```text
MCP Phase 1: PASS local
Remote exact-SHA CI: NOT RUN
Release commit: NOT AVAILABLE
Vendor Agent CLI: NOT AVAILABLE/NOT RUN
MCP Phase 2: READY FOR IMPLEMENTATION
```

R6 không thêm feature MCP. R6 phải làm final closeout, kiểm tra không còn contradiction trong plan/report, và chuyển đúng contract sang Phase 2.

## 2. Không được sửa sai release evidence

R5 ghi:

```text
HEAD: edbc75b4829c436c5b63e8c129c0bbf39096b010
Working tree: DIRTY
Release commit: NOT AVAILABLE
Remote exact-SHA CI: NOT RUN
```

R6 phải giữ nguyên nguyên tắc:

```text
HEAD SHA không chứa các thay đổi uncommitted;
local PASS không phải remote PASS;
vendor harness không phải vendor Agent CLI;
working-tree evidence không phải release artifact evidence.
```

Chỉ chạy read-only:

```bash
git status --short
git rev-parse HEAD
git diff --check
git diff --stat
```

Không commit/push hoặc trigger remote CI nếu chưa có authorization. Nếu không có authorization, report cuối phải ghi:

```text
Release commit: NOT AVAILABLE
Remote exact-SHA CI: NOT RUN
```

## 3. Final consistency audit

Đối chiếu các file hiện hành:

```text
docs/mcp-tool/plan.md
docs/mcp-tool/phase-1/plan.md
docs/mcp-tool/phase-1/revision-1-rp.md
docs/mcp-tool/phase-1/revision-2-rp.md
docs/mcp-tool/phase-1/revision-3-rp.md
docs/mcp-tool/phase-1/revision-4-rp.md
docs/mcp-tool/phase-1/revision-5-rp.md
```

Tất cả phải thống nhất:

```text
MCP là plan độc lập với docs/skills/plan.md;
MCP Phase 1 = static stdio skill tools;
MCP Phase 2 = dynamic ToolRegistry/lifecycle;
MCP Phase 3 = HTTP/Streamable HTTP và Agent SDK;
MCP Phase 4 = capability policy/admin/operations.
```

Kiểm tra không còn các lỗi tài liệu sau:

```text
một file gọi MCP là Phase 5 của skill plan;
report gọi static registry là dynamic registry;
report claim `tools/list_changed` đã có;
report claim HTTP/SDK đã có;
report claim release remote khi CI NOT RUN;
report claim vendor Agent CLI khi chỉ có local harness.
```

Nếu tìm thấy contradiction, sửa tài liệu/code liên quan rồi chạy lại check; không đổi lịch sử report đã phát hành nếu không có policy sửa report, hãy ghi correction rõ.

## 4. Final local verification

Không cần thêm test mới nếu R5 evidence đã đầy đủ. Chỉ chạy lại khi có thay đổi từ consistency audit hoặc cần xác nhận final state:

```bash
cargo fmt --check
cargo build --bin forgerust
./target/debug/forgerust mcp-server --help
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

Giữ nguyên 2 ignored tests có điều kiện môi trường riêng nếu vẫn đúng:

```text
graph migration cần R6_ISOLATED_DATABASE_URL;
worker relation fixture thiếu production relation row.
```

Không xóa `#[ignore]`, không sửa fixture để che limitation, không coi compiler warnings hiện hữu là test failure.

## 5. Phase 1 contract freeze

Sau R6, static Phase 1 tool contract được freeze cho handoff:

```text
skills_discover
skills_load
skills_discover_and_load
```

Schema invariants:

```text
required fields ổn định;
additionalProperties: false;
query/limit/content/reference bounds;
scope enum;
project_id do server/session bind;
agent không truyền root/path/loader/FileService;
description yêu cầu discover/load trước coding/review.
```

Không thêm tool mới hoặc đổi breaking schema trong R6. Nếu có đề xuất tool mới, ghi thành Phase 2 design item.

## 6. Phase 2 implementation handoff

Phase 2 phải bắt đầu từ các contract đã xác nhận:

```rust
ToolRegistry {
    registry_revision: u64,
    tools: Map<ToolName, ToolDefinition>,
}

ToolDefinition {
    name,
    version,
    description,
    input_schema,
    handler,
    capabilities,
    status,
}
```

Bootstrap entries:

```text
skills_discover
skills_load
skills_discover_and_load
```

Lifecycle:

```text
Draft
-> Published
-> Enabled
-> Draining
-> Disabled
-> Removed
```

Session contract:

```text
session.project_id giữ nguyên;
session nhận tool snapshot + registry_revision;
project A không nhận tool policy của B;
tool disable không nhận request mới;
request đang chạy được drain an toàn.
```

Phase 2 deliverables nên nằm ở:

```text
docs/mcp-tool/phase-2/plan.md
docs/mcp-tool/phase-2/revision-1.md
```

Không code Phase 2 trong R6.

## 7. Known limitations phải giữ nguyên

R6 report phải ghi rõ:

```text
Remote exact-SHA CI: NOT RUN;
working tree chưa commit;
Vendor Agent CLI: NOT AVAILABLE/NOT RUN;
filesystem atomic snapshot riêng cho MCP chưa có;
HTTP/Streamable HTTP/Agent SDK: deferred Phase 3;
dynamic registry/tools/list_changed: deferred Phase 2;
capability policy/admin operations: deferred Phase 4;
per-project membership authorization mới: deferred.
```

Các limitation ngoài scope không làm hỏng local acceptance, nhưng cấm claim MCP platform hoàn chỉnh hoặc release remote.

## 8. Deliverable

Tạo report cuối Phase 1:

```text
docs/mcp-tool/phase-1/revision-6-rp.md
```

Report phải có:

```text
final local status;
HEAD/working-tree/release evidence;
consistency audit;
final validation commands/results;
ignored/failed/blocked tests;
static tool contract freeze;
Phase 2 handoff contract;
known limitations;
remote exact SHA/workflow hoặc NOT RUN.
```

## 9. Acceptance R6

MCP Phase 1 / Revision 6 PASS local khi:

```text
R5 acceptance được giữ hoặc chạy lại PASS;
CLI/plan/report terminology thống nhất;
working-tree evidence trung thực;
static tool contract được freeze;
production stdio smoke vẫn PASS;
full relevant regression PASS;
Phase 2 handoff đủ rõ để code;
không claim remote/vendor integration thiếu evidence.
```

Status cuối hợp lệ:

```text
MCP Phase 1: PASS local
Remote exact-SHA CI: NOT RUN
Release commit: NOT AVAILABLE nếu working tree dirty
MCP Phase 2: READY FOR IMPLEMENTATION
MCP Phase 3: DEFERRED
MCP Phase 4: DEFERRED
```

Nếu consistency hoặc regression fail:

```text
MCP Phase 1: PARTIAL/BLOCKED
```
