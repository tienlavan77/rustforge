# ForgeRust MCP Tool — Phase 3 / Revision 5
## Hướng dẫn hoàn tất live registry bridge, HTTP snapshot parity và integration tests

> Ngày: 2026-12-04
>
> Nguồn: `docs/mcp-tool/phase-3/revision-4-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Kết luận Revision 4

R4 đã được nghiệm thử phần foundation:

```text
Per-session SSE channel: PASS
Session snapshot metadata: PASS code
Session max/idle bounds: PASS code
Body limit: PASS
Ownership/expiry foundation: PASS code
Shared HTTP tools/call path: PASS code
Health/readiness aliases: PASS
Phase 2 stdio regression: PASS
MCP Phase 3: PARTIAL
```

Không được claim Phase 3 PASS vì còn thiếu evidence/runtime:

```text
live ToolRegistry mutation chưa publish tới HTTP session;
HTTP tools/call chưa enforce snapshot/stale/refresh parity;
HTTP auth/A-B/isolation/SSE/limits integration targets chưa có;
Last-Event-ID/replay hoặc explicit no-replay policy chưa được test;
header/in-flight limits chưa hoàn chỉnh.
```

R5 phải nối live behavior và tạo integration tests thật, không chỉ thêm metadata hoặc compile checks.

## 2. Phạm vi R5

Bắt buộc:

1. Bridge live `ToolRegistry` events vào đúng HTTP sessions.
2. Enforce HTTP snapshot/stale/refresh semantics giống stdio.
3. Tạo HTTP integration targets cho auth, A/B isolation, SSE notification và limits.
4. Chốt reconnect event policy: replay bounded với `Last-Event-ID`, hoặc explicit no-replay + refresh.
5. Hoàn thiện header/in-flight/session queue limits.
6. Chạy targeted + full regression sau toàn bộ thay đổi.

Không làm trong R5:

```text
persistent admin API/audit persistence/full capability policy/rate-limit platform — Phase 4;
HTTP transport khác ngoài contract đã chọn;
arbitrary filesystem/shell/network tools;
viết lại skill search/load/source-loader;
đưa mutation vào agent tools/call.
```

## 3. Live registry event bridge

`publish_notification` không được chỉ tồn tại như helper. Nối vào live registry/control-plane path:

```text
trusted operator/admin fixture
  -> live ToolRegistry mutation
  -> RegistryEvent
  -> HttpMcpState subscriber
  -> session-specific sender
  -> GET /events SSE
  -> notifications/tools/list_changed
