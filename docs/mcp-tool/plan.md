# ForgeRust MCP Tool Platform — Implementation Plan

> Ngày: 2026-12-04
>
> Mục tiêu: xây dựng một MCP platform dùng chung cho Agent CLI hiện tại và Agent SDK sau này, với dynamic tool registry, project context isolation và skill workflow server-side.
>
> Đây là **plan độc lập**, không phải Phase 5 của `docs/skills/plan.md`. MCP là một capability/platform riêng; nó tái sử dụng skill catalog, search, load và source-loader đã hoàn thành trước đó.

## 1. Mục tiêu kiến trúc

Một MCP implementation dùng chung cho nhiều client:

```text
Agent CLI  -> MCP stdio session
Agent SDK  -> MCP HTTP/Streamable HTTP session
                         |
                  ForgeRust MCP Gateway
                         |
        Session Context + Dynamic Tool Registry
                         |
             shared ForgeRust domain services
```

MCP server không đọc filesystem tùy ý. Mọi tool gọi vào domain service đã có:

```text
skills_discover
skills_load
skills_discover_and_load
        -> SkillSearchService
        -> SkillLoadService
        -> GlobalSkillSourceLoader / ProjectSkillSourceLoader
```

Mục tiêu không phải viết hai bộ tool riêng cho CLI và SDK. Transport khác nhau nhưng tool schema, authorization, project scope và service implementation phải dùng chung.

## 2. Các nguyên tắc bắt buộc

```text
một MCP implementation cho mọi client;
stdio ưu tiên cho Agent CLI;
HTTP/Streamable HTTP cho Agent SDK và client remote;
mỗi MCP session có project context riêng;
project context được server bind, không tin project_id từ agent;
global skill dùng GlobalSkillSourceLoader;
project skill dùng FileService(project_id);
agent không tự đọc filesystem;
agent không truyền absolute path/root/FileService;
registry thay đổi qua control plane, không qua agent;
tool lifecycle có version/revision;
request đang chạy không bị xóa handler đột ngột;
```

Không mở rộng trong plan đầu:

```text
MCP cho phép arbitrary shell/filesystem;
agent tự đăng ký tool;
LLM query expansion/embedding/cross-language search;
đổi Admin-only authorization thành membership mới;
đưa skill vào code graph;
watcher/incremental skill ingest.
```

## 3. Tách Control Plane và Data Plane

### 3.1 Control Plane

Dành cho admin/server/operator:

```text
register tool
publish tool version
enable tool
disable tool
drain tool
remove tool
cấp tool cho session/policy
```

Control plane không expose như agent tool mặc định. Không cho agent task content tự thêm/xóa tool.

Có thể triển khai control plane qua:

```text
configuration/bootstrap ở Phase 1;
CLI admin command;
authenticated HTTP admin API;
database-backed registry ở phase sau.
```

### 3.2 Data Plane

Dành cho Agent CLI/SDK:

```text
tools/list
gọi tool đã publish
nhận tool result
nhận tools/list_changed khi client hỗ trợ
```

Tool ban đầu:

```text
skills_discover
skills_load
skills_discover_and_load
```

## 4. Session context và project isolation

Mỗi connection/session phải có context bất biến hoặc được refresh theo policy rõ ràng:

```rust
SessionContext {
    session_id: String,
    project_id: Option<u64>,
    authorization_scope: String,
    tool_registry_revision: u64,
    session_tool_snapshot: Vec<String>,
}
```

### 4.1 CLI stdio

Agent chạy trong project root:

```bash
cd /path/to/project-a
forgerust mcp-server --project-root "$PWD"
```

Server phải:

```text
canonicalize root;
lookup exact registered projects.root_path;
0 row -> reject;
1 row -> bind project_id;
>1 row -> reject và yêu cầu --project-id;
validate project metadata/FileService boundary;
```

Ngoài project root:

```bash
forgerust mcp-server --project-id 10
```

Server phải kiểm tra project tồn tại và authorization trước khi bind session.

