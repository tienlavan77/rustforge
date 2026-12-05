# ForgeRust MCP Tool — Phase 1 / Revision 8
## Hướng dẫn CODE Dynamic Tool Registry và lifecycle cho MCP Phase 2

> Ngày: 2026-12-04
>
> Nguồn: `docs/mcp-tool/phase-1/revision-7-rp.md`, `docs/mcp-tool/plan.md`, `docs/mcp-tool/phase-1/plan.md`.
>
> Đây là **coding revision**, không phải revision báo cáo closeout. Codex phải sửa code, thêm tests và tạo report implementation.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Sửa phạm vi

R7 chỉ đóng Phase 1 và handoff. R8 bắt đầu code phần đã defer:

```text
Dynamic ToolRegistry
registry revision
ToolDefinition/version/schema hash
per-session tool snapshot
tool lifecycle
admin/operator mutation boundary
tools/list_changed
```

Không làm:

```text
HTTP/Streamable HTTP/Agent SDK — MCP Phase 3;
capability policy hoàn chỉnh/admin API lớn — MCP Phase 4;
LLM/embedding/cross-language;
arbitrary filesystem/shell/network tools;
viết lại skill search/load/source-loader.
```

Mục tiêu R8 là registry động cho MCP stdio hiện tại, dùng static skill tools của Phase 1 làm bootstrap entries.

## 2. Kiến trúc cần code

Tạo registry dùng chung, không đặt state trong từng tool handler:

```text
McpServer
  -> ToolRegistry
  -> SessionContext
  -> ToolSnapshot
  -> tools/list / tools/call
  -> existing skill tool handlers
```

Registry phải tồn tại trong server lifetime:

```rust
pub struct ToolRegistry {
    revision: u64,
    tools: BTreeMap<String, ToolDefinition>,
}
```

Không dùng process-global mutable singleton. Một stdio process có một registry và một bound project session; thiết kế phải sẵn sàng để Phase 3 dùng nhiều HTTP sessions.

## 3. Model và lifecycle

Tạo model tương đương:

```rust
pub struct ToolDefinition {
    pub name: String,
    pub version: String,
    pub description: String,
    pub input_schema: serde_json::Value,
    pub schema_hash: String,
    pub capabilities: Vec<ToolCapability>,
    pub status: ToolStatus,
    pub handler: ToolHandler,
}
```

Capability tối thiểu:

```rust
pub enum ToolCapability {
    SkillSearch,
    SkillContentRead,
}
```

Lifecycle:

```rust
pub enum ToolStatus {
    Draft,
    Published,
    Enabled,
    Draining,
    Disabled,
    Removed,
}
```

Allowed transitions:

```text
Draft -> Published
Published -> Enabled
Enabled -> Draining
Enabled -> Disabled
Draining -> Disabled
Disabled -> Enabled
Disabled -> Removed
```

Reject:

```text
Removed -> bất kỳ trạng thái nào;
Draft -> Enabled nếu chưa publish;
Draining -> request mới;
trùng name+version/schema khác;
empty name/version/schema không hợp lệ.
```

Nếu codebase dùng trait/enum khác, giữ semantics trên và dùng idiom hiện tại.

## 4. Bootstrap static skill tools

Khi server khởi tạo registry, đăng ký đúng ba tool hiện tại:

```text
skills_discover
skills_load
skills_discover_and_load
```

Bootstrap phải lấy schema/description/handler từ implementation Phase 1 hiện tại, không copy lại logic.

Assert:

```text
registry revision khởi tạo deterministic;
ba tool hoặc static list không bị duplicate;
status bootstrap = Enabled;
schema_hash được tính từ canonical JSON schema;
capabilities đúng;
tools/list trước/sau bootstrap trả cùng contract Phase 1.
```

Không đăng ký admin mutation methods như agent tools.

## 5. Registry API cần triển khai

Tạo API nội bộ hẹp:

```rust
impl ToolRegistry {
    pub fn new() -> Self;
    pub fn revision(&self) -> u64;
    pub fn list_for(&self, policy: &ToolPolicy) -> Vec<ToolDescriptor>;
    pub fn get_enabled(&self, name: &str) -> Result<ToolDefinition, ToolRegistryError>;
    pub fn register(&mut self, definition: ToolDefinition) -> Result<(), ToolRegistryError>;
    pub fn publish(&mut self, name: &str, version: &str) -> Result<RegistryChange, ToolRegistryError>;
    pub fn enable(&mut self, name: &str, version: &str) -> Result<RegistryChange, ToolRegistryError>;
    pub fn begin_drain(&mut self, name: &str, version: &str) -> Result<RegistryChange, ToolRegistryError>;
    pub fn disable(&mut self, name: &str, version: &str) -> Result<RegistryChange, ToolRegistryError>;
    pub fn remove(&mut self, name: &str, version: &str) -> Result<RegistryChange, ToolRegistryError>;
}
```

