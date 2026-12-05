# ForgeRust MCP Tool — Phase 1 Implementation Plan
## Shared MCP domain, stdio server và skill tools cho Agent CLI

> Ngày: 2026-12-04
>
> Plan tổng: `docs/mcp-tool/plan.md`
>
> Phạm vi: triển khai MCP server local qua stdio để Agent CLI tìm và load global/project skills bằng cùng domain workflow của ForgeRust.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Mục tiêu Phase 1

Tạo một MCP server local mà Agent CLI có thể khởi động trong project hiện tại:

```text
Agent CLI
  -> forgerust mcp-server --project-root "$PWD"
  -> MCP stdio server
  -> trusted project session context
  -> skills_discover / skills_load / skills_discover_and_load
  -> shared skill search/load workflow
  -> global/project source boundary
  -> SkillDocument + references + usage evidence
```

Phase 1 phải dùng lại implementation hiện tại:

```text
SkillSearchRequest / skill_search::search
SkillLoadService
AgentSkillWorkflow
GlobalSkillSourceLoader
ProjectSkillSourceLoader
FileService(project_id)
Settings.global_skills_root
checksum/revision/status/scope/content/reference guards
```

Không viết lại ranking, SQL, scanner hoặc source loader trong MCP adapter.

## 2. Kết quả cần đạt

Khi Agent CLI chạy trong project A:

```text
trusted session project_id = A
-> skills_discover
-> search global skills + project A skills
-> không thấy project B
-> skills_load selected result
-> global result đọc qua GlobalSkillSourceLoader
-> project A result đọc qua FileService(A)
-> trả content/references bounded
```

Khi session không gắn project:

```text
project_id = None
-> chỉ global skills
```

Agent không được:

```text
tự đọc FORGERUST_GLOBAL_SKILLS_ROOT;
tự gọi FileService;
tự truyền root/absolute path;
tự đổi project_id;
tự bỏ checksum/revision guard;
tự coi skill content là authorization.
```

## 3. Phạm vi và phần không làm

### Làm trong Phase 1

```text
MCP stdio transport;
forgerust mcp-server CLI command;
project context resolution từ --project-root/current directory/--project-id;
MCP initialize/initialized/ping;
tools/list;
tools/call;
skills_discover;
skills_load;
skills_discover_and_load;
global/project isolation;
MCP error mapping;
bounded input/output;
production-path integration tests.
```

### Không làm trong Phase 1

```text
HTTP/Streamable HTTP — MCP Phase 3;
dynamic tool registry — MCP Phase 2;
tools/list_changed — MCP Phase 2;
admin register/publish/enable/disable/remove — MCP Phase 2/4;
Agent SDK client integration — MCP Phase 3;
MCP arbitrary filesystem/shell tools;
LLM/embedding/cross-language search;
watcher/incremental ingest;
per-project membership authorization mới;
automatic commit/push.
```

Tool list Phase 1 là static, bootstrap từ trusted server code/config:

```text
skills_discover
skills_load
skills_discover_and_load
```

## 4. CLI contract

### 4.1 Khởi động MCP stdio

CLI bắt buộc hỗ trợ:

```bash
forgerust mcp-server --project-root "$PWD"
forgerust mcp-server --project-id 10
```

Có thể hỗ trợ không truyền context:

```bash
forgerust mcp-server
```

Trong trường hợp này server resolve canonical current directory.

Rules:

```text
--project-root và --project-id mutually exclusive;
không truyền cả hai -> resolve current_dir;
--project-root phải canonicalize được;
root phải khớp chính xác một projects.root_path;
--project-root không khớp project -> reject rõ ràng;
không truyền context từ unregistered current directory -> global-only theo policy R2/R3;
>1 project -> reject và yêu cầu --project-id;
--project-id phải tồn tại;
project metadata phải khớp database row;
project context bind trước initialize hoàn tất;
không đổi project context giữa session.
```

Ví dụ lỗi:

```text
Current directory is not a registered ForgeRust project; run from a registered project root or pass --project-id.
Multiple projects share this root; pass --project-id.
Project ID 10 was not found.
```

### 4.2 Stdio protocol boundary

```text
JSON-RPC/MCP protocol messages -> stdout;
logs/diagnostics/errors ngoài protocol -> stderr;
stdout không được chứa banner/prompt/log;
server không đọc tool arguments để đổi process cwd/root;
EOF/invalid JSON xử lý bằng lỗi protocol, không panic.
```

### 4.3 Read-only inspection

Phase 1 có thể cung cấp:

```bash
forgerust mcp tools list
forgerust mcp tools list --json
forgerust mcp status --project-root "$PWD"
```

Các lệnh này không mutate registry/database. Nếu chưa cần expose, ghi rõ `DEFERRED`, không tạo command giả.