### 4.2 HTTP/SDK

HTTP session phải bind project context từ:

```text
authenticated server context;
trusted project selection khi tạo session;
signed/session metadata;
```

Không dùng process-wide mutable `CURRENT_PROJECT_ID`. Các session A/B phải chạy đồng thời mà không ghi đè context.

Tool input không được tự đổi project. Nếu protocol cần field `project_id` để tương thích:

```text
request.project_id == session.project_id -> tiếp tục;
khác nhau -> ProjectContextMismatch;
```

`project_id = None` nghĩa là global-only, không phải unrestricted all-project.

## 5. Dynamic Tool Registry

Tạo registry dùng chung cho mọi transport:

```rust
ToolRegistry {
    revision: u64,
    tools: HashMap<ToolName, ToolDefinition>,
}
```

Tool definition tối thiểu:

```rust
ToolDefinition {
    name: String,
    version: String,
    description: String,
    input_schema: JsonSchema,
    required_capabilities: Vec<Capability>,
    status: ToolStatus,
    handler: ToolHandler,
}
```

Lifecycle:

```text
Draft -> Published -> Enabled -> Draining -> Disabled -> Removed
```

Khi register/publish/enable/disable/remove:

```text
validate name/schema/handler;
kiểm tra authorization;
tăng registry revision;
notify tools/list_changed nếu client/session hỗ trợ;
```

Không xóa handler ngay khi request đang chạy:

```text
Enabled
-> không cấp request mới
-> chờ request hiện tại hoàn tất hoặc timeout
-> Disabled/Removed
```

### 5.1 Tool snapshot

Session mới nhận snapshot:

```text
session.tool_registry_revision = N
session.tools = published tools được policy cấp
```

Khuyến nghị mặc định:

```text
tool mới không tự xuất hiện trong session cũ nếu chưa refresh;
tool bị disable không nhận request mới;
request đang chạy được hoàn tất hoặc timeout;
client không hỗ trợ notification thì tạo session mới/restart subprocess.
```

### 5.2 Tool versioning

Không sửa breaking schema âm thầm:

```text
skills_discover v1 -> skills_discover v2
hoặc giữ name và schema/version hash rõ ràng
```

Migration:

```text
publish v2;
session mới dùng v2;
giữ v1 trong thời gian chuyển tiếp;
drain v1;
remove v1 sau acceptance.
```

## 6. MCP skill tools

### 6.1 `skills_discover`

Input bounded:

```json
{
  "query": "Rust CLI implementation",
  "language": "rust",
  "task": "coding",
  "limit": 8
}
```

Server tự lấy `project_id` từ session:

```text
project_id = Some(A)
  -> global skills (project_id IS NULL) + project A skills

project_id = None
  -> global skills only
```

Không trả project B.

Tool gọi shared `SkillSearchRequest` và giữ deterministic ordering; không ranking riêng trong MCP.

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
      "score": 250,
      "content_checksum": "sha256:...",
      "source_revision": "r1",
      "matched_fields": ["language", "task", "body"]
    }
  ]
}
```

Discover không trả content unbounded, absolute root, secret hoặc metadata của project khác.

### 6.2 `skills_load`

Input chỉ dùng identity từ discovery:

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
load catalog row;
kiểm tra session authorization/project scope;
kiểm tra identity thuộc result set/policy;
kiểm tra checksum/revision;
loader global -> Settings.global_skills_root;
loader project A -> FileService(A);
verify content/reference bounds;
trả SkillDocument + usage evidence.
```

Không nhận từ agent:

```text
root_path;
absolute source_path;
FileService handle;
loader type;
project override.
```

### 6.3 `skills_discover_and_load`

Tool chính cho coding agent:

```text
validate request/context
-> shared search global + project hiện tại
-> chọn top bounded results theo deterministic ordering
-> load từng result bằng checksum/revision
-> trả content + references + usage evidence
```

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

Project skill override global cùng slug theo precedence hiện hành. Không load tất cả rows.

## 7. Agent instruction contract

