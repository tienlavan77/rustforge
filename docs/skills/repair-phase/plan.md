# ForgeRust Skills Repair — Revision 1
## Kế hoạch sửa skill discovery, global-first và runtime skill loading

> Ngày: 2026-12-06
>
> Trạng thái: PLAN ONLY — chưa sửa code, chưa sửa database
>
> Phạm vi: điều tra và sửa behavior MCP skill discovery/load sau khi runtime MCP đã được mở để nghiệm thu bằng tool thật.

## 1. Kết luận điều tra ban đầu

Database hiện có catalog skill active, gồm cả global và project scope. Tuy nhiên behavior MCP hiện chưa phù hợp đầy đủ với yêu cầu:

```text
1. Search đang phụ thuộc quá cứng vào metadata languages/tasks.
2. Search global và project đang trộn trong một query, chưa có global-first contract.
3. Global skill load có thể đọc lại source_path từ filesystem thay vì luôn dùng content snapshot đã ingest trong database.
```

Mục tiêu repair:

```text
agent tìm được skill phù hợp ngay cả khi metadata language không đầy đủ;
agent tìm global skill trước;
chỉ bổ sung project skill sau khi global result chưa đủ hoặc theo policy rõ ràng;
agent load được content global đã ingest mà không phụ thuộc FileService project;
project skill vẫn không được vượt project root;
MCP runtime và shared domain giữ cùng semantics;
```

Không được xóa hoặc sửa dữ liệu catalog trong repair phase để che lỗi search.

## 2. Phân biệt tài liệu phase và runtime đã tồn tại

### 2.1 Tài liệu contract gốc

File cần dùng làm contract chính:

```text
docs/skills/phase-5/revision-1.md
```

File này mô tả đúng workflow MCP skill:

```text
MCP session/project context
  -> skills_discover
  -> search global + project hiện tại
  -> chọn skill từ result set
  -> skills_load hoặc skills_discover_and_load
  -> server chọn loader theo scope
  -> verify checksum/revision/scope
  -> trả content + references bounded
```

Các phần liên quan trực tiếp:

```text
Section 2: project context và scope
Section 3.1: skills_discover
Section 3.2: skills_load
Section 3.3: skills_discover_and_load
Section 4: agent phải đọc content trước khi code
Section 8: security và loader boundary
Section 9: test/acceptance
```

### 2.2 Runtime implementation thực tế

Runtime không còn chỉ là plan/deferred. MCP stdio runtime nằm tại:

```text
src/modules/mcp/server.rs
```

Các điểm chính:

```text
run_stdio()
  -> nhận JSON-RPC stdin
  -> initialize registry/policy
  -> bind project_id vào Session
  -> tools/list
  -> tools/call
  -> kết thúc khi EOF
```

Session giữ project binding và discovery evidence:

```text
Session.project_id
Session.discovered
DiscoveryEvidence
```

Tool dispatch:

```text
handle_request()
  -> run_tool()
  -> discover()
  -> load_selected()
```

Shared domain adapter:

```text
src/modules/skills/agent.rs
  -> discover()
  -> discover_and_load()
  -> load_selected()
```

Shared search:

```text
src/modules/tools/skill_search.rs
  -> search()
  -> validate()
  -> matches_filters()
  -> rank()
```

Persistence visibility:

```text
src/modules/skills/repository.rs
  -> find_active_for_search()
```

Skill loading:

```text
src/modules/skills/load.rs
  -> load()
  -> read_source()
```

Source boundary:

```text
src/modules/skills/source_loader.rs
  -> load_global_bounded()
  -> load_project()
```

### 2.3 Test runtime hiện có

Runtime MCP thực tế được nghiệm thu qua:

```text
tests/mcp_stdio.rs
tests/mcp_cli_tools_agent_spawn.rs
tests/mcp_cli_tools_dynamic_stdio.rs
tests/mcp_http_session.rs
tests/skills_agent.rs
tests/skills_agent_workflow.rs
tests/skill_search.rs
tests/skill_load.rs
tests/skill_source.rs
```

Test spawn runtime thật đặc biệt nằm ở:

```text
tests/mcp_cli_tools_agent_spawn.rs
```

Test này chạy binary `forgerust mcp-server`, gửi JSON-RPC `initialize`, `tools/list`, `tools/call`, và kiểm tra EOF/no-orphan. Đây là vị trí đúng để bổ sung nghiệm thu end-to-end cho skill discovery/load sau khi shared domain được sửa.

## 3. Finding 1 — Search không được phụ thuộc cứng vào language metadata

