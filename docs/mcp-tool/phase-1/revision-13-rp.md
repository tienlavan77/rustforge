# ForgeRust MCP Tool — Phase 2 / Revision 13 Report

**Ngày / Date:** 2026-12-04  
**Trạng thái / Status:** PARTIAL local; Remote exact-SHA CI: NOT RUN

## Đã triển khai

- Bổ sung live `McpServerState` admin disable path dùng đúng registry/session state.
- Enforce stale snapshot trước `tools/call` và giữ explicit refresh semantics.
- Bổ sung concurrent drain harness thực tế bằng `tokio::sync::Barrier`, `oneshot`, `Arc<Mutex<ToolRegistry>>`:
  - task A giữ invocation guard;
  - admin begin_drain trên cùng registry;
  - call mới nhận `tool_draining`;
  - disable trước active count zero bị `ToolRegistryConflict`;
  - release task A, guard drop, disable sau đó thành công.
- Giữ agent mutation boundary ngoài `tools/call`, không thêm registry mutation vào MCP tools.

## Validation

Đã chạy:

```text
cargo fmt
cargo check --all-targets
cargo test --lib modules::mcp --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio -- --test-threads=1
git diff --check
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Kết quả:

```text
MCP library tests: 13 passed, 0 failed
MCP stdio tests: 2 passed, 0 failed
Full all-targets suite: PASS
Failed: 0
Ignored: 2 environment-specific tests
```

Ignored tests thực tế: graph migration cần `R6_ISOLATED_DATABASE_URL`; worker relation fixture thiếu production relation row. Compiler warnings hiện hữu không phải failure.

## Acceptance matrix

| Hạng mục R13 | Kết quả |
|---|---|
| Live state ownership | PASS targeted |
| Trusted admin boundary | PASS registry/server tests |
| Live mutation event/queue path | PARTIAL; internal state facade có, chưa có stdio operator transport |
| Notification serialization | PASS unit |
| Notification ordering qua stdout | NOT IMPLEMENTED production-like |
| Snapshot stale/refresh | PASS targeted |
| Concurrent drain barrier/channel | PASS |
| ToolHandler dispatch | PASS |
| Phase 1 isolation/checksum/revision | PASS full suite |
| Full all-target regression | PASS |

R13 vẫn PARTIAL vì chưa có trusted operator/test transport chạy mutation trên cùng live stdio process rồi parse sequence notification → response qua stdout. Agent không thể mutate registry qua tools/call theo đúng security boundary; phần còn thiếu là test transport nội bộ, không phải mở quyền agent.

## Security and scope

Agent actor bị từ chối mutation; không có registry mutation tool trong `tools/list`. Notification không chứa handler, path, SQL, skill content hoặc secret. Project context, policy, FileService/global loader và checksum/revision/status guards giữ nguyên.

## Release evidence

```text
HEAD: edbc75b4829c436c5b63e8c129c0bbf39096b010
Working tree: DIRTY
Release commit: NOT AVAILABLE
Remote exact-SHA CI: NOT RUN
Vendor Agent CLI: NOT AVAILABLE/NOT RUN
```

Không commit, push hoặc trigger remote CI trong R13.

## Việc còn lại

1. Tạo internal trusted operator transport có cùng framing/flush path với stdio, không expose qua agent.
2. Mutation live → subscriber/session queue → notification line → response kế tiếp và parse ordering.
3. Thêm test Draft/invalid/Agent mutation không tạo event/notification.
4. Chạy lại full regression sau transport harness.

## Kết luận

Phase 1 skill workflow/isolation: **PASS local**. Concurrent drain và stale enforcement đã có evidence; notification ordering production-like vẫn thiếu. Trạng thái chính xác: **MCP Phase 2 / Revision 13: PARTIAL local**.
