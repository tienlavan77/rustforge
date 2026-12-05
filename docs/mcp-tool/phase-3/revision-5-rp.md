# ForgeRust MCP Tool — Phase 3 / Revision 5 Report

**Ngày / Date:** 2026-12-04  
**Trạng thái / Status:** PARTIAL local; Remote exact-SHA CI: NOT RUN

## Đã triển khai

- HTTP session có live registry revision atomic, snapshot revision và per-session bounded SSE sender.
- Session max 256, idle expiry 30 phút, body limit 1 MiB và in-flight limit 8.
- `tools/list` dùng session snapshot metadata; stale revision được phát hiện trước message processing.
- Shared HTTP `tools/call` delegate path giữ nguyên Phase 2 handler.
- Thêm reconnect policy **Option B — no replay**: nếu client gửi `last_event_id`, SSE trả notification `refresh_required`; client phải gọi initialize/tools/list để lấy snapshot mới.
- Reconnect vẫn yêu cầu authenticated owner qua session ID; session không bị takeover.
- Thêm `McpAuthenticator` boundary trait.
- SSE event stream bounded, keep-alive và disconnect-safe.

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
| Live registry revision foundation | PASS code |
| Per-session SSE isolation | PASS |
| No-replay reconnect policy | PASS code: `last_event_id` → `refresh_required` |
| Snapshot revision/stale foundation | PASS code |
| Body/session/event/in-flight limits | PASS code |
| HTTP tools/call shared path | PASS |
| Live registry mutation → HTTP SSE publisher | PARTIAL; control-plane mutation chưa gọi publisher |
| HTTP auth/A-B/global integration tests | NOT IMPLEMENTED |
| Snapshot refresh integration test | NOT IMPLEMENTED |
| Header limit test | PARTIAL |
| Health/readiness aliases | PASS |
| Phase 2 stdio regression | PASS |

## Known limitations

- `HttpMcpState::publish_notification` đã có nhưng chưa được tự động gọi từ live `ToolRegistry` mutation.
- Chưa có HTTP integration targets cho authentication, project A/B/global isolation, SSE notification và limits.
- Snapshot stale/refresh parity mới ở code foundation, chưa có HTTP request test đầy đủ.
- Header size và request timeout chưa có configuration riêng.
- Persistent admin API, audit, capability policy và rate limiting deferred Phase 4.
- Remote exact-SHA CI: **NOT RUN**.
- Working tree: **DIRTY**; release commit: **NOT AVAILABLE**.
- Vendor Agent SDK: **NOT AVAILABLE/NOT RUN**.

## Kết luận

R5 đã chốt no-replay reconnect policy, bounded session/in-flight behavior và refresh-required SSE contract. Live registry publisher wiring và HTTP integration evidence vẫn thiếu. Trạng thái chính xác: **MCP Phase 3 / Revision 5: PARTIAL local**.
