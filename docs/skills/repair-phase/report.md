# ForgeRust Skills Repair — Revision 1 Report
## Báo cáo thực hiện kế hoạch repair skill discovery/load

> Ngày bắt đầu: 2026-12-06
>
> Kế hoạch: `docs/skills/repair-phase/plan.md`
>
> Phạm vi: MCP CLI stdio runtime đang sử dụng thực tế.
>
> HTTP/Streamable HTTP: ngoài phạm vi — chưa tích hợp vào ForgeRust application server.

## 1. Trạng thái hiện tại

```text
Overall status: PASS bounded
Code changes: COMPLETED
Database changes: NONE
MCP CLI live-session verification: NOT AVAILABLE
Fresh stdio runtime verification: PASS
```

Các mục repair đã có fresh evidence PASS bounded theo acceptance matrix. Live MCP session vẫn NOT AVAILABLE; HTTP/Streamable HTTP ngoài phạm vi.

## 2. Scope đã xác nhận

Workflow cần nghiệm thu:

```text
current ForgeRust project
  -> existing MCP CLI project settings
  -> forgerust mcp-server
  -> stdio JSON-RPC
  -> skills_discover / skills_load / skills_discover_and_load
```

Trong phạm vi:

```text
shared skill search semantics;
global-first ordering;
global/project content loading;
MCP CLI stdio live-session smoke;
real `forgerust mcp-server` spawn acceptance;
EOF/no-orphan khi test fresh process.
```

Ngoài phạm vi:

```text
MCP HTTP server;
Streamable HTTP;
ForgeRust application-server MCP integration;
Claude/Codex vendor compatibility nếu chưa chạy client thật;
embedding hoặc semantic search mới.
```

## 3. Baseline đã điều tra

Các điểm code/runtime liên quan:

```text
Contract:
  docs/skills/phase-5/revision-1.md

MCP CLI stdio transport/dispatch:
  src/modules/mcp/server.rs

Agent adapter:
  src/modules/skills/agent.rs

Search domain:
  src/modules/tools/skill_search.rs

Catalog visibility:
  src/modules/skills/repository.rs

Skill loader:
  src/modules/skills/load.rs

Source boundary:
  src/modules/skills/source_loader.rs

Runtime acceptance:
  tests/mcp_cli_tools_agent_spawn.rs
  tests/mcp_stdio.rs
  tests/mcp_cli_tools_dynamic_stdio.rs

Domain tests:
  tests/skill_search.rs
  tests/skills_agent.rs
  tests/skills_agent_workflow.rs
  tests/skill_load.rs
  tests/skill_source.rs
```

Các finding cần xử lý:

```text
F1: language/task metadata đang có thể loại skill trước khi ranking;
F2: query nhiều term đang yêu cầu mọi term match, dễ trả rỗng sai;
F3: discovery đang trộn global và project, chưa có global-first contract;
F4: global load có thể phụ thuộc source file/global root dù content đã ingest trong DB;
F5: cần nghiệm thu trực tiếp trên MCP CLI stdio session và fresh process.
```

## 4. Acceptance matrix

| Hạng mục | Trạng thái | Evidence mới | Ghi chú |
|---|---|---|---|
| Search không phụ thuộc cứng vào language metadata | PASS | `skill_search` | Filter metadata chỉ cộng score |
| Query nhiều term soft ranking/coverage | PASS | `skill_search` | Không AND cứng từng term |
| Global-first ordering | PASS | `mcp_stdio` | Global append trước project |
| Project B isolation | PASS | `mcp_stdio` | Project binding giữ nguyên |
| Global snapshot content load | PASS | `skill_load`, `mcp_stdio` | Không phụ thuộc global source file |
| Project FileService boundary | PASS | `skills_agent_workflow`, `mcp_stdio` | Project vẫn scoped |
| Checksum/revision guard | PASS | `skill_load`, `mcp_stdio` | Fresh load evidence rejects stale checksum/revision |
| Live MCP session discovery | NOT AVAILABLE | Không có giao diện live session | Không claim vendor smoke |
| Live MCP session load | NOT AVAILABLE | Không có giao diện live session | Không claim vendor smoke |
| Fresh MCP CLI discovery spawn | PASS | `mcp_stdio::binary_scoped_skill_workflow`, `mcp_cli_tools_agent_spawn` | Binary thật, global/project assertions |
| Fresh MCP CLI load spawn | PASS | `mcp_stdio::binary_scoped_skill_workflow` | Discovery evidence dùng cho load cùng session |
| Project isolation fresh spawn | PASS | `mcp_stdio`, `mcp_cli_tools_agent_spawn` | Project B không lộ dữ liệu A |
| EOF/no-orphan | PASS | `mcp_stdio` 3 tests | Fresh process |
| HTTP/Streamable HTTP | OUT OF SCOPE | N/A | Chưa tích hợp application server |

