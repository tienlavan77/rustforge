# ForgeRust MCP Tool — Phase 3 / Revision 7
## Hướng dẫn hardening HTTP/Streamable HTTP, SDK compatibility và release verification

> Ngày: 2026-12-05
>
> Nguồn: `docs/mcp-tool/phase-3/revision-6-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Kết luận Revision 6

Revision 6 đã nghiệm thu **MCP Phase 3: PASS local**.

Evidence đã PASS:

```text
live ToolRegistry -> HTTP publisher
SSE notification/session isolation
production JWT/RBAC boundary
project A/B/global isolation
snapshot/stale/refresh parity
no-replay reconnect/refresh_required
body/header/timeout/session/queue/in-flight limits
health/readiness
Phase 2 stdio regression
full cargo test --all-targets
```

Validation:

```text
MCP suites trực tiếp: 30 passed, 0 failed
Full all-targets: 55 library tests passed, không failed
Ignored: 2 environment-specific tests
Remote exact-SHA CI: NOT RUN
```

R7 không được lặp lại implementation đã PASS hoặc hạ thấp trạng thái R6. R7 tập trung vào compatibility, operational hardening và release evidence.

## 2. Phạm vi R7

Bắt buộc triển khai hoặc xác minh:

1. MCP Streamable HTTP protocol compatibility smoke.
2. Client/Agent SDK compatibility harness nếu SDK có trong môi trường.
3. HTTP graceful shutdown và in-flight request behavior.
4. SSE reconnect/disconnect/slow-consumer hardening.
5. Auth/RBAC denial-path hardening và secret-safety verification.
6. Deterministic observability: safe metrics/log fields, không lộ secret.
7. Production configuration validation và deployment documentation.
8. Full regression và release-readiness report.

Không làm trong R7:

```text
persistent admin API/capability policy đầy đủ/audit persistence — Phase 4;
rate-limit service nâng cao hoặc billing;
arbitrary filesystem/shell/network tools;
LLM/embedding/cross-language search;
watcher/incremental skill ingest;
viết lại shared skill domain hoặc tạo transport implementation thứ hai.
```

## 3. Protocol compatibility smoke

Xây dựng harness gửi HTTP/MCP messages theo contract Phase 3 đã chọn, không tạo protocol khác.

Phải xác minh:

```text
initialize với protocol versions được hỗ trợ;
notifications/initialized;
ping;
tools/list;
tools/call cho skills_discover;
tools/call cho skills_load sau discovery evidence;
tools/call cho skills_discover_and_load;
notifications/tools/list_changed;
malformed/unknown method và tool errors;
DELETE/close session;
```

Kiểm tra parity với stdio:

```text
same tool names/version/schema;
same deterministic tool order;
same bounded arguments;
same project/global scope;
same checksum/revision errors;
same stale/draining/disabled mapping;
same structured content shape.
```

Không gọi skill file trực tiếp trong harness. Mọi result phải đi qua HTTP server production path.

## 4. Agent SDK compatibility

Nếu Agent SDK/MCP client thực tế có sẵn trong môi trường:

```text
chạy compatibility smoke bằng client thật;
create/authenticate session;
initialize;
list tools;
call discover/load;
đọc SSE notification;
refresh sau refresh_required;
close session.
```

Nếu SDK không có trong repository hoặc môi trường:

```text
ghi rõ Vendor Agent SDK: NOT AVAILABLE/NOT RUN;
dùng protocol-level harness làm evidence thay thế;
không claim vendor SDK compatibility PASS;
không thêm dependency giả chỉ để tạo test pass.
```

SDK smoke không được bypass authentication, project binding, limits hoặc session ownership.

## 5. Graceful shutdown và in-flight behavior

Bổ sung shutdown contract cho HTTP server:

```text
ngừng nhận session/request mới;
health/readiness phản ánh draining/not-ready;
SSE streams được đóng bằng event/status ổn định;
in-flight skill call được hoàn tất hoặc cancellation theo timeout policy;
invocation guard luôn drop;
registry không xóa handler khi call còn chạy;
process exit không treo vì task/event channel.
```

Test concurrency bằng barrier/channel, không dùng sleep làm synchronization chính:

```text
request A đang chạy;
server shutdown/drain bắt đầu;
request B mới bị từ chối;
request A hoàn tất hoặc timeout đúng contract;
SSE client nhận close signal/EOF;
server task join sạch.
```

## 6. SSE hardening

Giữ semantics R6:

```text
no replay;
last_event_id -> refresh_required;
đúng authenticated owner;
queue bounded 64;
```

Bổ sung kiểm thử:

```text
client disconnect giữa event;
client disconnect nhiều lần;
slow consumer không block registry mutation/session khác;
broadcast lag xử lý ổn định;
SSE keep-alive không tạo skill/tool event giả;
stream không gửi event sang session khác;
close session dọn sender/task;
```

Không dùng unbounded channel hoặc giữ mutex trong lúc await SSE send.

## 7. Authentication/RBAC hardening

Kiểm tra denial paths trên HTTP wire:

```text
missing token;
malformed token;
expired token;
wrong signature/audience/issuer nếu provider yêu cầu;
user không có project membership;
user có project A gọi session B;
operator/admin boundary không bị body/header override;
replay session ID với principal khác;
```

Yêu cầu secret safety:

```text
Authorization header không vào response;
JWT claims nhạy cảm không log;
DB URL/password/token không vào error;
absolute source path không vào MCP result;
skill content không xuất hiện trong diagnostics ngoài tool result hợp lệ.
```

Không thay auth production middleware bằng test bypass trong production configuration.

## 8. Safe observability

Thêm hoặc xác minh log/metric fields bounded, có thể dùng:

```text
session lifecycle event;
project scope identifier không nhạy cảm;
registry revision;
tool name/version;
request outcome/error kind;
active sessions/in-flight count;
SSE queue lag/drop count;
request latency bucket.
```

Không ghi:

```text
Authorization header/JWT/token;
DB credentials;
absolute filesystem path;
skill content/reference body;
FileService handle;
SQL query có secret;
```

Observability không được làm thay đổi JSON-RPC/SSE stdout/wire contract và không được block request lâu dài.

## 9. Configuration/deployment validation

Document và test configuration tối thiểu:

```text
bind address/port;
trusted proxy/TLS assumptions;
JWT/RBAC configuration source;
global skill root;
database pool/readiness;
body/header/session/event/in-flight limits;
idle timeout/request timeout;
graceful shutdown timeout;
healthz/readyz routes.
```

Yêu cầu:

```text
missing required auth config -> fail closed/not ready;
missing global root theo policy -> not ready hoặc global feature unavailable typed;
invalid limit -> startup/config error;
production không bật test-only operator side-channel;
operator test env không cấp quyền cho agent.
```

Không ghi credential/token thật vào docs, fixture committed hoặc report.

## 10. Regression tests bắt buộc

Tạo hoặc mở rộng targets tương đương:

```text
tests/mcp_http_compat.rs
tests/mcp_http_shutdown.rs
tests/mcp_http_sse_hardening.rs
tests/mcp_http_security.rs
tests/mcp_http_observability.rs
```

Coverage tối thiểu:

```text
protocol_method_parity_with_stdio
agent_sdk_or_protocol_smoke
http_graceful_shutdown_drains_inflight
http_sse_disconnect_and_slow_consumer
http_auth_denial_matrix
http_no_secret_in_logs_or_errors
http_test_operator_channel_disabled_in_production
http_configuration_fail_closed
```

Nếu test target Phase 3 hiện tại đã bao phủ một mục, mở rộng target hiện có thay vì tạo duplicate behavior.

## 11. Validation bắt buộc

Chạy lại toàn bộ sau R7 changes:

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
cargo test --test mcp_http_compat --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_shutdown --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_sse_hardening --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_security --no-fail-fast -- --test-threads=1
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
Vendor Agent SDK available/not available
Remote exact-SHA CI run/not run
```

