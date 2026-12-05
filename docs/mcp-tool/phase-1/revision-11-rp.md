# ForgeRust MCP Tool — Phase 2 / Revision 11 Report

**Ngày / Date:** 2026-12-04  
**Trạng thái / Status:** PARTIAL local; Remote exact-SHA CI: NOT RUN

## Đã triển khai

- Giữ `McpServerState` làm owner của live `ToolRegistry`; session không tự bootstrap registry riêng.
- Thêm state facade cho trusted admin mutation, event drain và explicit session snapshot refresh.
- Session có bounded notification queue và stdio transport flushes queued JSON-RPC notifications before the next response.
- Thêm stable `ToolSnapshotStale` registry error mapping.
- Registry tiếp tục cung cấp `RegistryEvent`, safe `notifications/tools/list_changed` frame, admin actor boundary và invocation guard.
- `tools/call` lookup definition từ live registry, kiểm tra snapshot/status rồi dispatch qua `ToolHandler` và guard.

## Validation

Đã chạy PASS:

```text
cargo fmt
cargo fmt --check
cargo check --all-targets
cargo test --lib modules::mcp --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio -- --test-threads=1
git diff --check
```

Targeted MCP: **PASS** — 11 library tests và 2 stdio integration tests.

R11 chưa chạy lại `cargo test --all-targets` sau state/queue refactor; full suite PASS gần nhất được ghi ở R10/R9, không dùng làm evidence mới cho toàn bộ R11.

## Acceptance matrix

| Hạng mục | Kết quả |
|---|---|
| Live registry ownership | PASS code/targeted |
| Trusted admin authorization | PASS registry tests |
| Registry event semantics | PASS registry tests |
| Session notification queue model | PASS code/unit |
| Stdio notification flush implementation | PASS code path; no live mutation request available |
| Notification ordering integration | PARTIAL |
| Snapshot explicit refresh API | PASS code/unit |
| `ToolSnapshotStale` enforcement | PARTIAL: error type/mapping có, call chưa enforce stale revision |
| Live operator mutation harness | PARTIAL: internal facade có, chưa có stdio runtime operator fixture |
| Concurrent production drain harness | NOT IMPLEMENTED; invocation guard unit vẫn PASS |
| ToolHandler dispatch | PASS targeted |
| Phase 1 isolation/checksum/revision | PASS targeted |
| Full all-target regression after R11 | NOT RUN |

R11 chưa đạt PASS Phase 2 vì chưa có operator mutation trong cùng live stdio process, chưa có subscriber/ordering integration test thật, stale snapshot chưa được enforce trong `tools/call`, và chưa có barrier/channel concurrent drain harness.

## Regression and security

Không đưa mutation vào agent `tools/call`; actor Admin vẫn tách khỏi Agent. Notification không chứa handler, path, SQL, skill content hoặc secret. Project context, global/project loader, checksum/revision/status guards giữ nguyên.

## Release evidence

```text
HEAD: edbc75b4829c436c5b63e8c129c0bbf39096b010
Working tree: DIRTY
Release commit: NOT AVAILABLE
Remote exact-SHA CI: NOT RUN
Vendor Agent CLI: NOT AVAILABLE/NOT RUN
```

Ignored/blocked baseline vẫn giữ: graph migration cần `R6_ISOLATED_DATABASE_URL`; worker relation fixture thiếu production relation row. Compiler warnings hiện hữu không phải test failures.

## Việc còn lại cho R12

1. Tạo operator fixture gọi mutation trên cùng `McpServerState` mà stdio session đang dùng.
2. Parse sequence notification → response trong production stdio harness.
3. Enforce snapshot revision stale trong `tools/call`; refresh giữ nguyên project/policy.
4. Viết concurrent drain test với barrier/channel, không dùng sleep timing.
5. Chạy lại toàn bộ `cargo test --all-targets` sau các thay đổi.

## Kết luận

Phase 1 workflow: **PASS targeted local**. Revision 11 đã bổ sung ownership/queue/refresh foundation nhưng các acceptance runtime chính vẫn chưa đầy đủ. Trạng thái chính xác: **MCP Phase 2 / Revision 11: PARTIAL local**.
