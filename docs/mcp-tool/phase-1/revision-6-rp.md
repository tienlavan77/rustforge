# ForgeRust MCP Tool — Phase 1 Report (Revision 6)

**Ngày / Date:** 2026-12-04  
**Trạng thái / Status:** PASS local; Remote exact-SHA CI: NOT RUN; Release commit: NOT AVAILABLE

## Final closeout

Revision 6 không thêm feature MCP. Đây là final closeout cho Phase 1 và handoff chính thức sang Phase 2. Đã kiểm tra lại terminology, CLI behavior, static tool contract, production stdio smoke và local regression.

MCP là plan độc lập với `docs/skills/plan.md`:

```text
Phase 1: static stdio skill tools
Phase 2: dynamic ToolRegistry/lifecycle
Phase 3: HTTP/Streamable HTTP và Agent SDK
Phase 4: capability policy/admin/operations
```

Không tìm thấy contradiction trong các plan/report hiện hành liên quan đến static Phase 1, dynamic Phase 2, HTTP/SDK Phase 3 hoặc policy Phase 4. Không report nào claim `tools/list_changed`, HTTP/SDK, vendor Agent CLI hoặc remote CI đã hoàn thành.

## Release evidence

Đã chạy read-only:

```text
git status --short
git rev-parse HEAD
git diff --check
git diff --stat
```

Kết quả:

```text
HEAD: edbc75b4829c436c5b63e8c129c0bbf39096b010
Working tree: DIRTY
Release commit: NOT AVAILABLE
Remote exact-SHA CI: NOT RUN
```

`HEAD` không chứa toàn bộ local MCP implementation vì các file MCP và thay đổi liên quan vẫn uncommitted. Không commit, push hoặc trigger remote CI trong R6.

## CLI and protocol verification

Đã chạy:

```bash
cargo build --bin forgerust
./target/debug/forgerust mcp-server --help
```

Help khớp implementation:

- `--project-root` bind exact registered root; root chưa đăng ký bị reject.
- `--project-id` bind registered project độc lập với cwd.
- Không truyền option resolve registered cwd; cwd chưa đăng ký dùng global-only.
- Root ambiguous, ID không tồn tại và metadata mismatch bị reject.
- Một process stdio có một trusted project context; agent không truyền root/path/loader/FileService/project override.

Static Phase 1 contract được freeze:

```text
skills_discover
skills_load
skills_discover_and_load
```

Schema vẫn giữ required fields, `additionalProperties: false`, query/limit/content/reference bounds, scope enum và mô tả agent phải discovery/load trước coding hoặc review. Không thêm tool hoặc breaking schema trong R6.

## Production smoke and isolation

`tests/mcp_stdio.rs` chạy binary thật qua stdin/stdout với fixture tạm thời. Đã xác nhận:

- initialize, initialized notification, tools/list, ping, discover, load, discover-and-load và EOF graceful;
- stdout chỉ JSON-RPC, stderr không lộ secret/full content;
- project A thấy global + A, process B thấy global + B, global-only chỉ thấy global;
- global source dùng global loader, project source/reference dùng FileService;
- project override, selected ID ngoài discovery, scope/checksum/revision drift, stale source, missing source, traversal và symlink escape đều bị từ chối typed;
- frame quá 64 KiB, malformed JSON, unknown method/tool và wrong/missing/big arguments đều bounded.

Vendor Agent CLI cụ thể không có trong repository: **MCP protocol compatibility: PASS local harness; Vendor Agent CLI: NOT AVAILABLE/NOT RUN**.

## Validation results

Đã chạy PASS:

```text
cargo fmt --check
cargo build --bin forgerust
./target/debug/forgerust mcp-server --help
cargo check --all-targets
cargo test --test mcp_stdio -- --test-threads=1 --nocapture
cargo test --test skill_load --test skill_source --test skills_agent_workflow --test skills_agent --test skills_cli --test skill_search --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
```

Kết quả: **failed = 0**. Full suite có 2 ignored test có điều kiện môi trường riêng và được giữ nguyên: graph migration cần `R6_ISOLATED_DATABASE_URL`; worker relation fixture thiếu production relation row. Compiler warnings hiện hữu (`unused_mut`, `dead_code`, `rpassword`) không phải test failure.

Blocked/out of scope:

```text
remote exact-SHA CI: NOT RUN;
vendor Agent CLI: NOT AVAILABLE/NOT RUN;
HTTP/Streamable HTTP/Agent SDK: Phase 3;
dynamic registry/tools/list_changed: Phase 2;
capability policy/admin operations: Phase 4.
```

## Phase 2 handoff contract

Phase 2 bắt đầu từ contract đã freeze, không viết lại skill search/load/source-loader:

```rust
ToolRegistry {
    registry_revision: u64,
    tools: Map<ToolName, ToolDefinition>,
}

ToolDefinition {
    name,
    version,
    description,
    input_schema,
    handler,
    capabilities,
    status,
}
```

Bootstrap entries là ba static skill tools hiện tại. Lifecycle cần triển khai:

```text
Draft -> Published -> Enabled -> Draining -> Disabled -> Removed
```

Session Phase 2 phải giữ `project_id`, `registry_revision` và tool snapshot bất biến theo policy; tool disabled không nhận request mới; request đang chạy được drain an toàn; `tools/list_changed` chỉ thêm trong Phase 2.

## Known limitations / Giới hạn

- Remote exact-SHA CI: **NOT RUN**.
- Working tree chưa commit; release commit: **NOT AVAILABLE**.
- Vendor Agent CLI không có trong repository.
- Filesystem atomic snapshot riêng cho MCP chưa có.
- HTTP/Streamable HTTP/Agent SDK deferred Phase 3.
- Dynamic registry/`tools/list_changed` deferred Phase 2.
- Capability policy, authenticated admin operations và per-project membership authorization mới deferred Phase 4.

## Final acceptance

**MCP Phase 1: PASS local.** Static contract đã freeze, production stdio smoke và full relevant local regression PASS, CLI/plan/report nhất quán, working-tree evidence trung thực. **MCP Phase 2: READY FOR IMPLEMENTATION.**
