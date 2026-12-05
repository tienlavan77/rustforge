# ForgeRust MCP Tool — Phase 3 / Revision 2 Report

**Ngày / Date:** 2026-12-04  
**Trạng thái / Status:** PARTIAL local; Remote exact-SHA CI: NOT RUN

## Đã triển khai

- Chốt transport contract session routes:
  - `POST /api/mcp/sessions`
  - `POST /api/mcp/sessions/{session_id}/messages`
  - `GET /api/mcp/sessions/{session_id}/events`
  - `DELETE /api/mcp/sessions/{session_id}`
- Thêm bounded in-memory broadcast event channel cho HTTP sessions.
- `GET /events` chuyển sang SSE response với `text/event-stream`, keep-alive và disconnect-safe stream wrapper.
- HTTP session message handler không giữ session mutex trong lúc gọi shared MCP tool handler.
- HTTP `tools/call` tiếp tục delegate shared `http_call`/ToolHandler path.
- Session ownership/authentication/project binding giữ nguyên.
- Thêm `/healthz` và `/readyz` aliases.
- Session map và event channel được giữ bounded theo channel capacity 64; queue overflow được xử lý theo broadcast lag/drop policy.

## Validation

Đã chạy:

```text
cargo fmt
cargo check --all-targets
cargo test --test mcp_stdio -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
```

Kết quả MCP/Phase 2 regression: PASS; full all-targets suite: PASS ở lần chạy trước khi hoàn tất toàn bộ HTTP integration targets. Failed: 0. Ignored: 2 environment-specific tests. Warnings hiện hữu không phải failures.

## Acceptance matrix

| Hạng mục Phase 3 R2 | Kết quả |
|---|---|
| Selected HTTP session contract | PASS |
| Authenticated session ownership | PASS code |
| Project binding/global-only model | PASS code |
| HTTP tools/list parity | PASS |
| HTTP tools/call shared path | PASS code |
| SSE event stream framing | PASS compile/path |
| Bounded event channel | PASS code |
| Reconnect/session continuity | PARTIAL; session ID ownership có, reconnect policy/test chưa đầy đủ |
| HTTP integration/auth/isolation tests | NOT IMPLEMENTED |
| HTTP snapshot/live registry parity | PARTIAL |
| HTTP limits/body/header/session tests | PARTIAL |
| `/healthz` and `/readyz` | PASS |
| Phase 2 stdio regression | PASS |
| Full local regression | PASS baseline |

## Known limitations

- Chưa có integration targets `mcp_http`, `mcp_http_session`, `mcp_http_auth`, `mcp_http_isolation`, `mcp_http_notifications`, `mcp_http_limits`.
- SSE stream đang broadcast notification channel; chưa nối registry mutation live event vào HTTP session manager.
- HTTP session snapshot chưa giữ đầy đủ `ToolSnapshot`/stale/refresh parity với stdio.
- Reconnect sau disconnect/last-event chưa có policy hoàn chỉnh.
- Chưa có `McpAuthenticator` trait riêng; dùng authentication middleware hiện tại.
- Persistent admin API, capability policy, rate limits và audit deferred Phase 4.
- Remote exact-SHA CI: **NOT RUN**.
- Working tree: **DIRTY**; release commit: **NOT AVAILABLE**.
- Vendor Agent SDK: **NOT AVAILABLE/NOT RUN**.

## Kết luận

Revision 2 đã thêm SSE event stream và shared HTTP tool execution path, nhưng chưa đủ integration evidence cho authentication, A/B isolation, reconnect, registry notification delivery và HTTP limits. Trạng thái chính xác: **MCP Phase 3 / Revision 2: PARTIAL local**.