### Code hiện tại

Trong `src/modules/tools/skill_search.rs`:

```text
search()
  -> repository::find_active_for_search()
  -> valid_current()
  -> matches_filters()
  -> rank()
```

`matches_filters()` hiện loại skill nếu request có `language` nhưng row không có language array phù hợp. Vì vậy skill có nội dung/name/description Rust nhưng metadata `languages` rỗng có thể không bao giờ tới bước ranking.

`rank()` còn yêu cầu mọi term trong query phải match ít nhất một field. Query nhiều từ dễ trả rỗng sai nếu chỉ thiếu một term.

### Behavior cần sửa

```text
language metadata là evidence/ranking signal, không phải điều kiện loại tuyệt đối;
query nhiều term dùng soft scoring hoặc match coverage;
slug/name/description/content/tasks/triggers/languages đều là evidence bounded;
metadata rỗng không làm skill biến mất nếu nội dung hoặc identity match;
không dùng semantic/embedding ngoài phạm vi repair này;
```

### Acceptance

```text
query = "Rust" có thể trả global Rust skill;
language = "rust" không loại skill có content Rust nhưng languages rỗng;
query nhiều từ không bị empty chỉ vì một term không match;
score/order deterministic;
limit vẫn bounded;
project isolation không thay đổi.
```

## 4. Finding 2 — Discovery phải global-first

### Code hiện tại

`repository::find_active_for_search()` đang lấy:

```sql
project_id IS NULL OR project_id = ?
```

Sau đó `search()` trộn, deduplicate và sort toàn bộ kết quả. Logic hiện tại có thể ưu tiên project skill khi cùng slug/version và có thể để score làm thay đổi thứ tự scope.

Đây chưa phải contract:

```text
global trước;
project sau.
```

### Behavior cần sửa

Với session project `A`:

```text
Phase 1: search active global skills (project_id IS NULL)
Phase 2: nếu global chưa đủ limit, search active project A skills
Phase 3: append project results sau global results
```

Không bao giờ lấy project B.

Nếu cùng `(slug, version)` xuất hiện ở cả global và project:

```text
R1 giữ global trong discovery trước;
project duplicate bị loại hoặc append theo policy được ghi rõ;
không để project ngầm override global trong global-first search.
```

Với `project_id = None`:

```text
chỉ search global;
không hiểu None là unrestricted all-project.
```

Response phải giữ scope evidence từng item:

```json
{
  "scope": "global",
  "project_id": null
}
```

hoặc:

```json
{
  "scope": "project",
  "project_id": 10
}
```

Có thể thêm scope marker ở response nếu không phá schema compatibility:

```json
"scope": "global_then_project"
```

### Acceptance

```text
project 10 không có skill riêng vẫn thấy global skills;
global results luôn đứng trước project results;
project B không xuất hiện;
limit được áp dụng deterministic sau khi ghép theo phase;
load evidence giữ đúng scope;
agent không thể truyền project_id để đổi session binding.
```

## 5. Finding 3 — Global skill phải load được content đã ingest

### Code hiện tại

`src/modules/skills/load.rs` đọc row database, nhưng nếu `source_path` kết thúc bằng `SKILL.md` thì gọi:

```text
read_source()
  -> global: source_loader::load_global_bounded()
  -> project: source_loader::load_project(FileService, project_id, ...)
```

Điều này khiến global load phụ thuộc `FORGERUST_GLOBAL_SKILLS_ROOT` và file hiện có, dù row đã có `content` và checksum trong database.

Project FileService đúng là không được đọc file ngoài project. Đây là boundary cần giữ, không phải mở rộng FileService để đọc global.

### Behavior cần quyết định khi implement

Repair nên dùng persisted snapshot làm nguồn load MCP chính:

```text
active skill row
  -> đọc content đã ingest trong database
  -> verify content checksum
  -> trả SkillDocument
```

References cũng nên dùng snapshot trong `skill_references.content`, với checksum và size guard.

Source file/global root chỉ cần cho:

```text
ingest/scan/refresh operation;
không phải prerequisite của MCP skills_load.
```

Nếu product bắt buộc live-source freshness, phải ghi rõ policy khác và test source availability. Không âm thầm trộn snapshot với live source.

### Security invariants

```text
global skill không gọi FileService project;
project skill không đọc path ngoài project root;
agent không truyền root_path/source_path/loader type;
checksum và expected revision vẫn bắt buộc;
content/reference size limits vẫn giữ;
source path không được dùng để tạo arbitrary filesystem read;
```

### Acceptance

