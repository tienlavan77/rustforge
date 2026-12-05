# ForgeRust MCP Tool — Phase 2 / Revision 14 Report

**Ngày / Date:** 2026-12-04  
**Trạng thái / Status:** PARTIAL local; Remote exact-SHA CI: NOT RUN

## Đã triển khai

- Thêm `flush_messages` framing helper dùng chính stdio response path: queued notifications được ghi thành JSON-RPC line riêng trước response kế tiếp.
- Trusted live disable mutation tiếp tục chạy trên cùng `McpServerState`/session.
- Thêm test production-like ordering: notification có `jsonrpc=2.0`, method `notifications/tools/list_changed`, không có id, đứng trước response có id.
- Thêm negative tests:
  - Agent actor bị từ chối, revision/event không đổi.
  - Client `listChanged=false` không nhận notification.
  - Mutation visibility mới queue notification.
- Giữ snapshot stale/refresh, ToolHandler dispatch và concurrent drain behavior.

## Validation

Đã chạy:

```text
cargo fmt
cargo fmt --check
cargo check --all-targets
cargo test --lib modules::mcp --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
```

Kết quả:

```text
MCP library tests: 16 passed, 0 failed
MCP stdio tests: 2 passed, 0 failed
Full all-targets suite: PASS
Failed: 0
Ignored: 2 environment-specific tests
```

Ignored tests: graph migration cần `R6_ISOLATED_DATABASE_URL`; worker relation fixture thiếu production relation row. Warnings hiện hữu không phải failures.

## Acceptance matrix

| Hạng mục R14 | Kết quả |
|---|---|
| Trusted operator live state path | PASS targeted internal fixture |
| RegistryEvent → session queue | PASS targeted |
| Notification JSON-RPC framing | PASS targeted |
| Notification trước response kế tiếp | PASS helper/ordering test |
| Notification không có id | PASS |
| Agent/invalid mutation không event | PASS targeted |
| Client listChanged=false | PASS targeted |
| Snapshot stale/refresh | PASS targeted |
| Concurrent drain | PASS full MCP tests |
| Phase 1 isolation/checksum/revision | PASS full suite |
| Persistent admin CLI/API | DEFERRED Phase 4 |
| HTTP/SDK | DEFERRED Phase 3 |

R14 vẫn chưa đạt PASS Phase 2 theo acceptance đầy đủ vì test ordering hiện chạy internal framing helper/state fixture, chưa khởi động một subprocess stdio thật có operator command riêng. Đây là chủ ý bảo mật: admin mutation không được thêm vào agent `tools/call`; persistent operator transport vẫn deferred Phase 4.

## Security/scope

Agent không có mutation capability; admin actor chỉ tồn tại trong trusted internal fixture. Notification không lộ handler, path, SQL, skill content hay secret. Project context, global/project loader, checksum/revision/status và ToolHandler dispatch giữ nguyên.

## Release evidence

```text
HEAD: edbc75b4829c436c5b63e8c129c0bbf39096b010
Working tree: DIRTY
Release commit: NOT AVAILABLE
Remote exact-SHA CI: NOT RUN
Vendor Agent CLI: NOT AVAILABLE/NOT RUN
```

Không commit, push hoặc trigger remote CI trong R14.

## Còn lại

1. Nếu cần acceptance tuyệt đối, thêm test-only stdio operator channel tách khỏi untrusted MCP method surface nhưng dùng cùng subprocess framing.
2. Chạy lại full regression sau channel test.
3. Persistent admin CLI/API và capability policy tiếp tục Phase 4.

## Kết luận

Phase 1 workflow/isolation: **PASS local**. R14 đã hoàn thiện queue/framing ordering và negative notification policy ở internal production-like path; persistent operator subprocess channel chưa có. Trạng thái chính xác: **MCP Phase 2 / Revision 14: PARTIAL local**.
