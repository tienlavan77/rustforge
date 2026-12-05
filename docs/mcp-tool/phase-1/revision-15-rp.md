# ForgeRust MCP Tool — Phase 2 / Revision 15 Report

**Ngày / Date:** 2026-12-04  
**Trạng thái / Status:** PASS local; Remote exact-SHA CI: NOT RUN

## Trusted subprocess operator channel

Đã thêm side-channel test/internal cho binary MCP, chỉ bật khi:

```text
FORGERUST_MCP_OPERATOR_TEST=1
FORGERUST_MCP_OPERATOR_FILE=<temporary-control-file>
```

Side-channel này không nằm trong MCP stdin protocol, không xuất hiện trong `tools/list`, không nhận actor/path/project từ agent và không phải persistent admin CLI/API. Nó chỉ đọc lệnh test nội bộ `disable <tool> <version>`, áp dụng trên chính `McpServerState` đang phục vụ subprocess, rồi xóa control file.

MCP stdin vẫn chỉ xử lý JSON-RPC agent data plane. Agent không thể gọi side-channel hoặc truyền `actor=Admin` qua `tools/call`.

## Subprocess evidence

`tests/mcp_stdio.rs` đã spawn binary `CARGO_BIN_EXE_forgerust` thật, gửi `initialize` qua stdin, ghi lệnh trusted operator vào side-channel, sau đó gửi `ping` qua stdin. Output thật được parse từng line:

```text
initialize response
notifications/tools/list_changed notification
ping response
```

Assertions PASS:

- notification có `jsonrpc = "2.0"`;
- method là `notifications/tools/list_changed`;
- notification không có `id`;
- response kế tiếp có `id = 2` và result hợp lệ;
- notification là message riêng, không bị nhét vào result/error;
- stdout không có debug text, skill content hoặc secret;
- operator mutation tác động live registry/session của subprocess;
- stdin không có admin method.

## Runtime and regression

Đã chạy PASS:

```text
cargo fmt --check
cargo check --all-targets
cargo test --lib modules::mcp --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1 --nocapture
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
```

Kết quả:

```text
MCP library tests: 16 passed, 0 failed
MCP stdio tests: 3 passed, 0 failed
Full all-targets suite: PASS
Failed: 0
Ignored: 2 environment-specific tests
```

Ignored test thực tế: graph migration cần `R6_ISOLATED_DATABASE_URL`; worker relation fixture thiếu production relation row. Warnings hiện hữu không phải failures.

## Acceptance matrix

| Hạng mục R15 | Kết quả |
|---|---|
| Binary subprocess thật | PASS |
| Trusted operator side-channel | PASS test-only/internal |
| Live `McpServerState` mutation | PASS |
| RegistryEvent/session queue | PASS |
| Notification stdout framing | PASS |
| Notification ordering trước response | PASS subprocess |
| Agent data-plane isolation | PASS |
| Snapshot/stale/refresh | PASS |
| Concurrent drain | PASS |
| Phase 1 isolation/checksum/revision | PASS full suite |
| Persistent admin CLI/API | DEFERRED Phase 4 |
| HTTP/SDK | DEFERRED Phase 3 |

## Security boundary

Side-channel chỉ bật bằng environment test/internal rõ ràng, dùng temporary control file trong test fixture và không được đăng ký thành MCP method. Không có arbitrary filesystem, shell hoặc network capability cho agent. Persistent operator authorization/API vẫn deferred Phase 4.

## Release evidence

```text
HEAD: edbc75b4829c436c5b63e8c129c0bbf39096b010
Working tree: DIRTY
Release commit: NOT AVAILABLE
Remote exact-SHA CI: NOT RUN
Vendor Agent CLI: NOT AVAILABLE/NOT RUN
```

Không commit, push hoặc trigger remote CI trong R15.

## Kết luận

Các acceptance runtime của Revision 15 đều PASS local: subprocess thật, trusted live mutation, event/queue, notification ordering, agent isolation, stale/refresh và concurrent drain. **MCP Phase 2: PASS local.** HTTP/SDK tiếp tục Phase 3; persistent admin CLI/API/capability policy tiếp tục Phase 4.