Không dùng PASS của R6 làm evidence mới cho R7 sau khi sửa code.

## 12. Report Revision 7

Sau implementation/verification tạo:

```text
docs/mcp-tool/phase-3/revision-7-rp.md
```

Report phải tách rõ:

```text
protocol compatibility
Agent SDK availability/smoke
HTTP graceful shutdown
in-flight/drain behavior
SSE disconnect/slow-consumer hardening
auth/RBAC denial matrix
secret-safe observability
configuration/deployment validation
Phase 3 integration regression
Phase 2 stdio regression
passed/failed/ignored/blocked
working-tree/HEAD
remote exact-SHA CI
```

## 13. Acceptance Phase 3 / Revision 7

R7 được kết luận:

```text
MCP Phase 3: PASS local — hardened
```

chỉ khi:

```text
Phase 3 R6 functionality vẫn PASS;
protocol-level HTTP parity smoke PASS;
SDK smoke PASS nếu SDK available, hoặc ghi NOT AVAILABLE/NOT RUN trung thực;
graceful shutdown/in-flight test PASS;
SSE disconnect/slow-consumer test PASS;
auth/RBAC denial matrix PASS;
secret-safe logs/errors PASS;
test-only operator channel bị vô hiệu trong production config;
configuration fail-closed/readiness tests PASS;
full cargo test --all-targets PASS;
git diff --check PASS.
```

Nếu SDK không có, không vì vậy mà đánh dấu SDK compatibility PASS; report phải tách `protocol PASS` và `Vendor SDK NOT AVAILABLE/NOT RUN`.

Nếu bất kỳ hardening test bắt buộc nào fail/chưa chạy, dùng:

```text
MCP Phase 3 / Revision 7: PARTIAL local
```

Remote exact-SHA CI ghi `NOT RUN` nếu chưa chạy. Không commit, push hoặc trigger remote CI nếu chưa được yêu cầu.

## 14. Handoff

Sau khi R7 PASS:

```text
MCP Phase 3: PASS local/hardened;
Phase 4: persistent admin API, capability policy, audit, metrics/rate limits và operations;
```

Không mở rộng arbitrary tools hoặc đưa admin capability vào data plane trong Phase 4 nếu chưa có authorization/audit policy độc lập.
