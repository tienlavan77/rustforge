# ForgeRust MCP Tool — Phase 2 / Revision 12 Report

**Ngày / Date:** 2026-12-04  
**Trạng thái / Status:** PARTIAL local; Remote exact-SHA CI: NOT RUN

## Đã triển khai R12

- Enforce snapshot revision trong `tools/call`: nếu live registry revision lớn hơn session snapshot, trả `tool_snapshot_stale` trước khi dispatch.
- Thêm live disable facade trên `McpServerState`, dùng cùng registry đang phục vụ session.
- Giữ explicit refresh semantics: refresh cập nhật snapshot nhưng không đổi project context/policy.
- Giữ bounded notification queue và transport flush path trước response kế tiếp.
- Registry event, admin authorization, invocation guard và `ToolHandler` dispatch tiếp tục dùng chung production path.
- Thêm test stale snapshot: mutation live → call cũ trả `tool_snapshot_stale`; refresh → status live được áp dụng (`tool_disabled`).

## Validation thực tế

Đã chạy:

```text
cargo fmt
cargo check --all-targets
cargo test --lib modules::mcp --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
```

Kết quả:

```text
MCP library tests: 12 passed, 0 failed
MCP stdio tests: 2 passed, 0 failed
Full all-targets suite: passed
Ignored: 2 environment-specific tests
Failed: 0
```

Ignored test thực tế gồm graph migration cần `R6_ISOLATED_DATABASE_URL` và worker relation fixture đang thiếu production relation row. Warnings hiện hữu (`unused_mut`, dead code, `rpassword`) không phải test failures.

## Acceptance matrix

| Hạng mục R12 | Kết quả |
|---|---|
| Live `McpServerState` ownership | PASS code/unit |
| Trusted admin live mutation facade | PARTIAL; disable path có, chưa có complete operator runtime harness |
| Registry event subscriber | PARTIAL; queue/event API có, chưa có live stdio mutation subscriber test |
| Notification JSON-RPC serialization | PASS unit/frame path |
| Notification ordering qua stdio | NOT PROVEN production; current stdin protocol không có admin mutation request |
| Snapshot stale enforcement | PASS unit |
| Explicit refresh semantics | PASS unit |
| ToolHandler dispatch | PASS targeted |
| Concurrent barrier/channel drain | NOT IMPLEMENTED |
| Phase 1 isolation/checksum/revision | PASS full regression |
| Full `cargo test --all-targets` after R12 | PASS |

R12 chưa đạt PASS Phase 2 vì chưa có concurrent in-flight drain harness bằng barrier/channel và chưa có production-like stdio operator transport chứng minh notification ordering sau live mutation. Notification queue hiện chỉ được flush khi đã có event queued; agent không thể tạo event qua `tools/call`, đúng boundary bảo mật nhưng cần operator harness riêng.

## Security/scope

Agent không có admin mutation capability; registry mutation không được đưa vào `tools/call`. Snapshot refresh giữ nguyên project context và capability policy. Project/global FileService, checksum, revision và status guards không thay đổi.

## Release evidence

```text
HEAD: edbc75b4829c436c5b63e8c129c0bbf39096b010
Working tree: DIRTY
Release commit: NOT AVAILABLE
Remote exact-SHA CI: NOT RUN
Vendor Agent CLI: NOT AVAILABLE/NOT RUN
```

Không commit, push hoặc trigger remote CI trong R12.

## Việc còn lại

1. Thêm operator/test transport nội bộ dùng cùng `McpServerState` và session, parse notification → response ordering qua stdout.
2. Viết concurrent drain harness với barrier/channel: call A giữ guard, drain chặn call B, release A, rồi disable/remove sau active count về zero.
3. Hoàn thiện admin lifecycle fixture cho publish/enable/disable trên live state.
4. Chạy lại targeted và full regression sau các test runtime trên.

## Kết luận

Phase 1 skill workflow/isolation: **PASS local**. Snapshot stale enforcement và full local regression đã hoàn tất, nhưng notification ordering production và concurrent drain harness vẫn thiếu. Trạng thái chính xác: **MCP Phase 2 / Revision 12: PARTIAL local**.
