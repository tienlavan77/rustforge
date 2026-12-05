# MCP Tool Phase 3 — Revision 8
## Hướng dẫn release closure, compatibility evidence và operational handoff

> Ngày: 2026-12-05
>
> Nguồn: `docs/mcp-tool/phase-3/revision-7-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Kết luận Revision 7

R7 đã nghiệm thu:

```text
MCP Phase 3: PASS local — hardened
```

Evidence đã PASS:

```text
HTTP protocol compatibility
HTTP graceful shutdown/draining
SSE disconnect/slow-consumer hardening
auth/RBAC denial matrix
secret-safe errors/observability
test-only operator channel disabled in production
fail-closed configuration/deployment checks
Phase 2 HTTP/stdio regression
full cargo test --all-targets
git diff --check
```

Vendor Agent SDK:

```text
NOT AVAILABLE / NOT RUN
```

R8 không được viết lại transport hoặc mở thêm feature lớn. Mục tiêu là release closure, reproducible compatibility evidence và handoff sang Phase 4.

## 2. Phạm vi R8

Bắt buộc thực hiện hoặc ghi nhận rõ:

1. Freeze HTTP/Streamable HTTP contract hiện tại.
2. Reproducible protocol compatibility smoke.
3. SDK compatibility evidence nếu SDK xuất hiện; nếu không giữ `NOT AVAILABLE/NOT RUN`.
4. Production startup/shutdown smoke với configuration hợp lệ và invalid configuration.
5. Deployment/runbook và security assumptions.
6. Final full regression, working-tree và release evidence.
7. Phase 4 handoff cho admin API, capability policy và operations.

Không làm trong R8:

```text
đổi JSON-RPC/tool schema đã freeze;
đổi session/project/auth semantics;
persistent admin API — Phase 4;
full capability policy — Phase 4;
audit persistence/metrics/rate-limit platform — Phase 4;
HTTP transport thứ hai;
arbitrary filesystem/shell/network tools;
LLM/embedding/cross-language search.
```

## 3. Contract freeze

Ghi rõ contract cuối cùng trong report/runbook:

```text
HTTP session creation/message/events/close routes;
request/response media types;
SSE framing and keep-alive;
`notifications/tools/list_changed` format;
no-replay reconnect -> `refresh_required`;
authentication header/provider boundary;
project binding precedence;
body/header/session/event/in-flight/request/idle limits;
healthz/readyz behavior;
shutdown/draining behavior.
```

Các invariant không được thay đổi:

```text
project_id từ trusted server context, không tin agent body;
project A không thấy project B;
project_id=None là global-only;
global source dùng GlobalSkillSourceLoader;
project source dùng FileService(project_id);
checksum/revision/source guards giữ nguyên;
agent không có registry mutation capability;
```

Nếu cần thay đổi contract, phải mở revision/decision riêng; không âm thầm chỉnh trong R8.

## 4. Reproducible protocol smoke

Tạo hoặc giữ harness có thể chạy lặp lại, tối thiểu kiểm tra:

```text
create session;
initialize;
notifications/initialized;
ping;
tools/list;
skills_discover;
skills_load sau discovery evidence;
skills_discover_and_load;
SSE notification;
refresh sau `refresh_required`;
DELETE session;
```

Kiểm tra parity HTTP/stdio:

```text
same names/version/schema/order;
same bounded input behavior;
same content/reference bounds;
same checksum/revision errors;
same stale/draining/disabled mapping;
same project/global scope;
same structured result shape.
```

Harness phải dùng HTTP request/stream thật, không gọi domain function trực tiếp để thay protocol evidence.

## 5. Vendor SDK compatibility policy

Nếu Agent SDK/MCP SDK có sẵn:

```text
chạy client thật qua authenticated HTTP;
initialize/list/call;
đọc SSE list_changed;
refresh khi nhận refresh_required;
close/reconnect;
kiểm tra session ownership và project scope.
```

Nếu SDK vẫn không có:

```text
ghi chính xác Vendor Agent SDK: NOT AVAILABLE/NOT RUN;
ghi Protocol-level compatibility: PASS local;
không claim Vendor SDK compatibility PASS;
không thêm dependency giả hoặc mock gọi là SDK evidence.
```

SDK availability không làm mất protocol evidence, nhưng phải tách hai trạng thái trong report.

## 6. Production startup and shutdown smoke

Chạy binary/server bằng configuration test hợp lệ:

```text
startup registry and HTTP transport;
healthz returns liveness;
readyz returns ready after dependencies;
create/authenticate one session;
close session;
initiate graceful shutdown;
readiness changes to draining/not-ready;
new MCP request receives stable 503/server_draining;
in-flight request follows completion/timeout contract;
process exits without panic/hang.
```

Chạy negative startup checks:

```text
missing DATABASE_URL -> fail closed;
missing/invalid JWT secret/issuer/audience -> fail closed;
invalid bind/port/pool/worker limits -> fail closed;
production APP_ENV ignores operator test side-channel;
missing global root follows documented readiness/unavailable policy;
```

Không dùng credential thật trong smoke fixture hoặc report.

## 7. Deployment and security runbook

Hoàn thiện runbook tối thiểu:

```text
required environment/configuration;
TLS termination/trusted proxy responsibility;
JWT issuer/audience/secret ownership;
allowed bind/network exposure;
project registration and root binding;
global skill root provisioning;
body/header/session/queue/in-flight/timeouts;
health/readiness probes;
graceful shutdown signal;
log redaction requirements;
operator test flag prohibition in production;
rollback/disable procedure.
```

Security assumptions phải ghi rõ:

```text
HTTP endpoint không tự có arbitrary filesystem/shell/network;
proxy/TLS identity phải được deployment kiểm soát;
Authorization không log;
skill content chỉ xuất hiện trong tool result hợp lệ;
operator/admin control plane tách data plane;
```

Không ghi token, password, database URL hoặc private key vào runbook.

## 8. Observability closure

Xác minh các field vận hành đã PASS ở R7 không làm lộ dữ liệu:

```text
request/session correlation ID;
tool name/version;
registry revision;
status/error kind;
latency/count/queue lag;
active session/in-flight count;
```

Test hoặc review phải xác nhận không có:

```text
Authorization/JWT;
DB credential/URL;
absolute source path;
skill content/reference body;
SQL có secret;
FileService/internal handles.
```

Không đổi wire response để phục vụ log/metrics.

## 9. Tests bắt buộc

Tạo hoặc mở rộng targets tương đương:

```text
tests/mcp_http_release.rs
tests/mcp_http_startup.rs
tests/mcp_http_shutdown.rs
tests/mcp_http_compat.rs
```

Coverage tối thiểu:

```text
frozen_protocol_smoke
http_stdio_parity
startup_valid_configuration
startup_invalid_configuration_fails_closed
production_operator_channel_disabled
graceful_shutdown_readiness_and_inflight
healthz_readyz_probe
secret_redaction_review/test
```

Nếu R7 đã có target bao phủ, chạy lại và ghi evidence; không tạo duplicate test không cần thiết.

## 10. Validation bắt buộc

Sau mọi thay đổi R8 chạy lại:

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
cargo test --test mcp_http_release --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_startup --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --test skill_load --test skill_source --test skills_agent_workflow --test skills_agent --test skills_cli --test skill_search --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

Report phải phân biệt:

```text
passed
failed
ignored
blocked
warnings
Vendor Agent SDK available/not available
Remote exact-SHA CI run/not run
working tree clean/dirty
release commit available/not available
```

Không copy PASS của R7 nếu command chưa chạy lại sau R8 changes.

## 11. Report Revision 8

Sau implementation/verification tạo:

```text
docs/mcp-tool/phase-3/revision-8-rp.md
```

Report phải gồm:

```text
Phase 3 contract freeze
protocol/HTTP/stdio parity
Vendor SDK status
production startup smoke
invalid configuration fail-closed smoke
graceful shutdown/readiness/in-flight
operator channel production disablement
security/deployment runbook
observability/redaction
Phase 2 regression
full validation
passed/failed/ignored/blocked
working-tree/HEAD/release evidence
remote exact-SHA CI hoặc NOT RUN
Phase 4 handoff
```

## 12. Acceptance Phase 3 / Revision 8

Chỉ kết luận:

```text
MCP Phase 3: PASS local — release-ready
```

khi đồng thời đạt:

```text
R7 hardened behavior vẫn PASS;
contract freeze documented;
protocol smoke reproducible;
HTTP/stdio parity PASS;
Vendor SDK PASS nếu available, hoặc NOT AVAILABLE/NOT RUN ghi trung thực;
valid/invalid startup smoke PASS;
graceful shutdown/readiness/in-flight PASS;
production operator side-channel disabled;
security/deployment runbook complete;
secret-safe observability PASS;
full cargo test --all-targets PASS;
git diff --check PASS.
```

Nếu còn thiếu test startup/shutdown, contract, release evidence hoặc một hardening regression, dùng:

```text
MCP Phase 3 / Revision 8: PARTIAL local
```

Remote exact-SHA CI ghi `NOT RUN` nếu chưa chạy. Không commit, push hoặc trigger remote CI nếu chưa được yêu cầu.

## 13. Handoff Phase 4

Sau khi R8 đạt release-ready:

```text
MCP Phase 3: PASS local — release-ready;
MCP Phase 4: bắt đầu persistent admin API, capability policy, audit evidence, approval policy, metrics/rate limits và operations.
```

Phase 4 phải tiếp tục giữ nguyên:

```text
control plane != data plane;
agent không tự đăng ký/xóa tool;
project/session isolation;
trusted authentication/authorization;
bounded resources;
secret-safe logs/errors.
```
