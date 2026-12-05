# ForgeRust MCP Tool — Phase 1 Report (Revision 7)

**Ngày / Date:** 2026-12-04  
**Trạng thái / Status:** PASS local; Remote exact-SHA CI: NOT RUN; Release commit: NOT AVAILABLE

## Final closeout

Revision 7 không mở thêm feature cho Phase 1. Đây là final closeout và handoff sang MCP Phase 2. Đã kiểm tra lại consistency của plan/report/CLI, chạy production binary smoke và local regression.

MCP là plan độc lập với `docs/skills/plan.md`:

```text
MCP Phase 1 = static stdio skill tools
MCP Phase 2 = Dynamic ToolRegistry/lifecycle
MCP Phase 3 = HTTP/Streamable HTTP và Agent SDK
MCP Phase 4 = capability policy/admin/operations
```

Không có implementation hoặc report nào được dùng làm evidence cho dynamic registry, `tools/list_changed`, HTTP/SDK, vendor Agent CLI hay remote CI.

## Working-tree evidence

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

Các file MCP và thay đổi liên quan vẫn uncommitted. HEAD hiện tại không chứa toàn bộ implementation local; không commit, push hoặc trigger remote CI trong R7.

## CLI và static contract

Đã chạy:

```bash
cargo build --bin forgerust
./target/debug/forgerust mcp-server --help
```

CLI help khớp behavior production:

- `--project-root` bind exact registered root; root chưa đăng ký bị reject.
- `--project-id` bind project đã đăng ký độc lập với cwd.
- Không truyền option resolve registered cwd; cwd chưa đăng ký dùng global-only.
- Root ambiguous, ID không tồn tại và metadata mismatch bị reject.
- Một process stdio có một bound project context; agent không thể truyền root/path/loader/FileService hoặc đổi project.

Phase 1 contract đã freeze và không đổi trong R7:

```text
skills_discover
skills_load
skills_discover_and_load
```

Schema invariants vẫn được giữ: required fields, `additionalProperties: false`, query/limit/content/reference bounds, scope enum và hướng dẫn agent discovery/load trước coding/review.

## Production smoke và isolation

`tests/mcp_stdio.rs` chạy binary thật với fixture database/project/global root tạm thời. Đã xác nhận:

- initialize, initialized notification, tools/list, ping, skills_discover, skills_load, skills_discover_and_load và EOF graceful;
- stdout chỉ JSON-RPC; stderr không lộ secret hoặc full skill content;
- project A thấy global + A, process B thấy global + B, global-only chỉ thấy global;
- global source dùng global loader; project source/reference dùng `FileService`;
- project override, selected ID ngoài discovery, scope/checksum/revision mismatch, source missing/stale, traversal và symlink escape đều bị reject typed;
- malformed JSON, unknown method/tool, frame trên 64 KiB và wrong/missing/big arguments đều bounded.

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

Full local suite: **PASS**.

```text
Failed: 0
Ignored: 2 conditional tests
Blocked: remote exact-SHA CI and vendor Agent CLI
```

Ignored tests vẫn giữ nguyên: graph migration cần `R6_ISOLATED_DATABASE_URL`; worker relation fixture thiếu production relation row. Compiler warnings (`unused_mut`, `dead_code`, `rpassword`) là warnings hiện hữu, không phải test failures.

## Phase 2 handoff

Phase 2 phải delegate vào skill search/load/source-loader hiện hữu, không viết lại các boundary này:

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

Bootstrap entries:

```text
skills_discover
skills_load
skills_discover_and_load
```

Lifecycle:

```text
Draft -> Published -> Enabled -> Draining -> Disabled -> Removed
```

Session Phase 2 phải giữ `project_id`, `registry_revision` và tool snapshot; project A không nhận policy của B; disabled tool không nhận request mới; request đang chạy được drain trước remove; `tools/list_changed` chỉ phát khi registry đổi và client hỗ trợ.

| Contract Phase 1 | Trạng thái | Phase 2 action |
|---|---|---|
| Static tool list | PASS local | Bootstrap registry entries |
| Tool names/schemas | PASS local | `ToolDefinition` và schema hash |
| Session project context | PASS local | Bind tool snapshot |
| Global/project loader | PASS local | Giữ shared domain services |
| `tools/list` | PASS local | Registry trả theo snapshot |
| `tools/list_changed` | DEFERRED | Implement Phase 2 |
| Dynamic lifecycle | DEFERRED | Draft/Published/Enabled/Draining/Disabled/Removed |
| Admin mutation | DEFERRED | Control plane Phase 2/4 |
| HTTP/SDK | DEFERRED | MCP Phase 3 |

## Known limitations

- Remote exact-SHA CI: **NOT RUN**.
- Working tree chưa commit; Release commit: **NOT AVAILABLE**.
- Vendor Agent CLI không có trong repository.
- Filesystem atomic snapshot riêng cho MCP chưa có.
- HTTP/Streamable HTTP/Agent SDK: deferred Phase 3.
- Dynamic registry/`tools/list_changed`: deferred Phase 2.
- Capability policy/admin operations và per-project membership authorization mới: deferred Phase 4.

## Final acceptance

**MCP Phase 1: PASS local.** R6 closeout không có regression; terminology, CLI và static contract nhất quán; production stdio smoke và full relevant regression PASS; working-tree evidence trung thực. **MCP Phase 2: READY FOR IMPLEMENTATION.**