```text
discover global -> load global content thành công khi catalog content hợp lệ;
global root unavailable không làm snapshot load fail;
checksum mismatch bị reject;
revision mismatch bị reject;
references bounded và checksum verified;
project loader vẫn bị FileService/path policy giới hạn.
```

## 6. Phạm vi runtime thực tế của Repair R1

Repair R1 chỉ nghiệm thu workflow MCP CLI stdio đang được sử dụng thực tế:

```text
current ForgeRust project
  -> MCP CLI settings
  -> forgerust mcp-server
  -> stdio JSON-RPC
  -> skills_discover / skills_load / skills_discover_and_load
```

MCP server HTTP/Streamable HTTP **không thuộc phạm vi triển khai hoặc nghiệm thu R1**. HTTP/Streamable HTTP hiện chưa được tích hợp vào ForgeRust application server và không được dùng để thay thế MCP CLI stdio trong repair này.

Vì vậy:

```text
MCP CLI stdio runtime: IN SCOPE
MCP server HTTP/Streamable HTTP: OUT OF SCOPE / NOT INTEGRATED
Claude/Codex vendor smoke: chỉ chạy nếu client thật được dùng
```

### 6.0 Test trực tiếp trên MCP session đang chạy

Không cần chạy lại MCP client CLI sau mỗi lần sửa hoặc mỗi lần test tool. Tách hai loại kiểm tra:

```text
live-session smoke:
  dùng MCP client/session đang chạy;
  gọi trực tiếp skills_discover hoặc skills_load;
  kiểm tra response thực tế;
  không reinstall settings;
  không restart client cho mỗi test.

fresh-process acceptance:
  chỉ dùng khi cần kiểm tra project binding lúc startup;
  registry projection mới;
  EOF/no-orphan;
  hoặc xác nhận process khởi động từ đầu.
```

Quy trình test ưu tiên:

```text
1. Đứng trong project hiện tại đã có MCP settings.
2. Giữ nguyên MCP client/session đang chạy.
3. Gọi tool `skills_discover` với query ngắn như `Rust` hoặc `coding`.
4. Kiểm tra global result và thứ tự global-first.
5. Lấy `skill_id`, `content_checksum`, `source_revision` từ response.
6. Gọi `skills_load` trong cùng session với evidence vừa nhận.
7. Kiểm tra content và references trả về.
8. Chỉ restart MCP session nếu cần kiểm tra startup/policy/projection hoặc sau khi thay đổi project binding.
```

Nếu MCP client hiện tại không có giao diện gọi tool trực tiếp ngoài agent conversation, dùng một JSON-RPC probe kết nối tới process stdio đang được quản lý hoặc test harness session tương đương. Không cài lại settings chỉ để lặp test discovery/load.

Live-session acceptance phải ghi riêng:

```text
live MCP session discovery: PASS/FAIL/NOT AVAILABLE
live MCP session load: PASS/FAIL/NOT AVAILABLE
fresh stdio process acceptance: PASS/FAIL/NOT RUN
```

Không dùng live-session smoke để thay thế kiểm tra EOF/no-orphan hoặc startup binding; hai loại evidence này cần fresh process riêng.

### 6.1 Shared domain tests

Sửa hoặc bổ sung:

```text
tests/skill_search.rs
tests/skills_agent.rs
tests/skills_agent_workflow.rs
tests/skill_load.rs
tests/skill_source.rs
```

Cases bắt buộc:

```text
language metadata empty nhưng content/name match;
query một từ Rust;
query nhiều từ với partial coverage;
global-only search;
project + global search;
global-first ordering;
project B isolation;
deterministic tie-break;
load snapshot global;
load project qua FileService;
checksum/revision mismatch.
```

### 6.2 MCP CLI stdio runtime test

Bổ sung vào hoặc tạo test cạnh:

```text
tests/mcp_cli_tools_agent_spawn.rs
tests/mcp_stdio.rs
tests/mcp_cli_tools_dynamic_stdio.rs
```

Các test này phải chạy binary thật:

```text
forgerust mcp-server --project-id <current-project>
```

Flow thật:

```text
seed global skill trong database;
seed project A skill nếu cần;
spawn `forgerust mcp-server --project-id A`;
send initialize;
send tools/call skills_discover;
assert global result appears first;
send skills_load với skill_id/checksum/revision từ discovery;
assert content trả về;
close stdin;
assert bounded EOF/no-orphan.
```

Negative cases:

```text
project B không xuất hiện;
project_id input override bị reject;
checksum sai bị reject;
revision sai bị reject;
unknown skill_id ngoài discovery result bị reject;
global snapshot load không phụ thuộc FileService project.
```

