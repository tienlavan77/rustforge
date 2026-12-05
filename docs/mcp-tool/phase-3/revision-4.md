# ForgeRust MCP Tool — Phase 3 / Revision 4
## Hướng dẫn hoàn tất HTTP integration evidence, live registry subscription và session parity

> Ngày: 2026-12-04
>
> Nguồn: `docs/mcp-tool/phase-3/revision-3-rp.md`, `docs/mcp-tool/phase-3/revision-2.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Kết luận Revision 3

R3 đã được nghiệm thử phần foundation:

```text
Per-session broadcast channel: PASS code
SSE framing/keep-alive path: PASS compile/path
Bounded body/event capacity: PASS code
Session ownership/reconnect identity: PASS code path
Shared HTTP tools/call delegation: PASS code
Health/readiness aliases: PASS
Phase 2 stdio regression: PASS
MCP Phase 3: PARTIAL
```

Không được claim Phase 3 PASS vì chưa có evidence runtime cho:

```text
HTTP A/B project isolation integration;
HTTP authentication integration;
HTTP notification integration;
live registry event -> HTTP session subscriber;
HTTP snapshot/stale/refresh parity;
header/session/in-flight limits;
reconnect replay/expiry policy.
```

R4 phải code integration tests thật và nối live registry subscriber; không chỉ kiểm tra compile/path.

## 2. Phạm vi R4

Bắt buộc hoàn tất:

1. Chốt một HTTP endpoint contract và dùng nhất quán trong tests.
2. Nối live `RegistryEvent` vào per-session SSE channel.
3. Hoàn thiện HTTP session snapshot/live revision/stale/refresh semantics.
4. Tạo HTTP auth, A/B isolation và notification integration targets.
5. Thêm header/session/in-flight limits có test.
6. Chốt reconnect replay/expiry policy.
7. Chạy full regression sau thay đổi.

Không làm trong R4:

```text
persistent admin API/audit persistence/full capability policy/rate-limit platform — Phase 4;
HTTP/SDK feature ngoài transport cần thiết;
arbitrary filesystem/shell/network tools;
viết lại skill search/load/source-loader;
đưa registry mutation vào agent tools/call.
```

## 3. Chốt endpoint contract

Chọn duy nhất contract đang tồn tại trong codebase, khuyến nghị:

```text
POST /api/mcp/sessions
POST /api/mcp/sessions/{session_id}/messages
GET  /api/mcp/sessions/{session_id}/events
DELETE /api/mcp/sessions/{session_id}
GET  /healthz
GET  /readyz
```

Nếu code đã chọn `/mcp`, dùng `/mcp` nhất quán thay vì duy trì hai router behavior.

Report phải ghi:

```text
selected endpoint;
request/response media type;
SSE event format;
session ID transport;
authentication header/test fixture;
reconnect/last-event policy.
```

Không tạo integration test gọi helper module thay cho HTTP request thật.

## 4. Live registry subscriber -> SSE

`McpServerState`/shared registry phải publish lifecycle visibility events tới đúng HTTP sessions:

```text
trusted operator/admin fixture
  -> live ToolRegistry mutation
  -> RegistryEvent
  -> session subscriber
  -> broadcast::Sender
  -> GET /events SSE stream
  -> notifications/tools/list_changed
