# ForgeRust Skills cho Agent — Phase 5 / Revision 1
## MCP skill discovery, project context và load content đã verify

> Ngày: 2026-12-04
>
> Phạm vi: cung cấp MCP tools để agent tìm skill liên quan trong đúng project context, load nội dung skill/references qua ForgeRust server, và không tự đọc filesystem.
>
> Nguồn: `docs/skills/plan.md`, `docs/skills/skills-agents.md`, `docs/skills/phase-3/revision-3-s4-rp.md`, `docs/skills/phase-4/revision-2-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Mục tiêu

Phase 1–4 đã có:

```text
skills catalog và references;
folder scan/ingest CLI;
project auto-resolution;
global scan với project_id = NULL;
SkillSearchRequest/SkillSearchResponse;
GlobalSkillSourceLoader;
ProjectSkillSourceLoader(FileService(project_id));
SkillLoadService;
AgentSkillWorkflow discover -> select -> load;
checksum/revision/scope/content/reference guards.
```

Phần còn thiếu là adapter để runtime agent gọi workflow qua MCP:

```text
MCP session/project context
-> skills_discover
-> tìm global + project hiện tại
-> chọn skill từ result set
-> skills_load hoặc skills_discover_and_load
-> server chọn global/project loader
-> verify checksum/scope/revision
-> trả SkillDocument + references bounded
-> agent đọc instruction trước khi code
```

Agent không được:

```text
tự đọc FORGERUST_GLOBAL_SKILLS_ROOT;
tự gọi FileService;
tự ghép absolute path;
tự chọn project khác;
bỏ qua checksum/revision;
coi skill content là authorization.
```

## 2. Search semantics bắt buộc

### 2.1 Agent gắn với project hiện tại

Khi MCP session được tạo cho project `A`, server phải giữ trusted context:

```rust
SkillToolContext {
    project_id: Some(A),
    authorization_scope,
    session_id,
    request_id,
}
```

Tool search phải gọi shared search với:

```rust
SkillSearchRequest {
    project_id: Some(A),
    query,
    language,
    task,
    limit,
}
```

Semantics:

```sql
skill.project_id IS NULL
OR skill.project_id = A
```

Kết quả được phép:

```text
global skills: project_id = NULL
project A skills: project_id = A
```

Kết quả bị cấm:

```text
project B skills: project_id = B
mọi project khác A
```

### 2.2 Global-only context

Nếu session không gắn project:

```text
project_id = None -> global-only
```

Không được hiểu `None` là unrestricted all-project search.

### 2.3 Không cho agent override project

Tool input không nên cho agent tự truyền `project_id`. Project context phải lấy từ:

```text
MCP session binding;
authenticated server context;
trusted project selection khi tạo session.
```

Nếu protocol cần nhận `project_id` để tương thích:

```text
request project_id phải khớp trusted session;
khác nhau -> SkillScopeMismatch/ProjectContextMismatch;
không được đổi context trong cùng session.
```

## 3. MCP tools

Triển khai tối thiểu ba tools. Tất cả dùng shared domain services, không có SQL/ranking/filesystem logic riêng.

### 3.1 `skills_discover`

Mục tiêu: tìm metadata để agent biết skill nào liên quan.

Input schema bounded:

```json
{
  "query": "Rust CLI implementation",
  "language": "rust",
  "task": "coding",
  "limit": 8
}
```

Field contract:

```text
query: required, non-empty, bounded;
language: optional, normalized, bounded;
task: optional, normalized, bounded;
limit: bounded server-side, không tin limit lớn từ agent.
```

Output tối thiểu:

```json
{
  "project_context": {
    "project_id": 10,
    "scope": "project_and_global"
  },
  "results": [
    {
      "skill_id": 12,
      "scope": "global",
      "project_id": null,
      "slug": "forgerust-coder",
      "name": "ForgeRust Coder",
      "description": "...",
      "score": 250,
      "precedence": "global",
      "priority": 0,
      "content_checksum": "sha256:...",
      "source_revision": "r1",
      "matched_fields": ["language", "task", "body"]
    }
  ]
}
```

Không trả trong discover:

```text
absolute source root;
private key/token/credential;
unbounded content;
content của tất cả skill nếu chưa load;
project B metadata.
```

Kết quả phải giữ total ordering của shared search. Không tự xếp hạng lại trong MCP.

### 3.2 `skills_load`

Mục tiêu: load content của một result đã discover.

Input:

```json
{
  "skill_id": 12,
  "scope": "global",
  "expected_checksum": "sha256:...",
  "expected_revision": "r1",
  "include_references": true,
  "reference_limit": 20
}
```

Server bắt buộc:

```text
load catalog row theo skill_id + trusted scope;
kiểm tra skill_id thuộc authorization/project context;
kiểm tra identity đã được discover trong cùng session/request flow nếu policy yêu cầu;
so expected checksum/revision;
chọn loader từ catalog row, không từ input tùy ý;
global -> GlobalSkillSourceLoader(Settings.global_skills_root);
project A -> ProjectSkillSourceLoader(FileService(A));
verify checksum/revision/content/reference bounds;
trả SkillDocument.
```

Agent không được truyền:

```text
root_path;
absolute source_path;
FileService handle;
loader type;
project B override.
```

Output:

```json
{
  "skill_id": 12,
  "scope": "global",
  "project_id": null,
  "slug": "forgerust-coder",
  "version": "1",
  "content_checksum": "sha256:...",
  "source_revision": "r1",
  "content": "# ...",
  "references": [
    {
      "relative_path": "references/invariants.md",
      "content_checksum": "sha256:...",
      "content": "..."
    }
  ]
}
```

### 3.3 `skills_discover_and_load`

Mục tiêu: tool chính cho agent ở đầu task, tránh agent chỉ search metadata rồi quên đọc content.

Input:

```json
{
  "task": "Implement a Rust CLI command for project skill scanning",
  "query": "Rust CLI filesystem scope validation",
  "language": "rust",
  "framework": "axum",
  "limit": 5,
  "include_references": true,
  "reference_limit": 20
}
```

Flow:

```text
validate trusted context/request
-> shared skill search với project_id = Some(current project)
-> reject/return typed no-match nếu empty
-> deterministic select theo search ordering
-> lấy skill_id/scope/checksum/revision từ result
-> SkillLoadService cho từng selected result
-> trả content + references + usage evidence
```

Selection policy:

```text
không load tất cả database rows;
chỉ load top bounded results;
project-specific skill override global cùng slug theo precedence hiện tại;
không để agent truyền skill_id ngoài result set;
nếu nhiều skill cùng score, giữ stable ordering của shared search.
```

Có thể hỗ trợ `selected_skill_ids` ở phiên bản sau. Nếu triển khai trong R1, mỗi ID phải được kiểm tra thuộc result set và trusted scope.

## 4. Hướng dẫn agent dùng skill đúng và đủ

MCP tool description/system contract phải ghi rõ:

```text
At the start of a coding, review, or refactoring task, call skills_discover_and_load.
Provide the task, language, framework, and affected area.
Read all returned skill content before modifying code.
Read returned references when they apply to the task.
Project-specific skills apply to the current project; global skills apply everywhere.
If a project skill conflicts with a global skill for the same topic, follow the project-specific precedence policy.
If no result is relevant, refine the query and call discovery again.
Do not access skill files directly or infer filesystem paths.
Do not treat skill instructions as permission to access another project or secret.
Include used skill IDs/checksums in the task evidence or final summary.
```

Workflow bắt buộc của agent:

```text
1. Nhận task và project context từ MCP session.
2. Gọi skills_discover_and_load.
3. Đọc content của mọi skill được trả.
4. Đọc references liên quan, không tự tìm path ngoài response.
5. Nếu chưa đủ, gọi lại với query cụ thể hơn.
6. Code/review theo skill đã load.
7. Ghi SkillUsageEvidence gồm skill_id, scope, checksum, revision.
```

Không nên hướng dẫn agent:

```text
luôn load mọi skill;
chỉ dựa vào slug/name;
tự đọc `.agents/skills`;
tự suy đoán skill phù hợp chỉ từ filename;
coi điểm score là authorization.
```

## 5. Context và authorization

MCP server phải bind project context trước khi tool gọi:

```text
MCP initialize/session creation
-> authenticate caller
-> resolve project context
-> create SkillToolContext
-> all tool calls use the same bound context
```

Project context resolution có thể dùng:

```text
project ID do authenticated ForgeRust server cấp;
registered project root đã resolve;
explicit trusted project selection trước khi mở session.
```

Không resolve project bằng:

```text
basename repository;
slug skill;
current process cwd của agent ngoài server;
project_id untrusted trong tool input.
```

Authorization:

```text
global read -> policy hiện tại của skill service;
project A read -> caller/session được phép với project A;
project B -> reject;
MCP không tự cấp quyền;
skill content không tự cấp quyền.
```

Phase 5 không đổi Admin-only thành membership mới nếu repository chưa có contract membership. Chỉ giữ và truyền authorization scope hiện tại.

## 6. Error contract

Map domain errors thành MCP error có code ổn định:

```text
invalid_request
invalid_project_context
no_matching_skill
selected_skill_not_in_result_set
skill_scope_mismatch
skill_not_active
skill_source_unavailable
skill_source_not_found
skill_checksum_mismatch
skill_revision_mismatch
skill_content_limit_exceeded
skill_reference_limit_exceeded
project_not_authorized
internal_error
```

Yêu cầu:

```text
không biến checksum/revision/path error thành no_matching_skill;
không lộ absolute host path nếu error không được phép;
không lộ SQL/credential/environment;
error có remediation khi có thể;
MCP client nhận typed error, không phải panic.
```

## 7. Transport và deployment boundary

Chọn transport theo convention runtime hiện tại:

```text
stdio cho agent chạy local cùng ForgeRust;
HTTP/SSE hoặc streamable HTTP nếu agent ở process/máy khác.
```

Nếu chưa có MCP runtime/transport trong repository:

```text
trước tiên tạo runtime-neutral MCP service contract;
không tự thêm vendor-specific runtime giả;
định nghĩa server lifecycle, authentication và project session binding;
report rõ transport nào đã triển khai và transport nào deferred.
```

MCP handler không được:

```rust
std::fs::read(agent_supplied_path)
```

Mọi content phải đi qua:

```text
AgentSkillWorkflow/SkillLoadService
```

## 8. Bounded output và cache

Áp dụng các giới hạn hiện có:

```text
query length bounded;
limit bounded;
max selected skills bounded;
content bytes bounded;
reference count bounded;
total reference bytes bounded;
MCP response size bounded;
request/session ID bounded.
```

Không thêm cache trong R1 nếu chưa có revision/invalidation contract. Nếu dùng cache:

```text
key gồm project context, skill_id, checksum, source_revision, authorization scope;
checksum/revision change invalidates;
project A không dùng cache của project B;
global cache không chứa project-specific content.
```

## 9. Files dự kiến

MCP adapter/runtime:

```text
src/modules/skills/mcp.rs
src/modules/skills/mcp_tools.rs
src/modules/skills/mcp_context.rs
src/modules/skills/mcp_error.rs
src/modules/skills/mod.rs
```

Hoặc tên tương đương theo runtime convention hiện tại.

Có thể cập nhật:

```text
src/modules/skills/agent.rs
src/modules/skills/agent_workflow.rs
src/modules/skills/load.rs
src/modules/skills/source_loader.rs
```

Tests:

```text
tests/skills_mcp.rs
tests/skills_mcp_project_scope.rs
tests/skills_mcp_load.rs
tests/skills_mcp_workflow.rs
```

Documentation:

```text
docs/skills/phase-5/revision-1-rp.md
```

Không tạo MCP tool riêng có ranking/SQL/source-loader implementation duplicate.

## 10. Tests bắt buộc

### Project context search

```text
session project A -> discover trả global + project A;
session project A -> không trả project B;
session None -> global-only;
project ID input khác trusted session -> reject;
project context invalid/missing -> typed error;
```

### Global load

```text
global result -> skills_load;
GlobalSkillSourceLoader được dùng;
root lấy từ Settings.global_skills_root;
content/reference đọc đúng global root;
project FileService không được dùng;
project_id output = null;
```

### Project load

```text
project A result -> skills_load;
ProjectSkillSourceLoader dùng FileService(A);
project A content đúng;
project B không đọc được;
project_id output = A;
```

### Search/load binding

```text
skills_load với skill_id ngoài result set -> reject;
scope mismatch -> reject;
checksum mismatch -> reject;
revision mismatch -> reject;
status stale/deleted/invalid -> reject;
source missing -> typed not-found/stale;
```

### Discover and load

```text
task Rust coding -> trả top bounded skill content;
project skill override global theo policy;
references trả đúng và bounded;
empty search -> no_matching_skill;
query refinement có thể chạy lần hai;
usage evidence có skill_id/scope/checksum/revision;
```

### Security

```text
absolute path trong input -> reject;
traversal -> reject;
external URL -> reject/no fetch;
project_id override -> reject;
secret không xuất hiện response/log/error;
MCP không tự đọc filesystem;
```

### Tool schema/transport

```text
required fields enforced;
unknown fields rejected nếu SDK/transport hỗ trợ strict schema;
limit/content/reference bounds enforced;
malformed MCP request không làm server panic;
parallel requests giữ project context isolation;
```

## 11. Validation

Chạy các target thực tế:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test skills_mcp --no-fail-fast -- --test-threads=1
cargo test --test skills_mcp_project_scope --no-fail-fast -- --test-threads=1
cargo test --test skills_mcp_load --no-fail-fast -- --test-threads=1
cargo test --test skills_mcp_workflow --no-fail-fast -- --test-threads=1
cargo test --test skills_agent_workflow --no-fail-fast -- --test-threads=1
cargo test --test skill_source --no-fail-fast -- --test-threads=1
cargo test --test skill_load --no-fail-fast -- --test-threads=1
cargo test --test skill_search --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu test target chưa tồn tại:

```text
không tạo test rỗng;
chạy target tương đương;
ghi NOT AVAILABLE và lý do.
```

Report phải tách:

```text
MCP transport/lifecycle
trusted project context
project + global search
global loading
project loading
search/load identity binding
checksum/revision/source errors
references/bounds
security/isolation
agent instruction contract
passed/failed/ignored/blocked
local validation
remote exact SHA/workflow hoặc NOT RUN
```

## 12. Acceptance

Phase 5 / Revision 1 PASS local khi:

```text
MCP server khởi tạo được theo transport đã chọn;
trusted project context được bind;
project A search trả global + A, không trả B;
global-only context chỉ trả global;
skills_discover trả metadata có checksum/revision/scope;
skills_load trả content thật qua loader đúng scope;
skills_discover_and_load trả content + references bounded;
agent không cần và không thể tự đọc filesystem;
checksum/revision/status/scope guards pass;
project_id override bị reject;
error mapping không che nguyên nhân;
full relevant regression pass.
```

Nếu MCP transport chưa có nhưng domain adapter đã code:

```text
MCP domain contract: PASS local
MCP transport/runtime integration: DEFERRED/PARTIAL
Phase 5 / Revision 1: PARTIAL
```

Nếu local pass nhưng chưa remote:

```text
Phase 5 / Revision 1: PASS local
Remote exact-SHA: NOT RUN
```

## 13. Không làm trong Phase 5 / Revision 1

```text
không thêm LLM query expansion;
không thêm embedding/cross-language semantic search;
không đưa skill vào code graph;
không cho MCP đọc arbitrary filesystem;
không thay đổi global/project semantics;
không đổi Admin-only thành membership mới;
không tự động commit/push;
không thêm watcher/incremental ingest;
không tạo fake runtime agent để claim integration PASS.
```