### 6.3 CLI/runtime không được giả lập

Không dùng unit test gọi trực tiếp private function để claim MCP CLI runtime PASS. Cần tách rõ:

```text
shared domain test: search/load semantics;
MCP CLI stdio spawn test: real binary + JSON-RPC;
MCP HTTP/Streamable HTTP: không test trong R1 vì chưa tích hợp application server;
vendor Claude/Codex smoke: chỉ claim khi client thật được chạy.
```

## 7. Hướng dẫn agent thực hiện toàn bộ repair

Đây là một task implementation duy nhất cho agent. Agent phải tự đọc toàn bộ plan, kiểm tra code hiện tại, sửa tất cả finding liên quan, bổ sung test và cập nhật report. Không chia thành các phase giao cho người dùng nghiệm thu từng phần.

Agent phải thực hiện liên tục:

```text
1. Đọc plan và kiểm tra lại search/load/runtime hiện tại.
2. Sửa search để không phụ thuộc cứng vào language metadata và không AND cứng query nhiều term.
3. Sửa discovery thành global-first, giữ project isolation và session binding.
4. Sửa global skill load để agent đọc được content snapshot đã ingest, không mở rộng FileService ra ngoài project.
5. Bổ sung hoặc sửa domain tests cho toàn bộ behavior trên.
6. Bổ sung hoặc sửa MCP CLI stdio runtime test bằng binary thật.
7. Chạy live-session smoke nếu MCP client/session đang hoạt động mà không restart sau mỗi tool test.
8. Chạy fresh-process tests cho startup binding và EOF/no-orphan.
9. Chạy targeted regression và các test liên quan đến MCP/skills.
10. Cập nhật trực tiếp docs/skills/repair-phase/report.md với code change, evidence, counts và blocker.
```

Agent không được dừng ở việc chỉ viết kế hoạch, chỉ sửa một finding, hoặc chỉ chạy compile. Nếu một dependency environment chặn test, agent vẫn hoàn tất phần code/test có thể thực hiện, ghi rõ BLOCKED/NOT VERIFIED trong report và không giả PASS.

Không làm trong repair phase:

```text
không xóa global rows;
không backfill metadata trực tiếp bằng SQL để che behavior;
không cho agent đọc filesystem;
không mở arbitrary path access;
không thêm embedding/LLM semantic search;
không thay đổi MCP authentication/project binding;
không claim vendor client compatibility nếu chưa smoke thật.
```

## 8. Acceptance boundary của Repair R1

R1 chỉ nghiệm thu theo MCP CLI stdio đang chạy thực tế. Không dùng HTTP/Streamable HTTP để bù evidence vì transport này chưa được tích hợp vào ForgeRust server.

Chỉ được kết luận `PASS` khi có evidence mới cho cả ba nhóm:

```text
search không phụ thuộc cứng vào language metadata;
global-first ordering đúng trong shared domain và MCP runtime;
global/project content load đúng boundary và checksum/revision guard.
```

Nếu chỉ compile hoặc unit test pass nhưng chưa spawn MCP stdio thật:

```text
MCP runtime discovery/load: NOT VERIFIED
```

Nếu database fixture hoặc runtime environment bị chặn:

```text
local domain: phân loại theo test thật;
MCP runtime: BLOCKED/NOT VERIFIED;
không dùng dữ liệu cũ để claim PASS.
```

## 9. Kết luận kế hoạch

File này là kế hoạch repair, chưa phải report nghiệm thu.

Điểm runtime cần tập trung không nằm ở một file duy nhất:

```text
contract: docs/skills/phase-5/revision-1.md
CLI stdio transport/dispatch: src/modules/mcp/server.rs
agent adapter: src/modules/skills/agent.rs
search domain: src/modules/tools/skill_search.rs
catalog visibility: src/modules/skills/repository.rs
load policy: src/modules/skills/load.rs
source boundary: src/modules/skills/source_loader.rs
real CLI stdio acceptance: tests/mcp_cli_tools_agent_spawn.rs + tests/mcp_stdio.rs
HTTP/Streamable HTTP: chưa tích hợp vào ForgeRust server, ngoài phạm vi R1
```

Kết luận hiện tại:

```text
MCP runtime tool discovery đã tồn tại và đã có đường test runtime thật.
Behavior cần repair nằm ở shared search/load semantics, sau đó phải nghiệm thu lại qua MCP stdio spawn.
Chưa sửa code và chưa sửa database trong Revision 1 này.
```
