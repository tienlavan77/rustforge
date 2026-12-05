# ForgeRust MCP Tool — Phase 3 / Revision 1
## Kế hoạch triển khai HTTP/Streamable HTTP cho Agent SDK

> Ngày: 2026-12-04
>
> Nguồn: `docs/mcp-tool/plan.md`, `docs/mcp-tool/phase-1/revision-15-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION
>
> Đây là kế hoạch coding cho MCP Phase 3, không phải report nghiệm thu. Phase 2 đã đạt **PASS local** trước khi bắt đầu Phase 3.

## 1. Trạng thái nền tảng trước Phase 3

MCP Phase 2 đã được nghiệm thu local với các evidence:

```text
ToolRegistry và lifecycle: PASS
registry revision/event: PASS
session snapshot/stale/refresh: PASS
tools/list_changed: PASS qua subprocess stdio
trusted operator test boundary: PASS
concurrent draining: PASS
Agent data-plane isolation: PASS
Phase 1 skill search/load/isolation regression: PASS
full cargo test --all-targets: PASS
```

Phase 3 phải tái sử dụng implementation Phase 2. Không viết một registry, session model hoặc skill tool implementation thứ hai cho HTTP.

Phase 3 tập trung vào:

```text
HTTP/Streamable HTTP transport
HTTP session lifecycle
trusted project binding
authentication và authorization boundary
multi-session isolation
HTTP notification/reconnect behavior
health/readiness
Agent SDK-compatible MCP connection
```

## 2. Mục tiêu Phase 3

Cung cấp MCP transport HTTP dùng chung cho Agent SDK sau này, trong khi giữ nguyên contract tool hiện tại:

```text
Agent SDK/client
    -> HTTP/Streamable HTTP MCP transport
    -> ForgeRust MCP server/session manager
    -> shared ToolRegistry
    -> shared skill tool handlers
    -> SkillSearchService/SkillLoadService
```

Một tool phải có cùng:

```text
name
version
inputSchema
description
capabilities
project scope
error contract
```

qua cả:

```text
stdio
HTTP/Streamable HTTP
```

Không fork behavior theo transport.

## 3. Phạm vi và giới hạn

### 3.1 Làm trong Phase 3

```text
MCP Streamable HTTP endpoint chuẩn hoặc một contract HTTP duy nhất được chọn;
create/initialize/close session;
authenticated session context;
trusted project selection/binding;
multi-session registry snapshot isolation;
JSON-RPC methods initialize, ping, tools/list, tools/call;
notifications/tools/list_changed qua HTTP event stream;
reconnect và session continuity theo policy;
healthz/readyz;
HTTP integration tests;
Agent SDK-compatible protocol smoke.
```

### 3.2 Không làm trong Phase 3

```text
persistent database-backed tool registry — Phase 4;
full admin CLI/API và approval workflow — Phase 4;
per-tool billing/usage accounting;
LLM/embedding/query expansion/cross-language search;
arbitrary shell/filesystem/network tools;
project membership redesign;
watcher/incremental skill ingest;
đưa registry mutation thành agent-facing MCP tool.
```

## 4. Transport contract cần chốt

Ưu tiên một MCP Streamable HTTP endpoint:

```text
POST /mcp
GET  /mcp
DELETE /mcp
```

Nếu codebase/Axum integration cần route rõ session hơn, có thể dùng:

```text
POST   /api/mcp/sessions
POST   /api/mcp/sessions/{session_id}/messages
GET    /api/mcp/sessions/{session_id}/events
DELETE /api/mcp/sessions/{session_id}
```

Nhưng không được triển khai hai protocol khác nhau song song trong Phase 3. Revision implementation phải ghi rõ lựa chọn cuối cùng.

### 4.1 POST message contract

`POST` phải:

```text
xác minh authentication;
xác minh session tồn tại và thuộc caller;
parse bounded JSON-RPC message;
route vào cùng handler domain dùng bởi stdio;
trả JSON-RPC response hoặc stream theo negotiated transport;
không trả internal error details/path/secret.
```

### 4.2 GET event stream contract

`GET` dùng để nhận:

```text
notifications/tools/list_changed
server events cần thiết cho MCP session
```

Yêu cầu:

```text
session/caller binding không bị đổi khi reconnect;
notification không lẫn session khác;
queue bounded;
client disconnect không làm server panic;
backpressure/drop policy được ghi rõ;
```

### 4.3 DELETE contract

`DELETE` phải:

```text
xác minh caller sở hữu session hoặc có quyền operator;
đóng event stream;
hủy/đóng session resources;
không xóa global registry;
không để request in-flight bị abort trái contract;
trả status/error ổn định.
```

## 5. HTTP session model

Tạo session manager dùng chung với `McpServerState`:

```rust
pub struct HttpMcpSession {
    pub session_id: String,
    pub project_id: Option<u64>,
    pub authorization_scope: AuthorizationScope,
    pub policy: ToolPolicy,
    pub tool_snapshot: ToolSnapshot,
    pub initialized: bool,
    pub notifications: BoundedEventQueue,
}