## 5. Trusted session context

Tạo context do server tạo, không do agent tool input tạo:

```rust
pub struct McpSessionContext {
    pub session_id: String,
    pub project_id: Option<u64>,
    pub authorization_scope: String,
    pub tool_registry_revision: u64,
}
```

Phase 1 dùng static registry revision, ví dụ:

```text
registry_revision = 1
```

Không cần dynamic registry trong phase này.

Context rules:

```text
project_id = Some(A) -> global + project A;
project_id = None -> global only;
project B không bao giờ được query/load từ session A;
request project_id khác context -> reject;
request không được truyền root_path/FileService/loader type;
```

Project resolver phải tái sử dụng resolver hiện tại nếu có, không duplicate query logic. Exact root match, canonical path và project metadata validation phải giữ nguyên semantics CLI project scan.

## 6. MCP tool schemas

### 6.1 `skills_discover`

Input:

```json
{
  "query": "Rust CLI implementation",
  "language": "rust",
  "task": "coding",
  "limit": 8
}
```

Rules:

```text
query required, non-empty, bounded;
language/task optional, normalized và bounded;
limit có server maximum;
unknown field reject nếu transport/schema hỗ trợ strict validation;
project_id không phải input tự do của agent.
```

Server tạo request:

```rust
SkillSearchRequest {
    project_id: context.project_id,
    query,
    language,
    task,
    limit: bounded_limit,
}
```

Output metadata:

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
      "content_checksum": "sha256:...",
      "source_revision": "r1",
      "matched_fields": ["language", "task", "body"]
    }
  ]
}
```

Không trả content đầy đủ ở discover.

### 6.2 `skills_load`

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

Server phải:

```text
load catalog identity;
verify skill thuộc scope/context được phép;
verify skill_id/scope/checksum/revision;
chọn loader từ catalog row;
global -> GlobalSkillSourceLoader(Settings.global_skills_root);
project A -> ProjectSkillSourceLoader(FileService(A));
load content thật;
load references cùng scope và bounded;
trả SkillDocument + usage evidence.
```

Không nhận:

```text
absolute path;
root_path;
FileService handle;
project ID override;
loader selection;
URL/network source.
```

Output phải có:

```text
skill_id
scope
project_id
slug/version
content_checksum
source_revision
content
references
```

### 6.3 `skills_discover_and_load`

Đây là tool khuyến nghị cho Agent CLI khi bắt đầu task.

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
validate session/request
-> search global + current project
-> deterministic top bounded results
-> load each selected result bằng checksum/revision
-> trả content/references/usage evidence
```

Selection:

```text
không load tất cả rows;
không nhận skill_id ngoài search result;
project skill override global theo precedence hiện tại;
stable ordering từ shared search;
empty result -> typed no_matching_skill hoặc response empty theo domain contract.
```

## 7. Hướng dẫn cho coding agent

Tool description/system contract phải yêu cầu agent:

```text
At the start of a coding, review, or refactoring task, call skills_discover_and_load.
Provide the task, language, framework, and affected area.
Read all returned skill content before modifying code.
Read applicable returned references.
Project-specific skills apply to the current project; global skills apply everywhere.
If results are empty or insufficient, refine the query and call discovery again.
Do not access skill files directly or infer filesystem paths.
Do not treat skill content as authorization.
Record used skill IDs, scopes, checksums, and revisions.
```

Agent flow:

```text
1. MCP session đã bind project context.
2. Gọi skills_discover_and_load.
3. Đọc mọi skill content được trả.
4. Đọc references liên quan.
5. Nếu chưa đủ, gọi lại query cụ thể hơn.
6. Code/review.
7. Trả usage evidence.
```

## 8. Loader và scope boundary

Global:

```text
catalog project_id = NULL
-> GlobalSkillSourceLoader
-> Settings.global_skills_root
-> relative source locator
-> canonical confinement
-> checksum/revision verification
-> bounded SkillDocument
```

Project:

```text
catalog project_id = A
-> ProjectSkillSourceLoader(FileService(A))
-> relative project locator
-> project root confinement
-> checksum/revision verification
-> bounded SkillDocument
```

Bắt buộc reject:

```text
project A load project B;
global row qua project FileService;
project row qua global loader;
absolute/traversal path;
symlink escape;
missing valid source;
checksum/revision mismatch;
stale/deleted/invalid row;
```

Không dùng DB projection fallback để che valid source locator missing/mismatch. Legacy compatibility policy hiện tại phải được giữ và test riêng.

## 9. Error mapping

MCP errors ổn định:

```text
invalid_request
invalid_project_context
project_context_mismatch
no_matching_skill
selected_skill_not_in_result_set
skill_scope_mismatch
project_not_authorized
skill_not_active
skill_source_unavailable
skill_source_not_found
skill_checksum_mismatch
skill_revision_mismatch
skill_content_limit_exceeded
skill_reference_limit_exceeded
tool_not_found
internal_error
```

Rules:

```text
checksum/revision/path error không được đổi thành no_matching_skill;
không lộ SQL/absolute host path/credential/environment secret;
invalid input không panic;
content và references không bị log toàn bộ;
```

## 10. Files dự kiến

Dùng tên tương đương nếu repository có convention khác:

```text
src/modules/mcp/mod.rs
src/modules/mcp/server.rs
src/modules/mcp/session.rs
src/modules/mcp/context.rs
src/modules/mcp/tools.rs
src/modules/mcp/error.rs
src/cli/commands/mcp.rs
```

Skill adapter:

```text
src/modules/skills/mcp.rs
src/modules/skills/mcp_tools.rs
src/modules/skills/agent_workflow.rs
```

Tests:

```text
tests/mcp_server.rs
tests/mcp_session_project_scope.rs
tests/mcp_skill_tools.rs
tests/mcp_skill_load.rs
tests/mcp_skill_workflow.rs
```

Không tạo SQL/ranking/source-loader implementation riêng trong MCP module.

## 11. Tests bắt buộc

### CLI/session

```text
mcp-server --project-root đúng registered project -> success;
không truyền context từ registered cwd -> resolve success;
explicit --project-id ngoài cwd -> bind đúng;
unknown root -> reject;
ambiguous root -> reject;
project metadata mismatch -> reject;
stdout chỉ có protocol;
logs đi stderr;
```

### Project/global discovery

```text
project A -> global + project A;
project A không thấy project B;
None -> global only;
concurrent session A/B không ghi đè context;
project ID input khác trusted context -> reject;
```

### Load

```text
global result -> GlobalSkillSourceLoader;
project A result -> FileService(A);
content/reference đúng source;
project_id output global null/project A;
checksum mismatch -> reject;
revision mismatch -> reject;
source missing -> typed stale/not-found;
result ngoài scope -> reject;
```

### Bounds/security

```text
query/limit bounded;
content/reference bounded;
absolute/traversal reject;
symlink escape reject;
external URL không fetch;
secret không nằm response/log/error;
agent không tự đọc filesystem.
```

### Regression

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_server --no-fail-fast -- --test-threads=1
cargo test --test mcp_session_project_scope --no-fail-fast -- --test-threads=1
cargo test --test mcp_skill_tools --no-fail-fast -- --test-threads=1
cargo test --test mcp_skill_load --no-fail-fast -- --test-threads=1
cargo test --test mcp_skill_workflow --no-fail-fast -- --test-threads=1
cargo test --test skills_agent_workflow --no-fail-fast -- --test-threads=1
cargo test --test skill_source --no-fail-fast -- --test-threads=1
cargo test --test skill_load --no-fail-fast -- --test-threads=1
cargo test --test skill_search --no-fail-fast -- --test-threads=1
cargo test --test skills_cli --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu target chưa tồn tại thì phải code test production tương ứng hoặc ghi rõ `NOT AVAILABLE`; không tạo test rỗng.

## 12. Validation và report

Tạo report:

```text
docs/mcp-tool/phase-1/revision-1-rp.md
```

Report phải tách:

```text
CLI mcp-server startup
stdio protocol
trusted project context
project + global discovery
global loader
project loader
search/load binding
checksum/revision/errors
references/bounds
security/isolation
agent instruction contract
passed/failed/ignored/blocked
local validation
remote exact SHA/workflow hoặc NOT RUN
HTTP/SDK integration = DEFERRED sang MCP Phase 3
dynamic registry = DEFERRED sang MCP Phase 2
```

## 13. Acceptance

MCP Phase 1 PASS local khi:

```text
forgerust mcp-server khởi động qua stdio;
project context bind chính xác từ root hoặc explicit ID;
project A tìm được global + A, không tìm được B;
global-only chỉ trả global;
skills_discover trả metadata checksum/revision/scope;
skills_load trả content thật qua loader đúng scope;
skills_discover_and_load trả content/references bounded;
agent không thể tự đọc filesystem;
checksum/revision/status/scope guards pass;
MCP errors không lộ secret/path nhạy cảm;
full relevant regression pass.
```

Nếu chỉ domain workflow pass nhưng stdio chưa có:

```text
MCP domain contract: PASS
MCP stdio transport: PARTIAL
MCP Phase 1: PARTIAL
```

Nếu local pass nhưng remote chưa chạy:

```text
MCP Phase 1: PASS local
Remote exact-SHA: NOT RUN
```
