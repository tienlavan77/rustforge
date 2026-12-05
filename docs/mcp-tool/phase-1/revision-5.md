# ForgeRust MCP Tool — Phase 1 / Revision 5
## Hướng dẫn xác minh cuối, xử lý working tree và handoff chính thức sang Phase 2

> Ngày: 2026-12-04
>
> Nguồn: `docs/mcp-tool/phase-1/revision-4-rp.md`, `docs/mcp-tool/phase-1/plan.md`, `docs/mcp-tool/plan.md`.
>
> Trạng thái R4: PASS local; remote exact-SHA CI: NOT RUN.
> Trạng thái R5: READY FOR FINAL LOCAL ACCEPTANCE AND HANDOFF.

## 1. Kết luận Revision 4

R4 đã xác nhận:

```text
CLI/document consistency: PASS;
production binary build/help: PASS;
MCP stdio smoke: PASS;
project root/explicit ID/global-only: PASS;
A/B isolation: PASS;
static tools/schema: PASS;
negative/security matrix: PASS;
full local suite: PASS;
working tree còn uncommitted changes;
remote exact-SHA CI: NOT RUN.
```

R5 không mở feature mới. Mục tiêu là kiểm tra lần cuối rằng:

```text
Phase 1 report không claim SHA chưa chứa local changes;
working-tree state được ghi chính xác;
CLI/help/plan/report không mâu thuẫn;
Phase 1 acceptance local có thể chốt;
Phase 2 handoff đủ rõ để bắt đầu dynamic registry.
```

## 2. Không được claim remote/release SHA

R4 đã ghi chính xác:

```text
HEAD: edbc75b4829c436c5b63e8c129c0bbf39096b010
Working tree: còn thay đổi local MCP/R2-R4 và các thay đổi trước đó; chưa commit
Remote exact-SHA CI: NOT RUN
```

R5 phải giữ distinction:

```text
HEAD SHA != toàn bộ implementation local nếu working tree dirty;
local PASS != remote PASS;
report working-tree evidence != release commit evidence.
```

Chạy:

```bash
git status --short
git rev-parse HEAD
git diff --check
git diff --stat
```

Không tự commit/push. Chỉ khi có authorization riêng mới:

```text
commit tất cả file đúng scope;
ghi exact commit SHA;
chạy remote workflow trên exact SHA;
đối chiếu workflow SHA == commit SHA.
```

Nếu chưa:

```text
MCP Phase 1: PASS local
Remote exact-SHA CI: NOT RUN
Release commit: NOT AVAILABLE
```

## 3. Chốt CLI và plan consistency

Đối chiếu các file:

```text
docs/mcp-tool/plan.md
docs/mcp-tool/phase-1/plan.md
docs/mcp-tool/phase-1/revision-1-rp.md
docs/mcp-tool/phase-1/revision-2-rp.md
docs/mcp-tool/phase-1/revision-3-rp.md
docs/mcp-tool/phase-1/revision-4-rp.md
```

Tất cả phải dùng cùng terminology:

```text
MCP plan là plan độc lập;
MCP Phase 1 = static stdio skill tools;
MCP Phase 2 = dynamic ToolRegistry/lifecycle;
MCP Phase 3 = HTTP/Streamable HTTP và Agent SDK;
MCP Phase 4 = capability policy/admin/operations.
```

Kiểm tra:

```bash
cargo build --bin forgerust
./target/debug/forgerust mcp-server --help
```

Help phải mô tả đúng:

```text
--project-root exact registered root;
--project-id registered project;
no option -> registered cwd hoặc global-only theo policy;
unknown/ambiguous context -> reject;
stdio process chỉ có một bound context.
```

Nếu report nói một behavior nhưng help/code làm khác, sửa code/test/docs rồi chạy lại validation. Không chấp nhận mâu thuẫn trong handoff.

## 4. Chạy lại final local acceptance

Chạy đúng các command R4 đã ghi:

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

Report tách rõ:

```text
passed
failed
ignored
blocked
```

Giữ nguyên ignored tests có điều kiện môi trường:

```text
R6_ISOLATED_DATABASE_URL cho graph migration;
worker relation fixture/production relation row.
```

Không xóa `#[ignore]`, không đổi fixture để tạo pass giả, không gọi warnings là failures.

## 5. Final MCP stdio smoke

Nếu dùng binary fixture/harness, xác nhận lại:

