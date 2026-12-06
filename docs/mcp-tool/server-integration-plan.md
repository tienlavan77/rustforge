# ForgeRust MCP — Kế hoạch tích hợp vào `forgerust-server`

> Ngày: 2026-12-05
>
> Mục tiêu: tích hợp MCP HTTP/Streamable HTTP vào process `forgerust-server` đang chạy cho Agent SDK và remote MCP clients. Claude Code/Codex CLI không thuộc phạm vi kế hoạch này; chúng dùng project-local settings để tự spawn MCP stdio server theo `docs/mcp-tool/mcp-cli-config-plan.md`.
>
> Trạng thái: PLAN — chưa triển khai trong tài liệu này.

## 1. Mục tiêu và phạm vi

MCP có hai transport, phục vụ hai nhóm client khác nhau:

```text
CLI clients:
Claude/Codex -> project-local MCP settings -> tự spawn -> forgerust mcp-server -> stdin/stdout

SDK/remote clients:
Agent SDK/remote client -> HTTP/Streamable HTTP -> forgerust-server -> MCP state/domain services
```

Kế hoạch này chỉ chọn HTTP/Streamable HTTP cho **Agent SDK/remote clients** tích hợp vào `forgerust-server`. Không cấu hình Claude Code/Codex CLI qua HTTP trong tài liệu này; phần CLI settings/stdio nằm ở `mcp-cli-config-plan.md`.

Mục tiêu:

```text
một process server cho HTTP API và SDK MCP;
MCP HTTP dùng chung ToolRegistry/session/policy/skill services hiện có;
Agent SDK/remote client kết nối tới URL của server;
project context được bind theo authenticated session;
admin/control plane vẫn tách khỏi agent data plane;
stdio MCP vẫn do Claude/Codex CLI tự spawn theo project settings;
```

Không làm:

```text
không bỏ stdio MCP;
không tạo MCP implementation thứ hai;
không expose arbitrary shell/filesystem/network tools;
không cho agent mutate registry/admin state;
không hard-code JWT/password/database URL vào config hoặc source;
không claim Agent SDK/remote client integration PASS nếu chưa chạy client thật.
```

## 2. Kiểm tra hiện trạng trước khi sửa

Trước khi triển khai phải xác định bằng code và runtime:

```text
forgerust-server có đang mount MCP HTTP router không;
route contract thực tế là `/mcp` hay `/api/mcp/sessions...`;
HTTP server dùng AppState nào;
HttpMcpState có cùng ToolRegistry với stdio/control plane không;
JWT/RBAC middleware được gắn ở route nào;
project context được lấy từ principal/session creation ở đâu;
healthz/readyz có phản ánh MCP readiness không;
server startup/shutdown có gọi begin_draining không;
```

Smoke kiểm tra read-only:

```bash
curl -i http://127.0.0.1:<port>/healthz
curl -i http://127.0.0.1:<port>/readyz
```

Không ghi token hoặc credential vào shell history, report hay repository.

Nếu route MCP HTTP chưa được mount vào binary đang chạy, phải triển khai theo các bước dưới đây. Nếu route đã tồn tại, chỉ cần hoàn thiện wiring/config/test; không tạo route duplicate.

## 3. Kiến trúc mục tiêu

```text
Agent SDK / remote MCP client
        |
        | MCP HTTP / Streamable HTTP
        v
forgerust-server :<configured-port>
        |
        +-- authentication/JWT middleware
        +-- MCP session manager
        +-- trusted project binding
        +-- shared ToolRegistry
        +-- capability/policy admission
        +-- shared skill services
        +-- SSE/event publisher
        +-- health/readiness/draining
        |
        +-- existing ForgeRust API routes
```

Mọi transport phải dùng chung:

```text
ToolDefinition/ToolRegistry;
SkillSearchService;
SkillLoadService;
GlobalSkillSourceLoader;
FileService(project_id);
checksum/revision/source guards;
MCP error/result mapping;
policy/capability checks.
```

Không dùng process-global `CURRENT_PROJECT_ID`. Mỗi HTTP session phải giữ context riêng.

## 4. Chọn và freeze HTTP contract