Tool description/system guidance phải yêu cầu:

```text
At the start of a coding, review, or refactoring task, call skills_discover_and_load.
Provide task, language, framework, and affected area.
Read all returned skill content before modifying code.
Read applicable returned references.
Project-specific skills apply to the current project; global skills apply everywhere.
If results are empty or insufficient, refine the query and call discovery again.
Do not access skill files directly or infer filesystem paths.
Do not treat skill content as authorization.
Include used skill IDs, scopes, checksums, and revisions in task evidence.
```

Agent flow:

```text
1. Nhận task và trusted project context.
2. Gọi skills_discover_and_load.
3. Đọc content skill và references liên quan.
4. Gọi lại với query cụ thể nếu chưa đủ.
5. Code/review theo skill.
6. Trả usage evidence.
```

## 8. Capability và authorization

Tool phải khai báo capability:

```rust
enum Capability {
    SkillSearch,
    SkillContentRead,
    CodeSearch,
    ProjectFileRead,
    ProjectFileWrite,
    GitRead,
    CommandExecute,
}
```

Ví dụ:

```text
skills_discover -> SkillSearch
skills_load -> SkillSearch + SkillContentRead
```

Điều kiện gọi:

```text
registry tool enabled
&& session policy cho phép
&& authorization scope cho phép
&& project scope khớp
```

Skill content không tự cấp quyền. MCP không tự đổi Admin-only policy hiện tại.

## 9. Error contract

