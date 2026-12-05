# ForgeRust MCP Tool — Phase 3 / Revision 6
## Hướng dẫn hoàn tất live publisher wiring và HTTP integration evidence

> Ngày: 2026-12-04
>
> Nguồn: `docs/mcp-tool/phase-3/revision-5-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Kết luận Revision 5

R5 đã được nghiệm thử phần foundation:

```text
Live registry revision foundation: PASS code
Per-session SSE isolation: PASS
No-replay reconnect policy: PASS code
Snapshot revision/stale foundation: PASS code
Body/session/event/in-flight limits: PASS code
Shared HTTP tools/call: PASS
Health/readiness aliases: PASS
Phase 2 stdio regression: PASS
MCP Phase 3: PARTIAL
```

Không được claim Phase 3 PASS vì chưa có evidence runtime cho:

```text
live ToolRegistry mutation -> HTTP publisher wiring;
HTTP auth integration;
HTTP A/B/global isolation integration;
HTTP SSE notification integration;
HTTP snapshot refresh integration;
HTTP header limit test;
request timeout/configuration behavior.
```

R6 phải nối publisher vào mutation path và tạo integration tests HTTP thật.

## 2. Phạm vi R6

Bắt buộc:

1. Nối `RegistryEvent`/visibility mutation từ live registry vào `HttpMcpState` publisher.
2. Bảo đảm event chỉ tới đúng session/capability/policy.
3. Tạo HTTP integration tests cho auth, A/B/global isolation, SSE, snapshot refresh và limits.
4. Test no-replay reconnect `last_event_id -> refresh_required` qua HTTP.
5. Chốt header size/request timeout bounded configuration.
6. Chạy Phase 2 stdio và full regression sau thay đổi.

Không làm trong R6:

```text
persistent admin API/audit persistence/full capability policy/rate-limit platform — Phase 4;
HTTP transport thứ hai ngoài contract đã chọn;
arbitrary filesystem/shell/network tools;
viết lại skill search/load/source-loader;
đưa registry mutation vào agent tools/call.
```

## 3. Live publisher wiring

`HttpMcpState::publish_notification` phải được gọi bởi live registry/control-plane mutation path, không chỉ được expose như helper:

```text
trusted operator/admin fixture
  -> shared live ToolRegistry mutation
  -> RegistryChange/RegistryEvent
  -> HttpMcpState subscriber/publisher
  -> matching HTTP session sender
  -> SSE stream
  -> JSON-RPC notification
