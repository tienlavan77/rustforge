# MCP Tool Phase 3 — Revision 8 Report

Ngày nghiệm thu: 2026-12-05

## Contract freeze

HTTP/Streamable HTTP contract được đóng băng:

- `POST /api/mcp/sessions`: tạo authenticated session.
- `POST /api/mcp/sessions/{id}/messages`: JSON-RPC 2.0.
- `GET /api/mcp/sessions/{id}/events`: SSE keep-alive, bounded queue, no replay.
- `DELETE /api/mcp/sessions/{id}`: đóng session của đúng owner.
- Reconnect với `Last-Event-ID`/ `last_event_id` trả `refresh_required`, không replay event cũ.
- Session project binding là trusted context; tool arguments không được override `project_id`.
- Global-only khi `project_id = null`; project session thấy project của mình và global.
- Giới hạn giữ nguyên: body 1 MiB, header 16 KiB, 256 sessions, queue 64, 8 in-flight, idle 30 phút, request timeout 30 giây.
- `/healthz` liveness; `/readyz` database readiness và trả `draining` khi shutdown.
- Shutdown đánh dấu draining trước khi ngừng accept; request MCP mới nhận `503 server_draining`.

Các invariant project scope, FileService/global loader, checksum/revision/source guards, agent không có registry mutation vẫn giữ nguyên.

## Release and compatibility evidence

- **Protocol compatibility:** PASS local qua HTTP TCP loopback; initialize, notifications/initialized, ping, tools/list, skills_discover, skills_load error path, unknown method, close.
- **HTTP/stdio parity:** PASS tool names/order/schema và structured response contract.
- **Vendor Agent SDK:** NOT AVAILABLE/NOT RUN. Không có SDK trong repository hoặc môi trường; không thêm dependency giả.
- **Startup validation:** PASS invalid DATABASE_URL, JWT secret, port và worker limit đều fail closed trước database startup.
- **Production operator safety:** PASS; test side-channel bị bỏ qua khi `APP_ENV=production`.
- **Graceful shutdown:** PASS; new MCP work bị từ chối, readiness chuyển `draining`, stream đang mở không bị request mới làm gián đoạn.
- **SSE hardening:** PASS disconnect, repeated mutation, slow consumer, bounded queue và stream ownership.
- **Security/observability:** PASS local review; không log hoặc phản hồi Authorization, JWT, DB credential/URL, absolute source path, skill content hay internal handles.

Runbook triển khai: [release-runbook.md](release-runbook.md).

## Files changed

- `src/modules/mcp/http.rs`: draining state và fail-closed request middleware.
- `src/modules/mcp/server.rs`: production guard cho operator side-channel.
- `src/modules/health/dto.rs`, `src/modules/health/handler.rs`: draining readiness.
- `src/bootstrap/startup.rs`: chuyển MCP transport sang draining trước shutdown.
- `tests/mcp_http_release.rs`
- `tests/mcp_http_startup.rs`
- `tests/mcp_http_shutdown.rs`
- `tests/mcp_http_compat.rs`
- `tests/mcp_http_sse_hardening.rs`
- `tests/mcp_http_security.rs`

## Validation

| Command / target | Result |
|---|---|
| `cargo fmt --check` | PASS |
| `cargo check --all-targets` | PASS |
| R8 release/startup/compat/shutdown targets | PASS — 5 tests |
| R7 security/SSE targets | PASS |
| `git diff --check` | PASS |
| Full `cargo test --all-targets --no-fail-fast -- --test-threads=1` | PASS — rerun after R8 changes |

Full regression: no failed tests; 2 existing tests remain explicitly ignored for `R6_ISOLATED_DATABASE_URL` and missing production `code_index_tests` fixture. Warnings are non-blocking existing warnings (`unused_mut`, unused legacy repository method, unused `rpassword`).

## Status

```text
contract freeze                                  PASS
protocol/HTTP/stdio parity                       PASS
Vendor Agent SDK                                 NOT AVAILABLE / NOT RUN
valid/invalid startup smoke                      PASS
graceful shutdown/readiness/in-flight            PASS
SSE disconnect/slow-consumer                      PASS
production operator channel disabled              PASS
security/deployment runbook                       PASS
secret-safe observability                         PASS local
Phase 2 stdio regression                          PASS
full regression                                   PASS
MCP Phase 3 / Revision 8                          PASS local — release-ready
Remote exact-SHA CI                               NOT RUN
Working tree                                      DIRTY (pre-existing and current uncommitted changes)
Release commit                                    NOT AVAILABLE
```

## Phase 4 handoff

MCP Phase 3 is release-ready locally. Phase 4 starts persistent admin API, explicit capability policy, audit evidence/approval policy, metrics and rate-limit operations. Control plane remains separate from agent data plane; project/session isolation, trusted authorization, bounded resources and secret-safe diagnostics remain mandatory.

