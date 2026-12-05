# ForgeRust MCP Tool — Phase 3 / Revision 4 Report

**Ngày / Date:** 2026-12-04  
**Trạng thái / Status:** PARTIAL local; Remote exact-SHA CI: NOT RUN

## Đã triển khai

- HTTP session state có per-session SSE sender, snapshot revision và static tool snapshot.
- Session lifecycle có giới hạn tối đa 256 session và idle expiry 30 phút.
- Tạo session dọn session idle và trả stable `session_limit` khi vượt giới hạn.
- Message path kiểm tra session expiry, cập nhật last activity và trả `session_expired` ổn định.
- `tools/list` trả tool snapshot cùng `snapshot_revision`.
- SSE stream dùng sender riêng của session, không broadcast giữa session khác.
- Event channel bounded 64; disconnect/lag không giữ registry lock.
- HTTP body limit 1 MiB vẫn được giữ.
- Shared HTTP tools/call, authentication ownership và project binding không đổi.

## Validation

Đã chạy:

```text
cargo fmt
cargo check --all-targets
cargo test --test mcp_stdio -- --test-threads=1
git diff --check
```

Kết quả:

```text
cargo check --all-targets: PASS
MCP stdio tests: 3 passed, 0 failed
Failed: 0
```

## Acceptance matrix

| Hạng mục | Kết quả |
|---|---|
| Per-session SSE channel | PASS |
| Session snapshot revision | PASS code |
| Session max/idle bounds | PASS code |
| Body limit | PASS |
| Ownership/reconnect expiry | PASS code |
| HTTP tools/call shared handler | PASS code |
| Live registry event → HTTP sessions | PARTIAL; publisher chưa nối live registry |
| HTTP A/B/auth integration tests | NOT IMPLEMENTED |
| Snapshot stale/refresh enforcement | PARTIAL |
| Last-Event-ID/replay | NOT IMPLEMENTED |
| Header/in-flight limits | PARTIAL |
| Health/readiness aliases | PASS |
| Phase 2 stdio regression | PASS |

## Known limitations

- `HttpMcpState::publish_notification` đã có nhưng chưa được gọi từ live `ToolRegistry` mutation/control plane.
- HTTP `tools/call` chưa dùng đầy đủ HTTP `ToolSnapshot`/stale/refresh policy như stdio.
- Chưa có HTTP integration targets cho auth, A/B isolation, SSE notifications và limits.
- Reconnect giữ session ID/owner nhưng chưa có Last-Event-ID replay.
- Chưa có `McpAuthenticator` trait riêng; dùng middleware auth hiện tại.
- Persistent admin API, audit, capability policy và rate limits deferred Phase 4.
- Remote exact-SHA CI: **NOT RUN**.
- Working tree: **DIRTY**; release commit: **NOT AVAILABLE**.
- Vendor Agent SDK: **NOT AVAILABLE/NOT RUN**.

## Kết luận

R4 đã hoàn thiện bounded HTTP session lifecycle, per-session SSE isolation, snapshot metadata và reconnect expiry foundation. Live registry subscriber, HTTP integration evidence, stale/refresh parity và replay policy vẫn thiếu. Trạng thái chính xác: **MCP Phase 3 / Revision 4: PARTIAL local**.