Mỗi mutation:

```text
validate transition;
update status;
increment revision exactly once;
return old/new revision and affected tool;
emit registry-changed event.
```

No-op policy phải rõ:

```text
same requested status -> no revision increment hoặc typed conflict;
chọn một behavior và test;
không increment ngầm nhiều lần.
```

## 6. Session tool snapshot

Mở rộng `McpSessionContext`/session state:

```rust
pub struct ToolSnapshot {
    pub registry_revision: u64,
    pub tools: BTreeMap<String, ToolSnapshotEntry>,
}
```

Khi initialize session:

```text
registry.list_for(session policy)
-> snapshot tools + registry revision
-> tools/list đọc snapshot
```

Tool call phải kiểm tra:

```text
tool tồn tại trong session snapshot;
tool status cho phép request mới;
tool capability/session policy phù hợp;
project context không đổi;
```

Không để một session tự thấy tool mới giữa chừng nếu chưa refresh policy. Session refresh là API nội bộ cho Phase 2; nếu chưa expose MCP method, giữ snapshot đến session kết thúc.

## 7. `tools/list` và `tools/list_changed`

Phase 2 phải cập nhật `tools/list`:

```text
chỉ trả Published/Enabled tools được session policy cấp;
không trả Draft/Disabled/Removed;
Draining không cấp request mới và policy list phải document rõ;
trả schema/description/inputSchema đúng ToolDefinition;
```

Bổ sung server capability:

```json
{
  "capabilities": {
    "tools": {
      "listChanged": true
    }
  }
}
```

Khi registry mutation làm thay đổi tool list của session:

```text
registry event
-> session notification queue
-> gửi notifications/tools/list_changed
```

Không gửi notification cho schema/status mutation nếu tool list thực tế không đổi, hoặc ghi rõ policy nếu chọn gửi mọi registry revision.

Stdio limitation:

```text
nếu server chỉ có một process/session, notification đi cùng process đó;
client không hỗ trợ notification thì tools/list vẫn ổn định theo snapshot;
không ép client tự refresh bằng tool call.
```

## 8. Safe draining và in-flight requests

Thêm counter/lease cho request đang chạy:

```rust
ToolInvocationGuard {
    tool_name,
    version,
    registry_revision,
}
```

Flow remove:

```text
Enabled -> Draining;
không nhận invocation mới;
invocation đang chạy được hoàn tất hoặc timeout;
active_count về 0 -> Disabled/Removed;
phát list_changed nếu list thay đổi.
```

Không giữ mutable registry lock trong toàn bộ tool execution. Registry lock chỉ dùng để lấy handler và tạo invocation guard; handler chạy ngoài lock để tránh deadlock.

Nếu timeout/cancel hiện chưa có contract:

```text
implement bounded in-flight guard;
không xóa handler khi active_count > 0;
ghi timeout behavior trong error contract.
```

## 9. Admin/operator boundary

Không expose `register/publish/enable/disable/drain/remove` dưới `tools/call` cho agent.

Tạo service boundary riêng:

```rust
pub struct ToolRegistryAdmin;
```

Yêu cầu:

```text
caller phải là trusted admin/operator;
agent session không có admin capability;
project skill content không cấp admin quyền;
mutation có audit event tối thiểu trong memory/log an toàn;
không log schema/content secrets.
```

Nếu CLI admin chưa cần trong R8, API nội bộ có thể được test bằng trusted service fixture; report ghi rõ CLI/API admin deferred Phase 4. Không tạo command giả chỉ để pass.

## 10. Error contract

Thêm typed errors:

```text
ToolAlreadyExists
ToolNotFound
ToolInvalidDefinition
ToolInvalidTransition
ToolVersionConflict
ToolDisabled
ToolDraining
ToolRemoved
ToolNotAllowed
ToolRegistryConflict
ToolSnapshotStale
```

Mapping MCP:

```text
tool không trong snapshot -> tool_not_found/tool_not_allowed;
Disabled/Removed -> tool_disabled/tool_not_found;
Draining request mới -> tool_draining;
invalid schema/transition -> invalid_request/tool_registry_conflict;
```

Không lộ handler pointer, internal path, database SQL hoặc credential.

## 11. Files cần tạo/cập nhật

Dùng path tương đương nếu module hiện tại khác:

```text
src/modules/mcp/registry.rs
src/modules/mcp/tool_definition.rs
src/modules/mcp/tool_policy.rs
src/modules/mcp/session.rs
src/modules/mcp/server.rs
src/modules/mcp/error.rs
src/modules/mcp/mod.rs
```

Có thể cập nhật:

```text
src/modules/mcp/tools.rs
src/cli/commands/mcp.rs
```

Không sửa nếu không cần:

```text
src/modules/skills/search.rs
src/modules/skills/load.rs
src/modules/skills/source_loader.rs
```

Tests:

```text
tests/mcp_registry.rs
tests/mcp_registry_lifecycle.rs
tests/mcp_tool_snapshot.rs
tests/mcp_tools_list_changed.rs
tests/mcp_drain.rs
tests/mcp_stdio.rs
```

## 12. Tests bắt buộc

### Definition/bootstrap

```text
bootstrap có đúng ba skill tools;
name/version/schema_hash deterministic;
invalid name/version/schema reject;
duplicate definition reject;
registry revision khởi tạo đúng;
```

### Lifecycle

```text
Draft -> Published -> Enabled pass;
Enabled -> Draining -> Disabled pass;
Disabled -> Enabled pass nếu policy cho phép;
Disabled -> Removed pass;
invalid transition reject;
Removed không hồi sinh;
mỗi mutation tăng revision đúng một lần;
no-op policy deterministic.
```

### Snapshot

```text
session snapshot ở revision N;
registry thêm tool ở N+1 -> session cũ không tự thấy nếu chưa refresh;
new session thấy tool enabled;
disabled tool không xuất hiện list/request mới;
project A/B session snapshots không lẫn policy/context;
```

### Notification

```text
registry list mutation -> tools/list_changed;
notification JSON-RPC hợp lệ;
không gửi stdout ngoài protocol;
client capability/listChanged false -> không làm server panic;
notification không lộ tool handler/internal path.
```

### Draining

```text
request đang chạy được hoàn tất;
Draining không nhận request mới;
remove khi active_count > 0 không xóa handler;
after drain -> tool removed/disabled theo policy;
registry lock không bị giữ trong handler execution.
```

### Authorization

```text
agent không gọi registry mutation;
trusted admin có thể mutation;
project skill content không cấp admin;
ToolPolicy chặn capability thiếu;
```

### Regression

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_registry --no-fail-fast -- --test-threads=1
cargo test --test mcp_registry_lifecycle --no-fail-fast -- --test-threads=1
cargo test --test mcp_tool_snapshot --no-fail-fast -- --test-threads=1
cargo test --test mcp_tools_list_changed --no-fail-fast -- --test-threads=1
cargo test --test mcp_drain --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --test skill_load --test skill_source --test skills_agent_workflow --test skills_agent --test skills_cli --test skill_search --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu target chưa tồn tại thì phải code test production tương ứng; không tạo test rỗng hoặc chỉ test enum.

## 13. Validation và report

Chạy thêm:

```bash
git diff --check
git status --short
git rev-parse HEAD
```

Tạo report:

```text
docs/mcp-tool/phase-1/revision-8-rp.md
```

Report phải tách:

```text
registry model/bootstrap
lifecycle transitions
registry revision
session snapshot
tools/list
notifications/tools/list_changed
draining/in-flight requests
admin/operator boundary
error mapping
Phase 1 skill regression
passed/failed/ignored/blocked
working-tree/HEAD evidence
remote exact SHA/workflow hoặc NOT RUN
```

Không ghi Phase 2 PASS nếu chỉ có model enum mà chưa có production registry wired vào `tools/list`/`tools/call`.

## 14. Acceptance R8

MCP Phase 2 foundation/R8 PASS local khi:

```text
ToolRegistry production code tồn tại;
ba static skill tools bootstrap qua registry;
tools/list đọc session snapshot;
tools/call resolve handler qua registry;
lifecycle transition/invalid transition pass;
registry revision deterministic;
session project context không đổi;
tool list mutation phát tools/list_changed theo capability;
draining bảo vệ in-flight request;
agent không có quyền registry mutation;
Phase 1 stdio skill workflow regression pass;
full local validation pass.
```

Status:

```text
MCP Phase 2 foundation: PASS local
MCP Phase 1 regression: PASS
Remote exact-SHA CI: NOT RUN nếu chưa chạy
HTTP/Streamable HTTP/Agent SDK: DEFERRED MCP Phase 3
Capability/admin API hoàn chỉnh: DEFERRED MCP Phase 4
```

Nếu registry chưa được wire vào production MCP server:

```text
Registry model/unit tests: PASS hoặc PARTIAL
Production MCP registry integration: PARTIAL
MCP Phase 2 foundation/R8: PARTIAL
```