Chọn đúng một contract đang được implementation hỗ trợ. Ưu tiên contract đã được các Phase 3 tests kiểm chứng:

```text
POST   /api/mcp/sessions
POST   /api/mcp/sessions/{session_id}/messages
GET    /api/mcp/sessions/{session_id}/events
DELETE /api/mcp/sessions/{session_id}
GET    /healthz
GET    /readyz
```

Nếu codebase thực tế đã freeze `/mcp` Streamable HTTP chuẩn, dùng `/mcp` và cập nhật tài liệu; không duy trì hai protocol implementations chỉ để tương thích tên route.

Contract phải ghi rõ:

```text
HTTP media types;
JSON-RPC methods initialize/initialized/ping/tools/list/tools/call;
SSE framing/keep-alive;
notifications/tools/list_changed;
Last-Event-ID/no-replay -> refresh_required;
401/403/404/409/429/503 mapping;
body/header/session/event/in-flight/request/idle limits;
draining behavior;
DELETE ownership.
```

## 5. Startup wiring vào `forgerust-server`

### 5.1 Build shared MCP state

Trong startup/bootstrap, tạo một `HttpMcpState` duy nhất từ các dependency production:

```text
Database pool;
Settings/configuration;
McpAuthenticator/JWT provider;
ToolRegistry/control-plane projection;
SkillSearchService;
SkillLoadService;
GlobalSkillSourceLoader;
project FileService factory;
policy/rate-limit/audit services.
```

State này phải được đưa vào router bằng `with_state`, không khởi tạo registry riêng trong từng handler hoặc từng request.

### 5.2 Mount router

Mount MCP router vào router chính của `forgerust-server` sau middleware cần thiết:

```text
request ID/correlation;
header/body limits;
authentication boundary;
MCP session ownership/project policy;
MCP routes;
```

Không mount admin mutation route trong agent MCP router. Admin routes phải giữ namespace control plane và role check riêng.

### 5.3 Readiness ordering

Startup order:

```text
load/validate configuration;
connect database;
apply/verify migrations theo deployment policy;
load registry/policy/audit state;
verify audit integrity;
reconcile live ToolRegistry;
construct HTTP router;
bind listener;
readyz chỉ trả ready sau dependency checks.
```

Nếu MCP registry/policy/audit dependency invalid:

```text
server fail closed hoặc readyz 503 theo contract;
không nhận MCP request với projection chưa verified;
không trả SQL/path/credential trong response.
```

## 6. Authentication và project binding

HTTP client phải authenticate trước khi tạo/use session.

Session creation phải:

```text
lấy principal từ production JWT middleware;
kiểm tra role/membership/project authorization;
bind trusted project context;
ghi session owner;
không tin project_id từ tool arguments;
không cho session A truy cập project B;
project_id = None -> global-only;
```

Không đặt token trực tiếp trong URL. Không log Authorization header hoặc JWT claims nhạy cảm.

Cho Agent SDK/remote clients, credential phải được cấp qua secret/header mechanism của client/deployment, không commit vào `.mcp.json`, shell script hoặc report. Claude Code/Codex CLI local dùng stdio process do project-local settings spawn, nên không đi qua HTTP authentication của kế hoạch này.

## 7. Graceful shutdown và process lifecycle

`forgerust-server` phải quản lý MCP lifecycle cùng HTTP lifecycle:

```text
shutdown signal;
HttpMcpState::begin_draining();
readyz -> 503 draining;
MCP request mới -> 503 server_draining;
in-flight request hoàn tất hoặc timeout theo contract;
SSE streams close bounded;
registry/session tasks join sạch;
process exit không panic/hang.
```

Khi tích hợp thành công, lệnh dưới đây vẫn là đường chạy chính cho Claude/Codex CLI thông qua project-local MCP settings:

```bash
forgerust mcp-server --project-root "$PWD"
```

`forgerust-server` HTTP không thay thế process stdio của Claude/Codex CLI. HTTP/Streamable HTTP trong kế hoạch này chỉ phục vụ Agent SDK/remote clients. Claude/Codex sẽ tự spawn process stdio riêng theo settings của từng project.