pub struct McpSessionManager {
    sessions: ...,
    registry: SharedToolRegistry,
}
```

Yêu cầu:

```text
session_id cryptographically unpredictable hoặc collision-safe;
session A/B có state riêng;
project_id bind một lần theo policy;
ToolPolicy không bị input agent override;
snapshot được tạo tại initialize;
snapshot refresh/stale policy giữ semantics Phase 2;
registry là shared live state, không tạo registry riêng cho mỗi request;
request handler không giữ mutable registry lock trong lúc skill handler chạy.
```

### 5.1 Session lifetime

Phải định nghĩa:

```text
session creation
initialize timeout
idle timeout
maximum session lifetime nếu có
explicit DELETE
caller disconnect
server shutdown
```

Phase 3 không được xóa session đang có in-flight handler mà không có policy rõ ràng. Tối thiểu:

```text
new request sau close -> session_not_found/session_closed;
in-flight request hoàn tất hoặc bị cancellation theo contract;
notification queue được giải phóng bounded.
```

### 5.2 Session reconnect

Chọn một policy và test:

```text
A. reconnect bằng session ID + authenticated caller, giữ snapshot/context;
B. reconnect tạo session mới, client phải initialize lại;
```

Khuyến nghị Phase 3 dùng A cho Streamable HTTP nếu authentication/session ownership chứng minh được. Không chấp nhận session ID đơn độc làm authorization.

## 6. Authentication và project binding

HTTP MCP bắt buộc có authentication trước khi tạo hoặc sử dụng session.

Không được tin:

```json
{"project_id":10}
```

nếu field chỉ đến từ untrusted request body.

### 6.1 Context binding precedence

Thiết kế theo thứ tự:

```text
1. authenticated server/session context;
2. trusted route/connection metadata;
3. explicit project selection chỉ khi authenticated caller được authorize;
4. request body project_id chỉ là compatibility check, không phải quyền.
```

Semantics:

```text
project_id = Some(A) -> global + project A;
project_id = None -> global only;
project B request trong session A -> reject;
unknown project -> reject;
unauthenticated -> reject;
```

### 6.2 Authentication abstraction

Dùng abstraction phù hợp auth hiện tại của ForgeRust, không hard-code token/credential trong code hoặc docs implementation.

Tối thiểu cần có:

```rust
trait McpAuthenticator {
    async fn authenticate(&self, request: &HttpRequest) -> Result<Principal, AuthError>;
}
```

Hoặc idiom tương đương trong codebase.

Yêu cầu:

```text
không log Authorization header;
không trả token trong error;
không lưu plaintext credential trong session output;
constant-time/secure comparison khi phù hợp;
expired/invalid credential -> stable unauthorized error;
```

Nếu auth production chưa có convention, R1 có thể dùng trusted test authenticator abstraction và test fixture; report phải ghi rõ production provider deferred hoặc blocked, không giả vờ authentication đã hoàn chỉnh.

## 7. MCP protocol parity

HTTP phải dùng cùng JSON-RPC handler và schema Phase 2:

```text
initialize
notifications/initialized
ping
tools/list
tools/call
notifications/tools/list_changed
```

### 7.1 Initialize

Response cần giữ:

```json
{
  "protocolVersion": "...",
  "capabilities": {
    "tools": {
      "listChanged": true
    }
  },
  "serverInfo": {
    "name": "forgerust",
    "version": "..."
  }
}
```

HTTP initialize phải trả session identity theo transport contract, nhưng không lộ internal registry handler/path/secret.

### 7.2 tools/list

Kết quả phải giống stdio:

```text
cùng tên/version/schema/description;
cùng deterministic order;
cùng session snapshot policy;
không thấy tool của session khác;
không bypass capability policy.
```

### 7.3 tools/call

HTTP `tools/call` phải delegate vào cùng implementation:

```text
session context
-> snapshot/stale/status check
-> invocation guard
-> ToolHandler
-> shared skill domain
```

Không copy logic `skills_discover`, `skills_load` hoặc `skills_discover_and_load` vào HTTP router.

## 8. Notification và Streamable HTTP

Registry mutation từ trusted control plane không phải agent tool. Khi visibility thay đổi:

```text
ToolRegistry event
  -> session subscriber
  -> bounded session queue
  -> HTTP event stream
  -> notifications/tools/list_changed