```text
initialize;
notifications/initialized;
tools/list;
ping;
skills_discover;
skills_load;
skills_discover_and_load;
EOF graceful.
```

Assert:

```text
stdout chỉ JSON-RPC;
stderr không có secret/full skill content;
static tools đúng ba tool;
project A chỉ thấy global + A;
project B chạy process riêng chỉ thấy global + B;
global-only chỉ thấy global;
project override bị reject;
source/checksum/revision errors giữ typed mapping.
```

Nếu không có vendor Agent CLI:

```text
MCP protocol compatibility: PASS local harness
Vendor Agent CLI compatibility: NOT AVAILABLE/NOT RUN
```

Không nâng harness PASS thành vendor integration PASS.

## 6. Xác nhận static tool contract

Phase 1 không có dynamic registry. `tools/list` phải ổn định:

```text
skills_discover
skills_load
skills_discover_and_load
```

Kiểm tra schema:

```text
required fields;
additionalProperties: false;
query/limit/content/reference bounds;
scope enum;
project_id không caller-controlled;
description hướng agent gọi discover/load trước coding;
```

Không thêm trong R5:

```text
register/publish/enable/disable/drain/remove;
tools/list_changed;
ToolRegistry database;
admin tool mutation.
```

## 7. Handoff chính thức sang MCP Phase 2

R5 report phải tạo handoff table:

| Contract Phase 1 | Trạng thái | Phase 2 action |
|---|---|---|
| Static tool list | PASS local | Đưa vào registry bootstrap |
| Tool names/schemas | PASS local | Tạo `ToolDefinition` và schema hash |
| Session project context | PASS local | Gắn tool snapshot vào session |
| Global/project skill loader | PASS local | Giữ nguyên domain services |
| `tools/list` | PASS local | Registry trả theo snapshot |
| `tools/list_changed` | DEFERRED | Triển khai Phase 2 |
| Dynamic tool lifecycle | DEFERRED | Draft/Published/Enabled/Draining/Disabled/Removed |
| Admin mutation | DEFERRED | Control plane Phase 2/4 |
| HTTP/SDK | DEFERRED | MCP Phase 3 |

Phase 2 implementation plan phải bắt đầu từ:

```text
ToolRegistry;
registry_revision;
ToolDefinition { name, version, schema, handler, capabilities, status };
per-session tool snapshot;
static Phase 1 tools làm bootstrap entries;
```

Không sửa lại skill search/load/source-loader khi triển khai registry, trừ khi compile/integration evidence chỉ ra bug thật.

## 8. Known limitations

Giữ rõ trong R5 report:

```text
Remote exact-SHA CI: NOT RUN nếu chưa authorize/chạy;
working tree chưa commit;
vendor Agent CLI không có trong repository;
filesystem atomic snapshot chưa có;
HTTP/Streamable HTTP/Agent SDK deferred Phase 3;
dynamic registry/tools/list_changed deferred Phase 2;
capability policy/admin operations deferred Phase 4;
per-project membership authorization mới deferred.
```

Các limitation này không ngăn `MCP Phase 1: PASS local`, nhưng ngăn claim release remote hoặc complete MCP platform.

## 9. Deliverable

Tạo:

```text
docs/mcp-tool/phase-1/revision-5-rp.md
```

Report phải có:

```text
exact HEAD và working-tree state;
CLI/help consistency;
final validation results;
MCP binary/protocol smoke;
project/global/no-context evidence;
static schema evidence;
security/negative matrix;
ignored/failed/blocked tests;
remote exact SHA/workflow hoặc NOT RUN;
Phase 2 handoff table;
known limitations.
```

## 10. Acceptance R5

MCP Phase 1 / Revision 5 PASS local khi:

```text
R4 local acceptance chạy lại pass;
working tree/HEAD được ghi trung thực;
CLI/help/plan/report consistency pass;
production stdio smoke pass;
static tool contract ổn định;
project/global isolation pass;
negative/security matrix pass;
full relevant local suite pass;
Phase 2 handoff có contract rõ;
không claim remote/vendor integration thiếu evidence.
```

Status hợp lệ:

```text
MCP Phase 1: PASS local
Remote exact-SHA CI: NOT RUN
Release commit: NOT AVAILABLE nếu working tree chưa commit
MCP Phase 2: READY FOR IMPLEMENTATION
MCP Phase 3: DEFERRED
```

Nếu final smoke hoặc regression fail:

```text
MCP Phase 1: PARTIAL/BLOCKED
```