## 8. Client boundary

Phần này không cấu hình Claude Code hoặc Codex CLI. Hai client đó dùng project-local settings và tự spawn `forgerust mcp-server` bằng stdio theo `docs/mcp-tool/mcp-cli-config-plan.md`.

HTTP/Streamable HTTP thuộc về Agent SDK và remote MCP clients:

```text
Agent SDK / remote client
        -> authenticated HTTP/Streamable HTTP
        -> forgerust-server
```

Nếu cần kiểm thử HTTP client, chỉ ghi evidence cho:

```text
MCP protocol compatibility: PASS/FAIL;
Agent SDK availability: PASS/NOT AVAILABLE/NOT RUN;
remote client smoke: PASS/NOT RUN;
```

Không ghi Claude Code/Codex CLI HTTP smoke trong report của kế hoạch này. Claude/Codex stdio smoke thuộc CLI settings plan.

## 9. Tests bắt buộc

Tạo hoặc mở rộng targets phù hợp, không duplicate Phase 3 tests nếu đã có coverage:

```text
tests/mcp_server_integration.rs
tests/mcp_http_client_smoke.rs
tests/mcp_server_lifecycle.rs
```

Coverage:

```text
running forgerust-server exposes MCP route;
healthz/readyz on same listener;
create authenticated session;
initialize/initialized/ping/tools/list/tools/call;
SSE list_changed and refresh_required;
project A/B/global isolation;
admin route remains separate;
MCP and existing API routes coexist;
server drain rejects new MCP work;
in-flight request lifecycle;
restart/reconcile persisted state;
production operator channel disabled;
secret-safe response/log review;
wrong route/method/media type bounded errors.
```

Client evidence nếu Agent SDK/remote client có sẵn:

```text
Agent SDK HTTP smoke: PASS/NOT RUN;
remote MCP client smoke: PASS/NOT RUN;
```

Không gọi subprocess stdio của Claude/Codex là HTTP integration; cũng không gọi protocol harness là vendor SDK smoke.

## 10. Validation và run procedure

Sau implementation:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
```

Chạy app thật bằng project run procedure, sau đó kiểm tra wire:

```bash
curl -i http://127.0.0.1:<port>/healthz
curl -i http://127.0.0.1:<port>/readyz
```

MCP smoke phải gửi HTTP request thật tới `forgerust-server`, không gọi domain function trực tiếp. Dừng/chạy lại server chỉ khi user/deployment owner cho phép; không tự restart production process.

## 11. Acceptance

Kết luận tích hợp thành công khi:

```text
forgerust-server expose health/API/MCP HTTP cho Agent SDK/remote clients;
MCP session/auth/project binding chạy trên listener thật;
Claude/Codex CLI vẫn dùng project-local stdio settings;
HTTP và stdio dùng chung tool/schema/service;
admin control plane vẫn tách data plane;
shutdown/readiness/limits/security giữ nguyên;
full regression PASS;
git diff --check PASS.
```

Report phải dùng phân loại:

```text
MCP HTTP integrated into forgerust-server for Agent SDK: PASS local
Agent SDK client smoke: PASS/NOT RUN
Remote MCP client smoke: PASS/NOT RUN
Claude/Codex CLI stdio settings: tracked separately
Production deployment: NOT VERIFIED nếu chưa có environment/authorization
```

Không dùng `Vendor Agent SDK: PASS` nếu SDK không được cài và chạy.

## 12. Deliverables

Sau implementation tạo:

```text
docs/mcp-tool/server-integration-report.md
```

Report phải ghi:

```text
route contract thực tế;
startup/state wiring;
auth/project binding;
health/readiness/drain;
Agent SDK/remote client status;
Claude/Codex CLI stdio settings tracked in `mcp-cli-config-plan.md`;
HTTP/stdio parity;
security/secret safety;
commands/tests thực sự chạy;
passed/failed/ignored/blocked/not-run;
working tree/HEAD;
remote CI status.
```

Nếu chỉ viết kế hoạch mà chưa code/test, không ghi `integrated PASS`; ghi:

```text
MCP HTTP server integration: PLAN ONLY
```
