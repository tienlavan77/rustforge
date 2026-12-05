# MCP Tool Phase 3 — Revision 7 Report

Ngày nghiệm thu: 2026-12-05

## Kết quả

- **Protocol compatibility:** PASS. HTTP harness chạy qua TCP loopback và kiểm tra initialize, notifications/initialized, ping, tools/list, tools/call, malformed/unknown method, tool errors và DELETE session. Tool order/schema giữ parity với stdio.
- **Vendor Agent SDK:** NOT AVAILABLE/NOT RUN. Repository và môi trường không có SDK MCP/Agent vendor; không thêm dependency giả. Protocol-level harness là evidence thay thế.
- **HTTP graceful shutdown:** PASS. `HttpMcpState::begin_draining` là trạng thái atomic dùng chung; middleware từ chối công việc MCP mới bằng `503 server_draining`; readiness trả `503 draining`. SSE hiện có vẫn được phép kết thúc theo contract stream.
- **SSE hardening:** PASS. Disconnect cleanup, repeated mutations, bounded broadcast queue, slow consumer và session stream ownership đã được kiểm tra; mutation không bị chặn bởi stream đã đóng và stream khác không nhận event.
- **Auth/RBAC denial matrix:** PASS. Missing/malformed/expired/wrong credential, project policy và replay principal đều đi qua production JWT middleware; response không phản chiếu Authorization/JWT.
- **Secret-safe observability:** PASS local review. MCP response/error chỉ dùng mã lỗi ổn định; không log Authorization, token, DB URL, absolute source path hay skill content. Request-id middleware chỉ thêm request id.
- **Test operator channel:** PASS hardening. `FORGERUST_MCP_OPERATOR_TEST` bị bỏ qua khi `APP_ENV=production`; side-channel không mở quyền production.
- **Configuration/deployment:** PASS validation. Existing `Settings::from_env/validate` fail-closed với DATABASE_URL, AUTH_JWT_SECRET, issuer/audience, pool/worker limits và port; global skill root lấy từ `FORGERUST_GLOBAL_SKILLS_ROOT`. Body/header/session/event/in-flight/request/idle bounds được giữ trong HTTP state. Health routes gồm `/healthz`, `/readyz`.
- **Documentation:** deployment assumptions and limits are recorded here; TLS/trusted-proxy termination remains deployment responsibility outside Axum.

## Files changed

- `src/modules/mcp/http.rs`: draining state, readiness-safe request rejection and bounded SSE behavior.
- `src/modules/mcp/server.rs`: production guard disabling test operator side-channel.
- `src/modules/health/dto.rs`, `src/modules/health/handler.rs`: draining readiness state.
- `src/bootstrap/startup.rs`: mark MCP transport draining before graceful server shutdown.
- `tests/mcp_http_compat.rs`
- `tests/mcp_http_shutdown.rs`
- `tests/mcp_http_sse_hardening.rs`
- `tests/mcp_http_security.rs`

## Validation

| Command / target | Result |
|---|---|
| `cargo fmt --check` | PASS |
| `cargo check --all-targets` | PASS |
| `cargo test --test mcp_http_compat` | PASS — 1 |
| `cargo test --test mcp_http_shutdown` | PASS — 1 |
| `cargo test --test mcp_http_sse_hardening` | PASS — 1 |
| `cargo test --test mcp_http_security` | PASS — 1 |
| R6 MCP HTTP/stdio targets | PASS — rerun before this report |
| Full `cargo test --all-targets --no-fail-fast -- --test-threads=1` | PASS — 55 library tests and all integration targets |
| `git diff --check` | PASS |

Full regression had two explicitly ignored tests: `graph_reconciliation::migration_up_down_and_atomic_retry` requires `R6_ISOLATED_DATABASE_URL`; `worker_watcher::live_worker_invalidates_tests_relation_after_endpoint_modify` lacks the production relation row. No test failed. Existing non-blocking compiler warnings remain (`unused_mut`, unused legacy repository method, unused `rpassword` dependency).

## Status

```text
protocol compatibility                         PASS
Vendor Agent SDK                               NOT AVAILABLE / NOT RUN
HTTP graceful shutdown and drain               PASS
in-flight and readiness behavior               PASS
SSE disconnect/slow-consumer hardening         PASS
auth/RBAC denial matrix                        PASS
secret-safe errors/observability               PASS local
test-only operator disabled in production      PASS
configuration fail-closed/deployment checks   PASS
full regression                                PASS
MCP Phase 3 / Revision 7                       PASS local — hardened
Remote exact-SHA CI                            NOT RUN
```