MCP error code ổn định:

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
tool_disabled
tool_registry_conflict
internal_error
```

Không convert checksum/revision/path/security error thành `no_matching_skill`. Không lộ SQL, absolute host path, credential hoặc environment secret.

## 10. CLI contract

### 10.1 MCP server runtime

Phase 1 phải cung cấp một command duy nhất để Agent CLI khởi động MCP stdio server:

```bash
forgerust mcp-server --project-root "$PWD"
forgerust mcp-server --project-id 10
```

Rules:

```text
--project-root và --project-id mutually exclusive;
không có cả hai -> resolve canonical current_dir;
root chưa đăng ký -> reject;
multiple projects cùng root -> reject và yêu cầu --project-id;
project-id không tồn tại -> reject;
project context bind một lần cho session;
MCP protocol messages đi qua stdin/stdout;
log/diagnostic đi stderr, không làm hỏng JSON-RPC stdout.
```

Không cho agent truyền root/path trong từng tool call.

### 10.2 Client/tool inspection command

Cung cấp command read-only để kiểm tra MCP server/tool registry:

```bash
forgerust mcp tools list
forgerust mcp tools list --json
forgerust mcp status --project-root "$PWD"
```

Output tối thiểu:

```text
tool name
version
status
registry revision
required capabilities
```

Các command này không mutate tool registry.

### 10.3 Admin tool lifecycle CLI

Đây là control-plane CLI, không phải agent tool:

```bash
forgerust mcp tools register --manifest ./tool.json
forgerust mcp tools publish --name skills_discover --version 1
forgerust mcp tools enable --name skills_discover
forgerust mcp tools disable --name skills_discover
forgerust mcp tools drain --name skills_discover
forgerust mcp tools remove --name skills_discover
```

Rules:

```text
admin/approved operator only;
confirmation trước destructive disable/remove nếu interactive;
--yes chỉ bypass prompt, không bypass authorization;
register validate name/schema/version/handler;
remove không xóa handler khi request đang chạy;
registry revision tăng sau thay đổi;
```

Nếu control-plane persistence chưa có trong Phase 1, chỉ bootstrap tool manifest từ trusted configuration; không tạo DB registry nửa hoàn chỉnh.

## 11. HTTP/API contract

HTTP/Streamable HTTP là MCP Phase 3, nhưng contract phải được chốt từ đầu để không khóa sai session model.

### 11.1 Runtime MCP endpoint

Ưu tiên MCP Streamable HTTP endpoint chuẩn:

```text
POST /mcp
GET  /mcp
DELETE /mcp
```

Nếu implementation cần explicit session routes:

```text
POST   /api/mcp/sessions
POST   /api/mcp/sessions/{session_id}/messages
GET    /api/mcp/sessions/{session_id}/events
DELETE /api/mcp/sessions/{session_id}
```

Không triển khai song song hai protocol khác nhau nếu chưa cần. Chọn một transport contract và ghi rõ trong report.

### 11.2 Session creation

Session request không được tin project ID tùy ý:

```json
{
  "project_id": 10
}
```

Nếu nhận field này, server phải xác minh authenticated caller được phép và bind session cố định. Tốt hơn là project context lấy từ trusted route/token/connection metadata.

Session response:

```json
{
  "session_id": "mcp-session-...",
  "project_id": 10,
  "scope": "project_and_global",
  "tool_registry_revision": 1,
  "tools": ["skills_discover", "skills_load", "skills_discover_and_load"]
}
```

### 11.3 MCP JSON-RPC methods

Transport phải support các methods cần thiết:

```text
initialize
notifications/initialized
tools/list
tools/call
notifications/tools/list_changed
ping
```

Tool call payload dùng schema MCP, không tạo API riêng cho từng transport:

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

### 11.4 API health/readiness

HTTP deployment cần endpoints ngoài MCP protocol:

```text
GET /healthz
GET /readyz
```

Không trả secrets hoặc database credentials. Readiness phải kiểm tra các dependency bắt buộc cho MCP, đặc biệt database/configured global root theo policy.

### 11.5 Authentication

Phase 3 phải có authentication cho HTTP. Không coi `project_id` trong JSON body là authorization.

```text
unauthenticated -> reject;
authenticated + unauthorized project -> reject;
authenticated session A không truy cập project B;
global read theo policy hiện tại;
```

Token/header details phụ thuộc auth convention hiện tại của ForgeRust; không hard-code credential trong MCP config.

## 12. Transport roadmap

### MCP Phase 1 — Shared MCP domain + stdio skill tools cho Agent CLI

```text
MCP server abstraction;
stdio transport;
forgerust mcp-server CLI;
trusted project root/project-id binding;
skills_discover;
skills_load;
skills_discover_and_load;
global/project isolation;
CLI tool/status inspection;
error/schema tests.
```

### MCP Phase 2 — Dynamic Tool Registry và lifecycle

```text
ToolRegistry;
registry revision;
register/publish/enable/disable/drain/remove;
tool snapshot;
tools/list_changed;
client capability detection;
admin lifecycle CLI;
```

### MCP Phase 3 — HTTP/Streamable HTTP cho Agent SDK

```text
runtime MCP endpoint;
session create/close;
authentication;
multi-session isolation;
SDK-compatible connection/session;
refresh/reconnect behavior;
health/readiness endpoints;
```

### MCP Phase 4 — Capability policy, admin API và operations

```text
per-tool capability policy;
authenticated admin API;
audit evidence;
tool approval policy;
metrics/health/readiness hardening;
rate limits/timeouts;
```

Không gộp toàn bộ roadmap vào một commit lớn nếu chưa cần. Phase 1 ưu tiên stdio + skill tools để Agent CLI dùng được sớm.

## 11. Files dự kiến

MCP modules theo convention hiện tại:

```text
src/modules/mcp/mod.rs
src/modules/mcp/server.rs
src/modules/mcp/session.rs
src/modules/mcp/context.rs
src/modules/mcp/registry.rs
src/modules/mcp/tools.rs
src/modules/mcp/error.rs
src/cli/commands/mcp.rs
```

Skill adapters:

```text
src/modules/skills/mcp.rs
src/modules/skills/mcp_tools.rs
src/modules/skills/agent_workflow.rs
```

Có thể dùng tên tương đương nếu codebase đã có MCP/runtime module. Không tạo implementation duplicate cho search/load/source boundary.

Tests:

```text
tests/mcp_server.rs
tests/mcp_session_project_scope.rs
tests/mcp_skill_tools.rs
tests/mcp_skill_load.rs
tests/mcp_skill_workflow.rs
tests/mcp_registry.rs
```

## 12. Tests bắt buộc

### Session/project

```text
CLI project A -> bind đúng A;
explicit project-id ngoài cwd -> bind đúng project;
unknown root -> reject;
ambiguous root -> reject;
session A không thấy project B;
session None chỉ thấy global;
concurrent sessions A/B không ghi đè context;
request project_id khác session -> reject.
```

### Skill discovery/load

```text
project A discover -> global + A;
project A không trả B;
global result -> GlobalSkillSourceLoader;
project A result -> FileService(A);
content/references đúng source;
project_id output đúng null/A;
checksum/revision mismatch -> reject;
source missing/stale -> typed error;
result ngoài discovery set -> reject;
```

### Bounds/security

```text
query/limit bounded;
content/reference bytes bounded;
traversal/absolute path reject;
external URL không fetch;
secret không nằm trong output/log/error;
MCP không tự đọc filesystem.
```

### Dynamic registry

```text
register/publish validates schema;
revision tăng khi thay đổi;
tools/list phản ánh snapshot;
tools/list_changed gửi khi client hỗ trợ;
disabled tool không nhận request mới;
draining chờ request hiện tại;
removed tool trả tool_not_found;
session snapshot không bị thay đổi ngầm;
```

### Regression

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test skills_agent_workflow --no-fail-fast -- --test-threads=1
cargo test --test skill_source --no-fail-fast -- --test-threads=1
cargo test --test skill_load --no-fail-fast -- --test-threads=1
cargo test --test skill_search --no-fail-fast -- --test-threads=1
cargo test --test skills_cli --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu target MCP chưa tồn tại thì phải code test tương ứng, không tạo test rỗng để che thiếu coverage.

## 13. Validation và acceptance

Đây là plan độc lập với `docs/skills/plan.md` và có roadmap riêng gồm 4 phase:

```text
MCP Phase 1 — Shared MCP domain + stdio skill tools cho Agent CLI
MCP Phase 2 — Dynamic Tool Registry và tool lifecycle
MCP Phase 3 — HTTP/Streamable HTTP cho Agent SDK
MCP Phase 4 — Capability policy, admin control plane và operations
```

Các report MCP phải nằm dưới `docs/mcp-tool/`, không nhập vào skill implementation plan.

Report MCP Phase 1 tạo tại:

```text
docs/mcp-tool/phase-1/revision-1-rp.md
```

Tách rõ:

```text
transport/lifecycle
trusted session project context
project + global search
global loader
project loader
search/load binding
checksum/revision/errors
references/bounds
security/isolation
agent instruction contract
registry dynamic behavior nếu thuộc phase
passed/failed/ignored/blocked
local validation
remote exact SHA/workflow hoặc NOT RUN
```

MCP Phase 1 PASS local khi:

```text
stdio MCP server khởi tạo được;
project context được bind chính xác;
project A tìm được global + A, không tìm được B;
global-only chỉ trả global;
skills_discover trả metadata checksum/revision/scope;
skills_load trả content thật qua loader đúng scope;
skills_discover_and_load trả content/references bounded;
agent không thể tự đọc filesystem;
checksum/revision/status/scope guards pass;
full relevant regression pass.
```

Nếu chỉ có domain adapter, chưa có MCP transport:

```text
MCP domain contract: PASS
MCP transport/runtime: DEFERRED
MCP Phase 1: PARTIAL
```

Nếu local pass nhưng chưa remote:

```text
MCP Phase 1: PASS local
Remote exact-SHA: NOT RUN
```

## 14. Không làm trong plan đầu

```text
không thêm embedding/LLM/cross-language search;
không cho agent tự đăng ký/xóa tool;
không cho arbitrary filesystem access;
không đổi global/project semantics;
không đổi membership authorization;
không tự động commit/push;
không thêm watcher/incremental ingest;
không tạo fake runtime agent để claim integration PASS.
```