```

Yêu cầu:

```text
chỉ event list_changed=true mới gửi notification;
đúng session policy/capability mới nhận event;
session A không nhận event của B;
registry mutation không giữ session mutex/SSE lock khi await;
slow/lagged sender có bounded drop/disconnect policy;
agent tools/call không có đường mutation;
notification không lộ handler/path/SQL/skill content/secret.
```

Test phải trigger mutation trên cùng live registry mà HTTP session dùng. Không gọi trực tiếp `publish_notification` để giả lập publisher.

## 4. HTTP snapshot/stale/refresh parity

HTTP session phải có state tương đương stdio:

```rust
HttpSession {
    tool_snapshot: ToolSnapshot,
    snapshot_revision: u64,
    project_id: Option<u64>,
    policy: ToolPolicy,
    initialized: bool,
}
```

`tools/list` và `tools/call` phải cùng semantics:

```text
initialize -> snapshot N;
live mutation -> registry N+1;
SSE list_changed -> client biết cần refresh;
tools/list trước refresh giữ snapshot policy;
tools/call kiểm tra snapshot revision/status/policy;
refresh explicit/reinitialize/reconnect theo contract;
project_id và policy không đổi.
```

Chọn một refresh mechanism rõ ràng:

```text
re-initialize cùng session;
hoặc explicit internal refresh trong test/operator flow;
hoặc close/reconnect tạo snapshot mới.
```

Nếu call với stale snapshot bị reject:

```text
trả tool_snapshot_stale;
không tự cấp tool mới;
không đổi project context;
```

Test phải chứng minh trước/sau refresh và parity với stdio.

## 5. Reconnect và event replay policy

Chọn một policy chính thức:

### Option A — bounded replay

```text
mỗi event có Last-Event-ID bounded;
GET /events?last_event_id=... replay event còn trong queue;
ID không hợp lệ/quá cũ -> refresh_required hoặc stable error;
replay không vượt max queue;
```

### Option B — no replay, refresh required

```text
reconnect giữ session owner/context;
không replay event cũ;
server gửi/return `refresh_required` hoặc client gọi initialize/tools/list;
session snapshot refresh từ live registry;
```

Khuyến nghị R5 chọn Option B nếu chưa có durable event ID. Khi đó phải test:

```text
đúng principal reconnect thành công;
sai principal bị reject;
reconnect sau disconnect không leak event;
client refresh lấy snapshot hiện tại;
last-event-id không được giả vờ hỗ trợ;
```

Không để behavior mơ hồ giữa SSE reconnect và session reconnect.

## 6. Authentication abstraction và integration

Tách adapter tương đương:

```rust
trait McpAuthenticator {
    async fn authenticate(&self, request: &Request) -> Result<Principal, AuthError>;
}
```

Có thể wrap middleware hiện tại, nhưng tests phải chạy HTTP request thật:

```text
missing auth -> 401;
invalid/expired auth -> 401;
valid auth -> session create;
wrong owner -> 403/not_found theo policy;
unauthorized project -> 403;
body project_id không override principal/session binding;
credential không xuất hiện response/log/error.
```

Nếu provider production chưa có, explicit trusted test authenticator phải được ghi là fixture; không claim production auth ngoài scope evidence.

## 7. Integration targets bắt buộc

Tạo targets hoặc equivalent production integration tests:

```text
tests/mcp_http.rs
tests/mcp_http_session.rs
tests/mcp_http_auth.rs
tests/mcp_http_isolation.rs
tests/mcp_http_notifications.rs
tests/mcp_http_limits.rs
```

Coverage tối thiểu:

```text
http_create_initialize_tools_list_call_parity
http_auth_missing_invalid_valid
http_project_a_b_global_isolation
http_live_registry_mutation_reaches_sse
http_notification_jsonrpc_and_session_isolation
http_snapshot_stale_refresh
http_reconnect_owner_and_refresh_policy
http_body_header_session_queue_inflight_limits
http_healthz_readyz
```

Tests phải gửi request tới HTTP router/server thật, mở SSE response thật và đọc bytes/event thật. Không thay bằng gọi hàm nội bộ hoặc assert status code duy nhất.

## 8. Project A/B/global test fixtures

Fixtures phải chứng minh loader boundary:

```text
session A -> global + project A;
session B -> global + project B;
global-only -> global only;
A không thấy B;
project result dùng FileService(A/B) đúng session;
global result dùng GlobalSkillSourceLoader;
checksum/revision mismatch bị reject;
selected result ngoài discovery set bị reject;
scope/project override bị reject.
```

Chạy concurrent requests A/B để chứng minh không dùng process-wide current project.

## 9. Header/in-flight/queue limits

Bổ sung hard bounds và test:

```text
max body = 1 MiB hoặc configured value;
max headers theo server configuration;
max HTTP JSON-RPC frame/message;
max sessions = 256 hiện tại;
max event queue/broadcast lag;
max in-flight calls/session;
request/tool timeout policy;
idle expiry = 30 phút hiện tại.
```

Yêu cầu:

```text
oversized body/header/message -> stable error;
session limit -> stable session_limit;
queue lag -> drop/disconnect/refresh policy rõ;
max in-flight -> stable busy/limit error;
client disconnect không panic;
slow client không block registry/session khác.
```

Không triển khai rate-limit service đầy đủ trong R5; deferred Phase 4. Nhưng không để in-flight/session/queue unbounded.

## 10. Health/readiness runtime

HTTP integration phải test:

```text
/healthz liveness;
/readyz trước registry ready -> not ready;
/readyz sau bootstrap/dependencies -> ready;
database/global root failure theo policy -> not ready;
response không lộ SQL, credential hoặc absolute path.
```

## 11. Validation bắt buộc

Sau implementation chạy lại:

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

Report phải ghi chính xác:

```text
passed
failed
ignored
blocked
warnings
```

Không dùng full suite R4 làm evidence mới sau R5 changes. Nếu integration targets chưa tồn tại hoặc chưa chạy, Phase 3 không thể PASS.

## 12. Report Revision 5

Sau implementation tạo:

```text
docs/mcp-tool/phase-3/revision-5-rp.md
```

Report phải tách rõ:

```text
selected HTTP contract
live registry -> HTTP session subscriber
SSE notification framing/order
HTTP snapshot/revision/stale/refresh
authentication boundary
A/B/global isolation
reconnect/replay policy
body/header/session/queue/in-flight limits
health/readiness
Phase 2 stdio regression
passed/failed/ignored/blocked
working-tree/HEAD
remote exact-SHA CI hoặc NOT RUN
```

Không copy PASS từ R4 nếu command chưa chạy lại sau R5.

## 13. Acceptance Phase 3 / Revision 5

Chỉ kết luận:

```text
MCP Phase 3 / Revision 5: PASS local
```

khi đồng thời đạt:

```text
live ToolRegistry mutation publish tới đúng HTTP session;
SSE stream thật nhận notifications/tools/list_changed;
notification session isolation PASS;
HTTP tools/list/tools/call snapshot parity PASS;
stale/refresh policy được enforce;
auth integration PASS;
project A/B/global isolation PASS;
reconnect/replay hoặc explicit no-replay policy PASS;
body/header/session/queue/in-flight limits PASS;
healthz/readyz runtime PASS;
Phase 2 stdio regression PASS;
full cargo test --all-targets PASS;
git diff --check PASS.
```

Nếu live event bridge, HTTP integration, authentication, isolation, snapshot parity hoặc limits chưa có evidence thật, kết luận bắt buộc là:

```text
MCP Phase 3 / Revision 5: PARTIAL local
```

Remote exact-SHA CI ghi `NOT RUN` nếu chưa chạy. Không commit, push hoặc trigger remote CI nếu chưa được yêu cầu.