```

Yêu cầu ownership:

```text
HTTP session và registry dùng cùng server state;
mutation không tạo registry riêng;
mutation rejected không publish event;
list_changed=false không publish notification;
session A/B không leak event;
registry/session mutex không giữ trong lúc send/await;
slow/closed sender bị bounded drop/disconnect;
```

Trusted mutation có thể dùng internal test/operator fixture. Không mở mutation trong `tools/list` hoặc `tools/call`, không dùng test-only env side-channel làm production authorization.

## 4. Live SSE integration test

Integration test phải:

```text
1. Tạo server state và live registry.
2. Tạo authenticated HTTP session A.
3. Initialize session A và lấy snapshot.
4. Mở GET events/SSE thật cho session A.
5. Trusted fixture mutate live registry, ví dụ Enabled -> Disabled.
6. Đọc bytes/event từ HTTP stream.
7. Parse notification `notifications/tools/list_changed`.
8. Xác nhận notification không có id.
9. Mở session B và xác nhận B không nhận event của A nếu policy/registry scope không phù hợp.
10. Đóng stream và xác nhận cleanup không panic.
```

Notification phải giữ contract:

```json
{"jsonrpc":"2.0","method":"notifications/tools/list_changed"}
```

Test không được gọi trực tiếp `publish_notification`, `broadcast::Sender.send` hoặc helper frame để thay cho mutation-to-SSE path.

## 5. Authentication integration

`McpAuthenticator` phải được dùng tại HTTP boundary. Test HTTP request thật:

```text
missing auth -> 401;
invalid/expired auth -> 401;
valid principal -> create/use session;
wrong principal -> 403/not_found policy;
principal không được project -> 403;
body project_id không override trusted context;
credential không xuất hiện response/log/error.
```

Test fixture auth phải tách principal/session ownership và không cho agent input tự cấp quyền.

Nếu production authentication provider chưa có, report phải ghi chính xác là test authenticator fixture, không claim production auth hoàn chỉnh.

## 6. Project A/B/global isolation

Dùng database/project/global skill fixtures và HTTP client thật:

```text
session A -> global + project A;
session B -> global + project B;
global-only -> global only;
A không thấy skill B;
body project_id B trong session A -> reject;
concurrent A/B không ghi đè context;
global result dùng GlobalSkillSourceLoader;
project result dùng FileService(A/B) đúng session.
```

Giữ guard regression:

```text
checksum mismatch;
revision mismatch;
selected skill ngoài discovery set;
scope mismatch;
source missing/stale;
absolute path/traversal attempt.
```

## 7. Snapshot/stale/refresh HTTP integration

Test đầy đủ:

```text
initialize session ở registry revision N;
mutation live lên N+1;
HTTP session nhận list_changed;
tools/list trước refresh vẫn theo snapshot N;
tools/call stale trả tool_snapshot_stale nếu policy yêu cầu;
re-initialize/refresh theo contract lấy snapshot N+1;
tools/list sau refresh phản ánh trạng thái mới;
tools/call sau refresh trả tool_disabled/tool_draining đúng status;
project_id và policy không đổi.
```

Không tự động cấp tool mới khi stale nếu contract chọn explicit refresh. Không để HTTP request tạo registry/snapshot riêng ngoài session.

## 8. No-replay reconnect integration

Giữ policy R5 Option B:

```text
session ID + authenticated owner reconnect;
`last_event_id` không replay event cũ;
server trả/gửi `refresh_required`;
client initialize/tools/list để lấy snapshot hiện tại;
sai owner bị reject;
closed/expired session trả stable error.
```

Test bằng HTTP request/SSE thật, không chỉ gọi parser:

```text
disconnect SSE;
reconnect đúng owner với last_event_id;
parse refresh_required;
refresh session;
reconnect sai owner -> reject;
```

## 9. Limits và timeout

Chốt cấu hình bounded:

```text
body max = 1 MiB hiện tại;
header max rõ ràng nếu framework hỗ trợ;
request timeout finite;
session max = 256;
idle expiry = 30 phút;
event queue = 64;
in-flight/session = 8;
```

Nếu framework không expose header limit trực tiếp, phải có middleware/parser guard hoặc report rõ limitation/blocker; không ghi PASS giả.

Test:

```text
oversized body -> stable 413/invalid;
oversized header -> reject;
request timeout -> stable timeout error;
session limit -> session_limit;
queue/in-flight overflow -> stable bounded behavior;
client disconnect không panic;
slow client không block registry/session khác.
```

Rate-limit platform đầy đủ tiếp tục Phase 4, nhưng R6 không được để resource unbounded.

## 10. Integration targets bắt buộc

Tạo hoặc hoàn thiện:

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
http_live_registry_mutation_to_sse
http_notification_session_isolation
http_auth_boundary
http_project_a_b_global_scope
http_snapshot_stale_refresh
http_no_replay_refresh_required
http_body_header_timeout_limits
http_healthz_readyz
```

Mọi test bắt buộc gửi HTTP request thật và đọc HTTP/SSE response thật.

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

Không dùng PASS của R5 làm evidence mới. Nếu bất kỳ integration target nào chưa tồn tại/chưa chạy, Phase 3 vẫn PARTIAL.

## 12. Report Revision 6

Sau implementation tạo:

```text
docs/mcp-tool/phase-3/revision-6-rp.md
```

Report phải tách rõ:

```text
live registry -> HTTP publisher wiring
SSE notification integration
session event isolation
authentication integration
A/B/global isolation
snapshot/stale/refresh HTTP parity
no-replay reconnect/refresh_required
body/header/timeout/session/queue/in-flight limits
health/readiness
Phase 2 stdio regression
passed/failed/ignored/blocked
working-tree/HEAD
remote exact-SHA CI hoặc NOT RUN
```

Không copy PASS từ R5 nếu command chưa chạy lại sau R6.

## 13. Acceptance Phase 3 / Revision 6

Chỉ kết luận:

```text
MCP Phase 3 / Revision 6: PASS local
```

khi đồng thời đạt:

```text
live ToolRegistry mutation publish tới đúng HTTP session;
SSE stream thật nhận notification hợp lệ;
notification không leak giữa sessions;
auth integration PASS;
project A/B/global isolation PASS;
HTTP tools/list/tools/call snapshot/stale/refresh parity PASS;
no-replay reconnect/refresh_required PASS;
body/header/timeout/session/queue/in-flight limits PASS;
healthz/readyz runtime PASS;
Phase 2 stdio regression PASS;
full cargo test --all-targets PASS;
git diff --check PASS.
```

Nếu live publisher, integration evidence, auth, isolation, snapshot parity hoặc limits chưa PASS thật, kết luận bắt buộc là:

```text
MCP Phase 3 / Revision 6: PARTIAL local
```

Remote exact-SHA CI ghi `NOT RUN` nếu chưa chạy. Không commit, push hoặc trigger remote CI nếu chưa được yêu cầu.