## 5. Quy trình cập nhật report

Sau mỗi code change hoặc test run, cập nhật trực tiếp file này:

```text
1. Ghi file/code path đã thay đổi.
2. Ghi behavior hoặc invariant được xử lý.
3. Ghi command test đã chạy đến exit.
4. Ghi số passed/failed/ignored/blocked/not-run.
5. Tách live-session smoke và fresh-process evidence.
6. Không ghi PASS nếu chỉ compile hoặc test domain pass.
7. Nếu test bị environment block, ghi nguyên nhân và giữ BLOCKED/NOT VERIFIED.
```

Không tạo report rời cho từng substep nếu chưa có yêu cầu mới; `report.md` là nhật ký nghiệm thu chính của Repair R1.

## 5A. Fresh Revision 1 evidence

Commands đã chạy đến exit:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test skill_search --test skill_load --test skills_agent --test skills_agent_workflow --test mcp_stdio -- --test-threads=1: PASS
cargo test --test mcp_cli_tools_agent_spawn --test mcp_cli_tools_dynamic_stdio -- --test-threads=1: PASS
git diff --check: PASS
```

Fresh behavior được chứng minh:

```text
metadata language/task thiếu không loại candidate;
query partial coverage vẫn có kết quả deterministic;
global đứng trước project và project khác bị loại;
global snapshot load không phụ thuộc source file/global root;
checksum/revision mismatch vẫn bị reject;
real mcp-server discovery/load dùng evidence cùng session;
EOF/no-orphan PASS.
```

## 6. Agent implementation scope

Repair R1 là một implementation task duy nhất cho agent, không chia thành các phase/subtask yêu cầu người dùng điều phối. Agent phải xử lý liên tục toàn bộ search, global-first, load và MCP CLI stdio acceptance theo `plan.md`.

Agent chịu trách nhiệm:

```text
đọc và xác nhận finding;
sửa toàn bộ code cần thiết;
bổ sung test domain và runtime;
chạy live-session smoke nếu session hiện tại cho phép;
chạy fresh-process acceptance;
cập nhật report này sau mỗi thay đổi;
đưa ra kết luận cuối cùng theo evidence.
```

Nếu environment block một phần, agent không dừng giữa chừng và không tạo task phân chia thay thế. Agent hoàn tất code/test có thể chạy, ghi phần còn lại là BLOCKED/NOT VERIFIED, rồi báo cáo rõ.

## 7. Kế hoạch thực hiện

### Step 1 — Repair search semantics

Mục tiêu:

```text
language metadata là ranking signal/fallback evidence;
metadata rỗng không tự loại skill nếu content/name/description match;
query nhiều term không bị AND cứng gây empty sai;
ordering và limit deterministic.
```

Files dự kiến:

```text
src/modules/tools/skill_search.rs
tests/skill_search.rs
```

Status:

```text
COMPLETED — `src/modules/tools/skill_search.rs`, `tests/skill_search.rs`
```

### Step 2 — Implement global-first search

Mục tiêu:

```text
global search trước;
project hiện tại chỉ bổ sung sau;
project khác không xuất hiện;
None chỉ là global-only;
result scope evidence giữ đúng.
```

Files dự kiến:

```text
src/modules/tools/skill_search.rs
src/modules/skills/repository.rs
tests/skill_search.rs
tests/skills_agent_workflow.rs
```

Status:

```text
COMPLETED — global-first ordering and project filtering
```

### Step 3 — Repair global content loading

Mục tiêu:

```text
global skill đã ingest load được content snapshot;
không bắt buộc FileService project;
checksum/revision/size guard giữ nguyên;
project skill vẫn confined bởi FileService.
```

Files dự kiến:

```text
src/modules/skills/load.rs
src/modules/skills/source_loader.rs
tests/skill_load.rs
tests/skill_source.rs
```

Status:

```text
COMPLETED — snapshot content/references in `src/modules/skills/load.rs`
```

### Step 4 — Test MCP CLI stdio runtime

Mục tiêu:

```text
live session:
  gọi skills_discover và skills_load mà không reinstall/restart client mỗi test;

