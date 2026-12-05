# MCP Tool Phase 3 — Revision 6 Report

Ngày nghiệm thu: 2026-12-05

## Kết quả

Revision 6 đã hoàn tất các mục còn thiếu ở local production path:

- **Live registry → HTTP publisher:** `HttpMcpState` sở hữu một `ToolRegistry` dùng chung. `ToolRegistryAdmin` là boundary trusted; mutation hợp lệ drain `RegistryEvent` và gửi `notifications/tools/list_changed` tới session HTTP đã initialize. Mutation bị từ chối không phát event; event không đi sang registry/server state khác.
- **HTTP integration:** test chạy qua router production trên TCP loopback thật, dùng JWT production middleware và role đọc từ MariaDB. Có kiểm tra missing/invalid/expired token, session ownership, Admin project policy, project A/B/global và context không bị body override.
- **Snapshot/stale/refresh:** `tools/list` giữ snapshot cũ; `tools/call` trả `tool_snapshot_stale` sau mutation; `initialize` refresh lại snapshot và giữ nguyên project/policy; status `draining`/ `disabled` được phản ánh sau refresh.
- **Reconnect/no replay:** SSE nhận `refresh_required` khi có `Last-Event-ID`/`last_event_id`; không replay event cũ; sai owner, session expired và session đã close đều bị từ chối ổn định.
- **Limits:** body 1 MiB, aggregate request headers 16 KiB, request timeout hữu hạn cho request/response (SSE loại trừ), tối đa 256 session, idle 30 phút, tối đa 8 request/session, một SSE stream/session và queue broadcast 64. Các giới hạn có test wire-level.
- **Shared handler:** HTTP và stdio đi qua cùng admission/skill execution path; invocation guard RAII bảo vệ mutation khi tool đang chạy.
- **Health:** `/healthz` và `/readyz` được kiểm tra qua TCP cùng alias canonical.

## Validation evidence

| Lệnh / suite | Kết quả |
|---|---|
| `cargo fmt --check` | PASS |
| `cargo check --all-targets` | PASS |
| `cargo test --lib modules::mcp --no-fail-fast -- --test-threads=1` | PASS — 16 tests |
| `cargo test --test mcp_http` | PASS — 1 |
| `cargo test --test mcp_http_auth` | PASS — 1 |
| `cargo test --test mcp_http_isolation` | PASS — 1 (fixture subprocess kiểm tra global root) |
| `cargo test --test mcp_http_limits` | PASS — 5 |
| `cargo test --test mcp_http_notifications` | PASS — 1 |
| `cargo test --test mcp_http_session` | PASS — 2 |
| `cargo test --test mcp_stdio` | PASS — 3 |
| `git diff --check` | PASS |

Tổng các suite MCP chạy trực tiếp trong revision này: **30 passed, 0 failed**. Cargo warnings hiện có là warning không chặn build (`unused_mut`, dead code repository cũ, dependency `rpassword`).

## Trạng thái

```text
live registry -> HTTP publisher wiring       PASS
SSE notification/session isolation            PASS
production JWT/RBAC boundary                 PASS
project A/B/global isolation                 PASS
snapshot/stale/refresh parity               PASS
no-replay reconnect                          PASS
body/header/timeout/session/queue limits     PASS
health/readiness aliases                     PASS
Phase 2 stdio regression                     PASS
MCP Phase 3 / Revision 6                     PASS local
Remote exact-SHA CI                          NOT RUN
```

## Full regression

`cargo test --all-targets --no-fail-fast -- --test-threads=1`: **PASS**.

- 55 library tests passed.
- All API, auth, project, graph, search, skill, worker and MCP targets passed.
- 2 tests ignored with explicit reasons: `graph_reconciliation::migration_up_down_and_atomic_retry` requires `R6_ISOLATED_DATABASE_URL`; `worker_watcher::live_worker_invalidates_tests_relation_after_endpoint_modify` lacks the production relation row.
- No test failed.

Remote exact-SHA CI: **NOT RUN**.

