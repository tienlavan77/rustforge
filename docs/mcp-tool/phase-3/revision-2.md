# ForgeRust MCP Tool — Phase 3 / Revision 2
## Hướng dẫn hoàn tất HTTP event stream, session parity và integration evidence

> Ngày: 2026-12-04
>
> Nguồn: `docs/mcp-tool/phase-3/revision-1-rp.md`, `docs/mcp-tool/phase-3/revision-1.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Kết luận Revision 1

R1 đã được nghiệm thử phần đã triển khai:

```text
HTTP route/session code compile: PASS
Authentication/project binding code: PASS inspection
HTTP tools/call shared delegation path: PASS code path
Health/readiness aliases: PASS
Phase 2 stdio regression: PASS
Full all-targets suite: PASS
MCP Phase 3: PARTIAL
```

Không được claim Phase 3 PASS vì các gap runtime còn lại:

```text
GET /events chưa phải event stream/SSE thật;
reconnect/session continuity chưa có policy và test;
HTTP tools/call chưa chia sẻ session snapshot/live registry đầy đủ;
HTTP integration/auth/isolation targets chưa tồn tại;
body/header/queue limits mới PARTIAL;
McpAuthenticator abstraction chưa tách rõ.
```

R2 phải code và test runtime thật, không chỉ xác nhận compile hoặc đọc code.

## 2. Phạm vi R2

Bắt buộc hoàn tất:

1. Chọn và triển khai một HTTP transport contract duy nhất.
2. Event stream thật cho notification và session events.
3. Session lifecycle/reconnect policy rõ ràng.
4. HTTP session snapshot/live registry parity với stdio.
5. Authentication abstraction và integration tests.
6. Project A/B isolation integration tests.
7. Body/header/event queue limits.
8. Health/readiness runtime tests.
9. Chạy lại Phase 2 regression và full suite sau thay đổi.

Không làm trong R2:

```text
persistent admin API, audit persistence và full capability policy — Phase 4;
rate limiting production/metrics nâng cao — Phase 4;
arbitrary shell/filesystem/network tools;
viết lại skill search/load/source-loader;
đưa admin mutation thành agent tool.
```

## 3. Chốt HTTP transport contract

Chọn duy nhất một contract và ghi trong code/report. Khuyến nghị:

```text
POST /api/mcp/sessions
POST /api/mcp/sessions/{session_id}/messages
GET  /api/mcp/sessions/{session_id}/events
DELETE /api/mcp/sessions/{session_id}
```

Hoặc dùng chuẩn Streamable HTTP:

```text
POST /mcp
GET  /mcp
DELETE /mcp
```

Không duy trì hai implementation song song. Dù chọn contract nào, phải hỗ trợ cùng JSON-RPC methods:

```text
initialize
notifications/initialized
ping
tools/list
tools/call
notifications/tools/list_changed
```

HTTP router chỉ transport; domain dispatch vẫn đi qua shared MCP handler/ToolHandler.

## 4. Event stream implementation

`GET /events` hoặc `GET /mcp` phải trở thành stream thật, không trả bounded empty events.

Tối thiểu:

```text
session tạo bounded event queue;
registry list mutation publish event;
session subscriber nhận event;
HTTP GET giữ connection mở và flush event;
client nhận JSON-RPC notification;
disconnect cleanup subscriber;
queue overflow có policy rõ ràng;
```

Notification format giữ nguyên Phase 2:

```json
{
  "jsonrpc": "2.0",
  "method": "notifications/tools/list_changed"
}
```

Yêu cầu:

```text
không có id;
không lộ handler/path/SQL/skill content/secret;
notification chỉ tới đúng session/caller;
client listChanged=false không panic;
slow client không giữ registry lock;
stream cancel không làm process panic;
```

### 4.1 Framing

Nếu dùng SSE:

```text
Content-Type: text/event-stream
Cache-Control: no-cache
Connection: keep-alive
```

Mỗi event phải parse được. Nếu dùng MCP Streamable HTTP khác framing, ghi rõ media type, delimiter và parser contract.

Không giả lập event bằng response JSON snapshot. Integration test phải đọc stream thật qua HTTP client.

## 5. HTTP session parity

Sửa session manager để HTTP session tham chiếu shared server state:

```rust
HttpSession {
    session_id,
    principal,
    project_id,
    policy,
    tool_snapshot,
    snapshot_revision,
    initialized,
    notification_queue,
    lifecycle_state,
}
```

Yêu cầu:

```text
HTTP không tạo registry riêng cho mỗi request;
HTTP không dùng static tool list ngoài registry;
tools/list đọc session snapshot;
tools/call kiểm tra snapshot/stale/status/policy;
ToolHandler dispatch dùng shared path;
invocation guard/draining semantics giữ như stdio;
refresh policy giữ project_id và ToolPolicy;
```

Test phải chứng minh:

```text
mutation registry revision N+1;
session snapshot N nhận list_changed;
snapshot cũ vẫn theo explicit refresh policy;
refresh mới thấy state N+1;
call trước refresh trả stale/status error đúng contract;
call sau refresh parity với stdio.
```

Không giữ mutable registry lock trong lúc skill domain handler chạy.

## 6. Session lifecycle và reconnect

Chọn một reconnect policy và code/test nhất quán. Khuyến nghị:

```text
session ID + authenticated principal được reconnect;
principal khác không được takeover;
snapshot/project context giữ nguyên;
notification queue policy rõ: giữ bounded pending events hoặc reset theo last-event contract;
reconnect sau close -> session_closed/session_not_found;
```

Tối thiểu phải định nghĩa:

```text
creation;
initialize timeout;
idle timeout hoặc explicit deferred policy;
DELETE;
client disconnect;
server shutdown;
in-flight request khi close.
```

Nếu R2 chưa triển khai idle timeout, phải có bounded default hoặc report ghi blocker rõ ràng; không để session map tăng vô hạn.

## 7. Authentication abstraction

Tách abstraction rõ khỏi route handler, tương đương:

```rust
trait McpAuthenticator {
    async fn authenticate(&self, request: &HttpRequest) -> Result<Principal, AuthError>;
}
```

Có thể adapter vào authentication middleware hiện tại nhưng phải test boundary:

```text
missing credential -> unauthorized;
invalid/expired credential -> unauthorized;
valid principal -> session create;
principal không sở hữu session -> forbidden/not_found;
principal không được project -> forbidden;
Authorization token không xuất hiện log/error;
agent body không override principal/project authorization.
```

Nếu production auth provider chưa được xác định, dùng test authenticator abstraction rõ ràng và report status PARTIAL; không claim production authentication PASS.

## 8. Project isolation integration

Tạo fixtures project A/B/global và chạy HTTP client thật:

```text
session A -> global + project A;
session B -> global + project B;
global-only -> global only;
session A không thấy skill B;
request body project_id B trong session A -> reject;
concurrent A/B không ghi đè context;
project source dùng FileService đúng project;
global source dùng GlobalSkillSourceLoader;
```

Giữ toàn bộ evidence guards:

```text
checksum mismatch;
revision mismatch;
source missing/stale;
selected ID ngoài discovery set;
scope mismatch;
traversal/absolute path attempts.
```

## 9. HTTP limits và safety

Bổ sung limits ở HTTP layer, trước khi gọi domain:

```text
max request body bytes;
max JSON-RPC frame bytes;
max header bytes nếu framework hỗ trợ;
max session count;
max event queue length;
max in-flight calls per session;
max content/reference bytes của skill tools;
request timeout;
```

Yêu cầu:

```text
oversized body -> stable 413/invalid error;
malformed JSON -> stable parse error;
unknown method/tool -> stable MCP error;
queue overflow -> disconnect/drop policy rõ;
slow client không block các session khác;
không panic khi client disconnect giữa frame;
```

Không tự triển khai rate-limit framework đầy đủ trong R2 nếu thuộc Phase 4, nhưng phải có hard bounds chống unbounded memory.

## 10. Health/readiness runtime

Test HTTP thật:

```text
GET /healthz -> liveness status;
GET /readyz trước registry/bootstrap ready -> not ready;
GET /readyz sau dependencies ready -> ready;
database/global-root failure theo policy -> not ready;
response không lộ SQL, credential, absolute host path.
```

Health endpoints không yêu cầu agent tool authorization nhưng không được trả sensitive config.

## 11. Tests bắt buộc

Tạo integration targets tương đương:

```text
tests/mcp_http.rs
tests/mcp_http_session.rs
tests/mcp_http_auth.rs
tests/mcp_http_isolation.rs
tests/mcp_http_notifications.rs
tests/mcp_http_limits.rs
```

Tên test gợi ý:

```text
http_initialize_and_tools_parity
http_event_stream_delivers_list_changed
http_reconnect_preserves_owned_session
http_reconnect_rejects_wrong_principal
http_project_a_b_isolation
http_global_only_scope
http_snapshot_stale_and_refresh
http_auth_rejects_missing_invalid_credentials
http_oversized_body_is_rejected
http_slow_disconnect_does_not_panic
http_health_and_readiness
```

Không tạo test rỗng hoặc chỉ test router status code. Phải exercise server/session/domain path thật.

## 12. Validation bắt buộc

Sau khi code xong chạy:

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

Không dùng kết quả full suite R1 làm evidence thay cho việc chạy lại sau R2.

## 13. Report Revision 2

Sau implementation tạo:

```text
docs/mcp-tool/phase-3/revision-2-rp.md
```

Report cần tách:

```text
selected HTTP transport
real event stream/framing
session lifecycle
reconnect policy
McpAuthenticator boundary
project A/B/global isolation
shared registry/snapshot/ToolHandler parity
HTTP limits/backpressure
health/readiness
Phase 2 stdio regression
passed/failed/ignored/blocked
working-tree/HEAD
remote exact-SHA CI hoặc NOT RUN
```

Không copy dòng PASS cũ nếu command chưa chạy lại sau R2.

## 14. Acceptance Phase 3 / Revision 2

Chỉ kết luận:

```text
MCP Phase 3 / Revision 2: PASS local
```

khi đồng thời đạt:

```text
một HTTP transport contract được chọn và implement thật;
event stream thật gửi notifications/tools/list_changed;
HTTP session A/B/global isolation PASS;
authentication boundary có integration evidence;
session ownership/reconnect policy PASS;
HTTP tools/list/tools/call parity với stdio PASS;
shared snapshot/stale/refresh/drain semantics PASS;
body/header/session/queue limits PASS;
healthz/readyz runtime tests PASS;
Phase 2 stdio regression PASS;
full cargo test --all-targets PASS;
git diff --check PASS.
```

Nếu event stream, authentication, integration isolation hoặc reconnect chưa có evidence thật, trạng thái bắt buộc là:

```text
MCP Phase 3 / Revision 2: PARTIAL local
```

Remote exact-SHA CI ghi `NOT RUN` nếu chưa chạy. Không commit, push hoặc trigger remote CI nếu chưa được yêu cầu.