```

Yêu cầu:

```text
chỉ session policy/caller phù hợp nhận event;
notification không có id;
notification không lộ internal details;
client listChanged=false không panic;
queue bounded;
slow client không block registry mutation vô hạn;
disconnect cleanup deterministic;
reconnect policy giữ hoặc reset queue theo contract.
```

R1 không cần mở persistent admin API. Có thể dùng trusted internal operator fixture để tạo lifecycle event trong integration test.

## 9. Health và readiness

Thêm endpoints ngoài MCP protocol:

```text
GET /healthz
GET /readyz
```

### 9.1 `/healthz`

Liveness tối thiểu:

```text
process/event loop đang hoạt động;
không cần database query nặng;
không trả secret/config path.
```

### 9.2 `/readyz`

Readiness phải kiểm tra dependency cần cho MCP theo deployment policy:

```text
database pool có thể sử dụng;
required migrations/schema đã sẵn sàng;
configured global skill root khả dụng nếu policy bắt buộc;
McpServerState/registry đã bootstrap;
```

Readiness fail phải trả status/error ổn định, không lộ SQL/credential/path tuyệt đối.

## 10. Resource limits và HTTP security

Giữ bounded behavior của stdio và mở rộng cho HTTP:

```text
max JSON-RPC request bytes;
max header bytes nếu framework hỗ trợ;
max URL/query bytes;
max session count;
max event queue length;
max in-flight requests per session;
max concurrent sessions per authenticated principal;
request timeout;
idle session timeout;
body/content/reference limits của skill tools;
```

Bắt buộc:

```text
reject oversized request trước domain call;
reject malformed JSON-RPC;
no arbitrary URL fetch;
no arbitrary path/root/FileService from agent;
no credential/secret in body/log/error;
no cross-session event leakage;
```

Rate limits và detailed operational policy có thể tiếp tục Phase 4, nhưng R1 phải có bounded defaults và test.

## 11. Error contract HTTP

HTTP status và MCP error phải nhất quán:

```text
unauthenticated -> 401 hoặc transport-equivalent;
forbidden project/session -> 403;
session missing/closed -> 404 hoặc stable MCP session error;
malformed JSON -> 400/-32700;
invalid request -> 400/-32600;
unknown method/tool -> stable MCP method/tool error;
tool disabled/draining/stale -> giữ MCP error contract Phase 2;
oversized body -> 413 hoặc stable bounded error;
internal failure -> 500/-32603, không lộ nội bộ.
```

Không đổi domain errors thành `no_matching_skill`. Giữ:

```text
skill_checksum_mismatch
skill_revision_mismatch
skill_source_unavailable
skill_content_limit_exceeded
tool_snapshot_stale
tool_draining
tool_disabled
tool_not_allowed
```

## 12. CLI/runtime contract

Bổ sung HTTP server command hoặc mở rộng command hiện tại theo convention codebase:

```bash
forgerust mcp-http --bind 127.0.0.1:PORT
```

Hoặc nếu server command đã tồn tại:

```bash
forgerust server --mcp-bind 127.0.0.1:PORT
```

Contract phải ghi rõ:

```text
bind address/port không nhận từ agent;
project context không dùng process-global CURRENT_PROJECT_ID;
auth config lấy từ trusted server configuration;
stdout/stderr không làm hỏng HTTP responses;
shutdown graceful;
healthz/readyz có sẵn;
```

Không thêm persistent admin CLI trong Phase 3. Không dùng operator side-channel production env flag như authorization.

## 13. File và module dự kiến

Dùng idiom hiện tại, có thể đổi tên tương đương:

```text
src/modules/mcp/http.rs
src/modules/mcp/http_session.rs
src/modules/mcp/session_manager.rs
src/modules/mcp/auth.rs
src/modules/mcp/transport.rs
src/modules/mcp/server.rs
src/modules/mcp/registry.rs
src/cli/commands/mcp.rs
src/cli/command.rs
src/cli/dispatcher.rs
```

Không duplicate:

```text
src/modules/skills/search.rs
src/modules/skills/load.rs
src/modules/skills/source_loader.rs
src/modules/mcp/tools.rs
```

Tests dự kiến:

```text
tests/mcp_http.rs
tests/mcp_http_session.rs
tests/mcp_http_auth.rs
tests/mcp_http_isolation.rs
tests/mcp_http_notifications.rs
tests/mcp_http_limits.rs
tests/mcp_stdio.rs
```

## 14. Test matrix bắt buộc

### 14.1 Transport/protocol

```text
POST/GET/DELETE hoặc selected endpoint contract;
initialize/initialized/ping;
tools/list parity với stdio;
tools/call parity với stdio;
malformed JSON-RPC;
unknown method/tool;
notification stream parse đúng;
close session cleanup;
```

### 14.2 Authentication

```text
unauthenticated create/use -> reject;
invalid/expired auth -> reject;
authenticated caller A không dùng session của B;
credential không xuất hiện log/error;
trusted test authenticator không bị agent input override;
```

### 14.3 Project isolation

```text
HTTP session A -> global + project A;
HTTP session B -> global + project B;
session A không thấy skill/project B;
project_id body khác session -> reject;
project_id None -> global only;
concurrent A/B không ghi đè context;
```

### 14. Tool/session snapshot

```text
session snapshot revision N;
registry mutation N+1;
session cũ nhận list_changed nhưng giữ snapshot theo policy;
refresh/reconnect behavior đúng contract;
stale call trả typed stable error;
Draining/Disabled/Removed behavior parity;
```

### 14. Notification/reconnect

```text
list_changed event tới đúng session;
không leak sang session khác;
slow/disconnected client không block registry;
queue bounded;
reconnect giữ/reset queue theo policy;
client listChanged=false không panic;
```

### 14. Skill domain parity

```text
project A discover -> global + A;
project A không trả B;
global result dùng GlobalSkillSourceLoader;
project result dùng FileService(A);
load checksum/revision guards;
source missing/stale typed errors;
references/content bounds;
```

### 14. HTTP bounds/security

```text
oversized frame/body reject;
oversized query/header reject theo configured limit;
absolute path/traversal/root override reject;
external URL không fetch;
secret không nằm trong output/log/error;
```

### 14. Health/readiness

```text
healthz liveness;
readyz trước/sau dependency unavailable;
registry bootstrap failure không báo ready;
global root unavailable xử lý đúng policy;
```

## 15. Validation commands

Sau implementation phải chạy tối thiểu:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib modules::mcp --no-fail-fast -- --test-threads=1
cargo test --test mcp_http --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_session --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_auth --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_isolation --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_notifications --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_limits --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --test skill_load --test skill_source --test skills_agent_workflow --test skills_agent --test skills_cli --test skill_search --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

Nếu test target chưa tồn tại, phải code test production tương ứng hoặc report blocker. Không tạo test rỗng.

## 16. Report Phase 3 / Revision 1

Sau implementation tạo report:

```text
docs/mcp-tool/phase-3/revision-1-rp.md
```

Report phải tách rõ:

```text
selected HTTP/Streamable HTTP contract
HTTP session lifecycle
authentication provider/boundary
trusted project binding
multi-session isolation
registry/snapshot parity
notification stream/reconnect
skill domain parity
health/readiness
bounds/security
passed/failed/ignored/blocked
working-tree/HEAD
remote exact-SHA CI hoặc NOT RUN
```

Không dùng report Phase 2 làm evidence cho HTTP implementation. Phase 2 PASS là baseline, không phải proof Phase 3.

## 17. Acceptance Phase 3 / R1

Chỉ kết luận:

```text
MCP Phase 3 / Revision 1: PASS local
```

khi đồng thời đạt:

```text
một HTTP/Streamable HTTP contract được code và test thật;
Agent SDK-compatible protocol smoke PASS;
authentication được enforce trước session/tool access;
project context được bind từ trusted server context;
session A/B isolation PASS;
HTTP tools/list/tools/call parity với stdio PASS;
notification list_changed/reconnect policy PASS;
skill global/project loader/checksum/revision parity PASS;
healthz/readyz PASS;
bounds/security tests PASS;
Phase 2 stdio regression PASS;
full cargo test --all-targets PASS;
git diff --check PASS.
```

Nếu authentication production, HTTP subprocess/integration test, hoặc bất kỳ isolation/notification requirement nào chưa có evidence, trạng thái bắt buộc là:

```text
MCP Phase 3 / Revision 1: PARTIAL local
```

Remote exact-SHA CI ghi `NOT RUN` nếu chưa chạy. Không commit, push hoặc trigger remote CI nếu chưa được yêu cầu.

## 18. Handoff sau R1

Nếu Phase 3 R1 PASS:

```text
R2 -> SDK compatibility, reconnect/stream hardening và operational limits;
Phase 4 -> persistent admin API, capability policy, audit, metrics, rate limits;
```

Không bắt đầu Phase 4 bằng cách đưa admin mutation vào data-plane tools.