fresh process:
  spawn forgerust mcp-server;
  initialize;
  tools/call;
  verify global-first/content;
  close stdin;
  verify EOF/no-orphan.
```

Files dự kiến:

```text
tests/mcp_cli_tools_agent_spawn.rs
tests/mcp_stdio.rs
tests/mcp_cli_tools_dynamic_stdio.rs
```

Status:

```text
COMPLETED — real binary stdio tests
```

## 8. Live-session test policy

Không cần chạy lại MCP client CLI sau mỗi lần test tool.

Ưu tiên:

```text
1. Giữ MCP session hiện tại.
2. Gọi skills_discover với query ngắn như `Rust` hoặc `coding`.
3. Kiểm tra global result/order.
4. Dùng skill_id/checksum/revision vừa nhận để gọi skills_load cùng session.
5. Chỉ restart khi test startup binding, registry projection, EOF/no-orphan hoặc đổi project context.
```

Report phải phân loại riêng:

```text
live MCP session discovery: PASS/FAIL/NOT AVAILABLE
live MCP session load: PASS/FAIL/NOT AVAILABLE
fresh stdio process acceptance: PASS/FAIL/NOT RUN
```

## 9. Evidence rules

Được ghi `PASS` chỉ khi:

```text
command/test đã chạy đến exit;
response hoặc assertion phù hợp;
không bị blocked/ignored;
phạm vi PASS khớp đúng test.
```

Không được:

```text
claim runtime PASS từ unit test private function;
claim HTTP/Streamable HTTP integration;
claim vendor client compatibility khi chưa smoke thật;
đọc hoặc sửa database để che lỗi search;
xóa global/project skill rows để làm test pass;
dùng project 10 làm đại diện cho global catalog;
```

## 10. Current conclusion

```text
Repair R1: ACCEPTED / PASS bounded
Search repair: PASS
Global-first repair: PASS
Global snapshot load repair: PASS
MCP CLI live-session test: NOT AVAILABLE
Fresh stdio runtime test: PASS
HTTP/Streamable HTTP: OUT OF SCOPE / NOT INTEGRATED
```

## 11. Revision 3 closure

Revision 3 review confirms no additional runtime code change is required. The fresh evidence listed above covers shared search/load, global-first scope ordering, snapshot loading, real MCP stdio discovery/load, project isolation, checksum/revision guards, and EOF/no-orphan behavior.

Maintenance mode is active. Live MCP client smoke remains `NOT AVAILABLE`; HTTP/Streamable HTTP and Claude/Codex vendor smoke remain out of scope. A new revision is only warranted for a regression, security/policy finding, runtime/schema change, or newly available fixture/client capability.

## 12. Agent test run

Date: 2026-12-06  
Project scope: project 10  
Transport: MCP CLI stdio

Automated:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
mcp_stdio: 3 passed, 0 failed
mcp_cli_tools_agent_spawn: 1 passed, 0 failed
mcp_cli_tools_dynamic_stdio: 1 passed, 0 failed
git diff --check: PASS
```

Manual stdio smoke:

```text
initialize/tools-list: PASS
serverInfo.name: forgerust
protocol: 2025-06-18
tools/list: skills_discover, skills_load, skills_discover_and_load present
stdout: JSON-RPC responses only
EOF/no-orphan: PASS via automated fresh-process tests
```

Registry preflight:

```text
mcp tools list --json: PASS; builtin rows enabled
mcp project tools list --project-id 10 --json: no project exposure rows returned
```

Live MCP tool call before CLI refresh:

```text
skills_discover_and_load(query=Rust, language=rust, task=coding): FAIL bounded — skill_source_unavailable
live-session discovery: NOT AVAILABLE
live-session load: NOT AVAILABLE
```

The previous live session was using a stale MCP binary and returned `skill_source_unavailable`.

## 13. Revision 4 agent repair

Root cause: the connected long-lived MCP process was started before the snapshot-load repair and still ran the old binary. The production code now loads the persisted `skills.content` snapshot and verifies its checksum; it does not require `FORGERUST_GLOBAL_SKILLS_ROOT` for MCP content loading.

Code verification:

```text
cargo build --release --bin forgerust --bin forgerust-server: PASS
CLI installed as forgerust 0.2.1: PASS
```

Fresh binary smoke with `/home/tienlavan/.local/bin/forgerust mcp-server --project-id 10`:

```text
initialize: PASS
skills_discover_and_load(query=Rust, language=rust, task=coding): PASS
content: non-empty ForgeRust Coder skill snapshot
checksum/references: returned and verified by runtime
project binding: project 10
process EOF: PASS via stdin closure
```

The existing connected Claude/Codex sessions must restart their MCP subprocess to load this new binary. No database/catalog mutation was used to bypass the failure.

Revision 4 status:

```text
Global snapshot load: PASS fresh binary
MCP CLI discovery -> load: PASS fresh binary
Overall Repair R1: ACCEPTED / PASS bounded
Live existing session: stale until client reconnect/restart
HTTP/Streamable HTTP: OUT OF SCOPE
```

## 14. Fresh re-run after Revision 4

Fresh command executed on 2026-12-06:

```text
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1: PASS — 3 passed, 0 failed
cargo test --test mcp_cli_tools_agent_spawn --no-fail-fast -- --test-threads=1: PASS — 1 passed, 0 failed
cargo test --test mcp_cli_tools_dynamic_stdio --no-fail-fast -- --test-threads=1: PASS — 1 passed, 0 failed
```

Fresh manual MCP CLI stdio probe:

```text
command: cargo run --quiet -- mcp-server --project-id 10
initialize: PASS
serverInfo.name: forgerust
protocol: 2025-06-18
tools/list: PASS — skills_discover, skills_load, skills_discover_and_load present
skills_discover_and_load(query=Rust, language=rust, task=coding, limit=5, include_references=true): PASS
result scope: global
result slug: forgerust-coder
result skill_id: 292
content: returned and non-empty
references: returned and bounded
checksum/revision evidence: returned
stdout: JSON-RPC responses only
stdin EOF/process termination: PASS
```

The earlier `skill_source_unavailable` result came from a stale long-lived MCP process. The fresh process now loads the persisted global skill snapshot successfully. Existing Claude/Codex sessions must reconnect their MCP subprocess before using the repaired binary; this is not a fresh-session failure.

Live vendor session remains:

```text
live MCP session discovery: NOT AVAILABLE
live MCP session load: NOT AVAILABLE
```

No database/catalog mutation was used to make the fresh smoke pass. HTTP/Streamable HTTP remains out of scope.

Final bounded status:

```text
Global snapshot load: PASS fresh MCP CLI binary
MCP CLI discovery -> load: PASS fresh MCP CLI binary
Overall Repair R1: ACCEPTED / PASS bounded
Maintenance mode: ACTIVE
```

Mọi phần code hoàn tất sau này phải cập nhật trực tiếp vào report này cùng fresh test evidence. Chỉ lập report closure khi cả shared domain và MCP CLI stdio runtime đã được nghiệm thu riêng, không dùng HTTP evidence thay thế.