```

Yêu cầu:

```text
HTTP session A chỉ nhận event của registry/policy mà A được phép thấy;
session B không nhận event qua A;
registry lock không giữ trong lúc await/send SSE;
slow/closed client không block mutation;
broadcast lag/drop policy ổn định và bounded;
notification không chứa handler/path/SQL/skill content/secret;
Agent tools/call không thể tạo admin mutation.
```

Integration test phải:

```text
mở GET SSE thật;
giữ stream trong task riêng;
trusted fixture mutate live registry;
đọc event bytes từ HTTP response;
parse SSE/JSON-RPC notification;
xác nhận `notifications/tools/list_changed` không có id;
đóng stream và xác nhận cleanup không panic.
```

Không chỉ assert `broadcast::Sender` tồn tại hoặc gọi sender trực tiếp.

## 5. HTTP session snapshot/stale/refresh parity

Mở rộng session state:

```rust
HttpSession {
    session_id,
    principal,
    project_id,
    policy,
    tool_snapshot,
    snapshot_revision,
    initialized,
    event_sender,
    lifecycle_state,
}
```

`tools/list` và `tools/call` phải dùng cùng semantics với stdio:

```text
initialize -> snapshot revision N;
registry mutation -> live revision N+1;
SSE list_changed -> client biết cần refresh;
tools/list trước refresh giữ snapshot policy;
tools/call kiểm tra stale/status/policy;
refresh explicit/internal cập nhật snapshot;
project_id và ToolPolicy không đổi.
```

Nếu HTTP không có method refresh riêng, chọn một contract rõ:

```text
re-initialize cùng session để refresh;
hoặc refresh khi client gọi tools/list sau notification;
hoặc close/reconnect tạo snapshot mới.
```

Test phải chứng minh:

```text
snapshot cũ không tự thấy tool mới;
stale call trả `tool_snapshot_stale` nếu policy yêu cầu;
refresh thấy revision mới;
Disabled/Draining/Removed mapping giữ nguyên;
HTTP result parity với stdio.
```

Không tạo registry hoặc static snapshot riêng mỗi request.

## 6. Authentication abstraction và tests

Tách adapter rõ tương đương:

```rust
trait McpAuthenticator {
    async fn authenticate(&self, request: &Request) -> Result<Principal, AuthError>;
}
```

Có thể adapter middleware hiện tại, nhưng integration tests phải exercise HTTP boundary:

```text
missing credential -> 401;
invalid/expired credential -> 401;
valid principal -> create/use session;
wrong principal/session owner -> 403 hoặc not_found policy;
principal không được project -> 403;
agent body không override principal/project;
credential không xuất hiện log/error/response.
```

Nếu production auth provider chưa có, test authenticator phải là explicit trusted fixture; report không claim production auth beyond fixture.

## 7. Project A/B/global isolation integration

Tạo fixtures project A/B và global skills, chạy HTTP client thật:

```text
session A -> global + A;
session B -> global + B;
global-only -> global only;
session A không thấy B;
body project_id B trong session A -> reject;
concurrent requests A/B không ghi đè context;
global result dùng GlobalSkillSourceLoader;
project A result dùng FileService(A).
```

Giữ guard tests:

```text
checksum mismatch;
revision mismatch;
selected ID ngoài discovery set;
scope mismatch;
source missing/stale;
traversal/absolute path rejected;
```

Tests phải đọc result content/metadata đủ để chứng minh loader boundary, không chỉ assert status code.

## 8. HTTP limits

Bổ sung và test các giới hạn:

```text
max body bytes;
max header bytes nếu framework hỗ trợ;
max JSON-RPC message bytes;
max sessions;
max event queue/broadcast capacity;
max in-flight calls per session;
request/handler timeout;
idle session timeout hoặc explicit bounded policy;
```

Yêu cầu:

```text
oversized body/message -> stable 413/invalid error;
header overflow -> reject;
session limit -> stable error, không unbounded map;
queue lag -> drop/disconnect policy rõ;
client disconnect giữa request/stream không panic;
slow client không chặn session khác/registry mutation.
```

Rate-limit platform đầy đủ deferred Phase 4, nhưng R4 không được để memory/session/in-flight unbounded.

## 9. Reconnect và last-event policy

Chọn một policy:

```text
A. reconnect bằng session ID + authenticated principal và `Last-Event-ID`, replay bounded events;
B. reconnect giữ session ownership nhưng không replay, client refresh lại snapshot;
C. reconnect tạo session mới.
```

Khuyến nghị R4 dùng B nếu chưa có durable event IDs: giữ owner/session context, không replay event cũ, client gọi initialize/tools/list để refresh.

Phải test:

```text
đúng principal reconnect -> policy thành công;
sai principal -> reject;
closed/expired session -> stable error;
reconnect không đổi project_id/policy trái ý;
queue bounded khi disconnect;
idle/expiry cleanup deterministic.
```

Không dùng session ID đơn độc làm authorization.

## 10. Tests bắt buộc

Tạo targets tương đương:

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
http_session_create_initialize_tools_parity
http_auth_rejects_missing_invalid_credentials
http_session_owner_and_project_binding
http_project_a_b_global_isolation
http_live_registry_event_reaches_sse
http_notification_has_valid_jsonrpc_framing
http_snapshot_stale_and_refresh_parity
http_reconnect_policy_and_wrong_owner
http_limits_body_header_session_queue_inflight
http_healthz_readyz_runtime
```

Các test phải gửi HTTP request thật tới router/server test instance và đọc SSE stream thật. Không test rỗng, không chỉ test handler function.

## 11. Validation bắt buộc

Sau implementation chạy lại tất cả:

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

Report phải ghi đúng:

```text
passed
failed
ignored
blocked
warnings
```

Không dùng PASS của R3 làm evidence mới cho HTTP integration. Nếu bất kỳ HTTP target bắt buộc nào chưa tồn tại/chưa chạy, Phase 3 vẫn PARTIAL.

## 12. Report Revision 4

Sau implementation tạo:

```text
docs/mcp-tool/phase-3/revision-4-rp.md
```

Report phải tách rõ:

```text
selected endpoint contract
live registry subscriber/SSE
HTTP session snapshot/revision/stale/refresh
authenticator and authorization
project A/B/global isolation
reconnect/expiry policy
body/header/session/queue/in-flight limits
health/readiness runtime
Phase 2 stdio regression
passed/failed/ignored/blocked
working-tree/HEAD
remote exact-SHA CI hoặc NOT RUN
```

Không copy các dòng PASS cũ nếu command chưa chạy lại sau R4.

## 13. Acceptance Phase 3 / Revision 4

Chỉ kết luận:

```text
MCP Phase 3 / Revision 4: PASS local
```

khi đồng thời đạt:

```text
HTTP contract được chọn và test bằng request thật;
SSE/event stream thật nhận list_changed từ live registry;
HTTP auth integration PASS;
project A/B/global isolation PASS;
HTTP session snapshot/stale/refresh parity PASS;
reconnect/ownership/expiry policy PASS;
body/header/session/queue/in-flight limits PASS;
healthz/readyz runtime PASS;
Phase 2 stdio regression PASS;
full cargo test --all-targets PASS;
git diff --check PASS.
```

Nếu live subscriber, HTTP integration target, authentication, isolation hoặc SSE stream chưa có evidence thật, kết luận bắt buộc là:

```text
MCP Phase 3 / Revision 4: PARTIAL local
```

Remote exact-SHA CI ghi `NOT RUN` nếu chưa chạy. Không commit, push hoặc trigger remote CI nếu chưa được yêu cầu.
