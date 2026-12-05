# ForgeRust MCP Tool — Phase 2 / Revision 9 Report

**Ngày / Date:** 2026-12-04  
**Trạng thái / Status:** PARTIAL local; Phase 1 regression PASS; Remote exact-SHA CI: NOT RUN

## Đã triển khai

- Mở rộng registry với `RegistryEvent`, revision/list visibility evidence và safe JSON-RPC `notifications/tools/list_changed` frame builder.
- Thêm `ToolRegistryAdmin` boundary với actor `Admin`/`Agent`; agent mutation bị từ chối trước khi registry thay đổi.
- Admin facade có register, publish, enable, begin_drain, disable và remove.
- Mutation hợp lệ tạo event; mutation rejected không tăng revision và không tạo event.
- Thêm active invocation counter và `ToolInvocationGuard`; guard drop luôn giảm active count.
- Disable/remove khi invocation đang chạy bị chặn bằng `ToolRegistryConflict`; sau guard drop mutation được phép.
- `tools/call` resolve `ToolDefinition`, kiểm tra snapshot/status và acquire guard trước khi gọi shared skill workflow. Handler enum được dùng để chọn flow thay vì danh sách tên hard-code cho dispatch.
- `tools/list` vẫn đọc session snapshot deterministic; Phase 1 public order được giữ ổn định.
- Bổ sung tests cho admin authorization, events, notification policy và in-flight mutation protection.

## Acceptance matrix

| Hạng mục | Kết quả |
|---|---|
| Trusted admin mutation boundary | PASS unit/service |
| Unauthorized agent mutation | PASS |
| Registry revision/event semantics | PASS |
| Schema hash/bootstrap/lifecycle | PASS |
| Invocation guard active count | PASS unit |
| Disable/remove protection while active | PASS unit |
| Handler lookup before shared domain call | PASS |
| Session snapshot in `tools/list` | PASS |
| Runtime notification queue/delivery over stdio | NOT IMPLEMENTED |
| Registry mutation wired to live MCP server state | PARTIAL |
| Explicit snapshot refresh/stale error | NOT IMPLEMENTED |
| Concurrent production drain harness | NOT IMPLEMENTED |
| HTTP/Streamable HTTP/Agent SDK | DEFERRED Phase 3 |

R9 chưa đạt PASS Phase 2 vì `ToolRegistryAdmin` hiện là internal service boundary và chưa có server control-plane path để mutation một registry đang phục vụ session; notification frame builder có test nhưng chưa có event subscriber/stdio queue flush; snapshot refresh/stale policy chưa expose; drain mới được kiểm thử ở registry unit level.

## Validation

Đã chạy PASS:

```text
cargo fmt
cargo check --all-targets
cargo test --lib modules::mcp --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio -- --test-threads=1 --nocapture
cargo test --test skill_load --test skill_source --test skills_agent_workflow --test skills_agent --test skills_cli --test skill_search --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
```

Full suite: **PASS** với 49 library tests và toàn bộ integration targets hiện có. Ignored: 2 test có điều kiện môi trường riêng — graph migration cần `R6_ISOLATED_DATABASE_URL`, worker relation fixture thiếu production relation row. Failed: **0**. Compiler warnings (`unused_mut`, `dead_code`, `rpassword`) không làm fail build.

## Bảo mật và scope

Không đưa registry mutation vào `tools/call`; không expose handler pointer, schema content, filesystem path, SQL hoặc credential. Project context và global/project loader boundaries của Phase 1 vẫn giữ nguyên. Agent session không được cấp `RegistryActor::Admin`; skill content không cấp quyền mutation.

## Working tree/release evidence

```text
HEAD: edbc75b4829c436c5b63e8c129c0bbf39096b010
Working tree: DIRTY
Release commit: NOT AVAILABLE
Remote exact-SHA CI: NOT RUN
Vendor Agent CLI: NOT AVAILABLE/NOT RUN
```

Không commit, push hoặc trigger remote CI trong R9.

## Còn lại cho Revision tiếp theo

1. Đưa registry state và admin service vào `McpServerState` sở hữu bởi server lifetime.
2. Thêm event subscriber/notification queue, flush `notifications/tools/list_changed` đúng JSON-RPC trước response kế tiếp.
3. Chọn và code snapshot policy B: mutation phát notification, session refresh explicit/internal, stale snapshot có typed error.
4. Bổ sung concurrent stdio drain harness xác nhận request đang chạy hoàn tất và request mới bị từ chối.
5. Giữ nguyên skill domain; không triển khai HTTP/SDK trong R9.

## Kết luận

Phase 1 skill/stdin workflow: **PASS local**. Phase 2 Revision 9 đã hoàn tất trusted mutation model, event semantics và invocation guard ở production registry layer, nhưng runtime event delivery, live server mutation wiring và snapshot refresh vẫn thiếu. Vì vậy trạng thái chính xác là **MCP Phase 2 / Revision 9: PARTIAL local**.
