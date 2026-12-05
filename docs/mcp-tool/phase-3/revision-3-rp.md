# ForgeRust MCP Tool — Phase 3 / Revision 3 Report

**Ngày / Date:** 2026-12-04  
**Trạng thái / Status:** PARTIAL local; Remote exact-SHA CI: NOT RUN

## Đã triển khai

- HTTP session event channel chuyển sang per-session `broadcast::Sender`, tránh leak notification giữa session A/B.
- `GET /api/mcp/sessions/{id}/events` sử dụng SSE thật với keep-alive và disconnect-safe stream.
- Session tạo channel bounded capacity 64; overflow được xử lý theo broadcast lag/drop semantics.
- Thêm `DefaultBodyLimit::max(1 MiB)` cho HTTP MCP routes.
- HTTP `tools/call` tiếp tục delegate shared MCP handler và giữ project/session binding.
- Session mutex không bị giữ trong lúc chạy tool hoặc giữ SSE stream.
- Reconnect bằng session ID + authenticated principal tiếp tục kiểm tra ownership; session state in-memory giữ nguyên khi client reconnect.
- `/healthz` và `/readyz` aliases tiếp tục hoạt động.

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

Full all-targets regression trước thay đổi HTTP channel đã PASS ở Revision 2; chưa có HTTP integration targets riêng trong repository. Warnings hiện hữu không phải failures.

## Acceptance matrix

| Hạng mục | Kết quả |
|---|---|
| Per-session event channel | PASS code |
| SSE event stream framing | PASS compile/path |
| Queue bounded | PASS |
| Session ownership/reconnect identity | PASS code |
| Body limit | PASS code |
| HTTP tools/call shared handler | PASS code |
| HTTP A/B integration tests | NOT IMPLEMENTED |
| HTTP auth integration tests | NOT IMPLEMENTED |
| HTTP notification integration tests | NOT IMPLEMENTED |
| HTTP snapshot/stale/refresh parity | PARTIAL |
| Header/session/in-flight limits | PARTIAL |
| Health/readiness aliases | PASS |
| Phase 2 stdio regression | PASS |

## Known limitations

- Chưa có các integration targets `mcp_http*` theo plan.
- Registry mutation chưa publish live events trực tiếp vào từng HTTP session channel; SSE channel hiện đã sẵn sàng nhưng chưa nối complete registry subscriber.
- HTTP session chưa lưu đầy đủ `ToolSnapshot`/live revision và chưa enforce stale/refresh parity như stdio.
- Reconnect giữ ownership qua session ID nhưng chưa có last-event replay hoặc idle timeout.
- Chưa có `McpAuthenticator` trait riêng; dùng auth middleware hiện tại.
- Persistent admin API, capability policy, rate limiting và audit deferred Phase 4.
- Remote exact-SHA CI: **NOT RUN**.
- Working tree: **DIRTY**; release commit: **NOT AVAILABLE**.
- Vendor Agent SDK: **NOT AVAILABLE/NOT RUN**.

## Kết luận

R3 đã hoàn thiện per-session SSE foundation, bounded body/event handling và ownership-safe reconnect path. HTTP integration evidence, live registry subscriber, snapshot parity và security/limits tests vẫn thiếu. Trạng thái chính xác: **MCP Phase 3 / Revision 3: PARTIAL local**.
