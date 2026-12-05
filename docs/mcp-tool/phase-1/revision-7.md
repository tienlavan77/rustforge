# ForgeRust MCP Tool — Phase 1 / Revision 7
## Hướng dẫn đóng Phase 1 và chuyển sang triển khai MCP Phase 2

> Ngày: 2026-12-04
>
> Nguồn: `docs/mcp-tool/phase-1/revision-6-rp.md`, `docs/mcp-tool/phase-1/plan.md`, `docs/mcp-tool/plan.md`.
>
> Trạng thái R6: PASS local; remote exact-SHA CI: NOT RUN; release commit: NOT AVAILABLE.
> Trạng thái R7: FINAL CLOSEOUT / READY FOR PHASE 2.

## 1. Kết luận R6

R6 đã hoàn tất local closeout cho MCP Phase 1:

```text
MCP là plan độc lập;
static stdio skill tools đã freeze;
production binary smoke PASS;
project/root/ID/global-only policy PASS;
A/B isolation PASS;
loader/checksum/revision/status guards PASS;
negative/security matrix PASS;
full relevant local suite PASS;
working tree/HEAD evidence trung thực;
Phase 2 handoff contract đã có.
```

Final status hiện tại:

```text
MCP Phase 1: PASS local
Remote exact-SHA CI: NOT RUN
Release commit: NOT AVAILABLE
Vendor Agent CLI: NOT AVAILABLE/NOT RUN
MCP Phase 2: READY FOR IMPLEMENTATION
```

R7 không mở thêm feature cho Phase 1. R7 chỉ thực hiện final closeout/documentation verification và tạo implementation handoff rõ cho MCP Phase 2.

## 2. Chốt Phase 1, không lặp lại feature

Không triển khai trong R7:

```text
ToolRegistry động;
register/publish/enable/disable/drain/remove;
tools/list_changed;
HTTP/Streamable HTTP;
Agent SDK;
authenticated MCP HTTP;
capability policy/admin API;
```

Các capability trên thuộc MCP Phase 2–4. Chỉ sửa Phase 1 code nếu consistency audit phát hiện regression thực tế.

## 3. Kiểm tra final state trung thực

Chạy read-only:

```bash
git status --short
git rev-parse HEAD
git diff --check
git diff --stat
```

Giữ distinction:

```text
HEAD không chứa local uncommitted implementation;
working tree dirty -> release commit unavailable;
local PASS -> không phải remote PASS;
local harness -> không phải vendor Agent CLI.
```

Không commit, push hoặc trigger remote CI nếu chưa được authorize. Report R7 phải ghi:

```text
HEAD: exact output;
Working tree: DIRTY/CLEAN;
Release commit: NOT AVAILABLE hoặc exact SHA;
Remote exact-SHA CI: NOT RUN hoặc workflow evidence.
```

Nếu working tree có thay đổi mới ngoài Phase 1, không đưa chúng vào Phase 1 acceptance một cách ngầm định. Tách scope trong report.

## 4. Consistency audit cuối

Đọc/đối chiếu:

```text
docs/mcp-tool/plan.md
docs/mcp-tool/phase-1/plan.md
docs/mcp-tool/phase-1/revision-1-rp.md
docs/mcp-tool/phase-1/revision-2-rp.md
docs/mcp-tool/phase-1/revision-3-rp.md
docs/mcp-tool/phase-1/revision-4-rp.md
docs/mcp-tool/phase-1/revision-5-rp.md
docs/mcp-tool/phase-1/revision-6-rp.md
```

Đảm bảo terminology thống nhất:

```text
MCP plan độc lập với docs/skills/plan.md;
MCP Phase 1 = static stdio skill tools;
MCP Phase 2 = Dynamic ToolRegistry/lifecycle;
MCP Phase 3 = HTTP/Streamable HTTP và Agent SDK;
MCP Phase 4 = capability policy/admin/operations.
```

Không để tài liệu claim sai:

```text
static registry = dynamic registry;
local harness = vendor Agent CLI;
HEAD = release commit khi working tree dirty;
Remote CI PASS khi report ghi NOT RUN;
Phase 1 có tools/list_changed;
Phase 1 có HTTP/SDK.
```

Nếu sửa tài liệu hiện tại, chạy `git diff --check` và report file nào đã thay đổi. Không rewrite historical report chỉ để làm status đẹp hơn; nếu cần correction, ghi correction rõ.

## 5. Final validation

Nếu consistency audit không sửa code, có thể dùng evidence R6. Nếu có code/test/config thay đổi, chạy lại:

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

Report tách:

```text
passed
failed
ignored
blocked
```

Giữ nguyên ignored tests có điều kiện môi trường:

```text
graph migration cần R6_ISOLATED_DATABASE_URL;
worker relation fixture thiếu production relation row.
```

Không xóa ignored test, không biến warning thành failure, không sửa dữ liệu production để làm pass.

## 6. Phase 1 contract handoff

Contract freeze:

```text
skills_discover
skills_load
skills_discover_and_load
```

Invariants Phase 2 phải giữ:

```text
project A -> global + project A;
project A không thấy project B;
global-only -> chỉ global;
project context do server/session bind;
global -> GlobalSkillSourceLoader;
project -> FileService(project_id);
checksum/revision/status/scope guards không bị bỏ;
agent không truyền root/path/loader/FileService.
```

Phase 2 không được viết lại:

```text
skill search ranking;
skill source loader;
project/global semantics;
checksum/revision policy.
```

Nếu registry layer cần wrapper, wrapper phải delegate vào các domain services hiện hữu.

## 7. Handoff cụ thể cho MCP Phase 2

Phase 2 implementation bắt đầu bằng:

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

Bootstrap static tools:

```text
skills_discover
skills_load
skills_discover_and_load
```

Lifecycle bắt buộc:

```text
Draft
-> Published
-> Enabled
-> Draining
-> Disabled
-> Removed
```

Session Phase 2:

```text
session.project_id giữ nguyên;
session nhận tool snapshot;
session ghi registry_revision;
tool disabled không nhận request mới;
request đang chạy được hoàn tất/timeout trước remove;
tools/list_changed chỉ phát khi registry thay đổi và client hỗ trợ.
```

Phase 2 deliverables nên tạo:

```text
docs/mcp-tool/phase-2/plan.md
docs/mcp-tool/phase-2/revision-1.md
```

Không code Phase 2 trong R7.

## 8. Known limitations

R7 report phải giữ nguyên các limitation:

```text
Remote exact-SHA CI: NOT RUN nếu chưa chạy;
working tree chưa commit;
vendor Agent CLI không có trong repository;
filesystem atomic snapshot riêng cho MCP chưa có;
HTTP/Streamable HTTP/Agent SDK deferred Phase 3;
dynamic registry/tools/list_changed deferred Phase 2;
capability policy/admin operations deferred Phase 4;
per-project membership authorization mới deferred.
```

Không dùng limitation ngoài scope để hạ `PASS local`, nhưng cũng không claim MCP platform hoàn chỉnh hoặc release remote.

## 9. Deliverable

Tạo report:

```text
docs/mcp-tool/phase-1/revision-7-rp.md
```

Report phải có:

```text
final Phase 1 status;
HEAD/working-tree/release evidence;
consistency audit result;
validation commands/results;
ignored/failed/blocked tests;
Phase 1 contract freeze;
Phase 2 handoff contract;
known limitations;
remote exact SHA/workflow hoặc NOT RUN.
```

## 10. Acceptance R7

MCP Phase 1 / Revision 7 PASS local khi:

```text
R6 closeout không có regression;
plan/report/CLI terminology nhất quán;
static tool contract giữ nguyên;
production stdio smoke và relevant regression PASS;
working-tree evidence trung thực;
Phase 2 handoff đủ để bắt đầu implementation;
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

Nếu consistency audit hoặc regression fail:

```text
MCP Phase 1: PARTIAL/BLOCKED
```
