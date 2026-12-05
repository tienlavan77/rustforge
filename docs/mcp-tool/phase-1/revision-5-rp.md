# ForgeRust MCP Tool — Phase 1 Report (Revision 5)

**Ngày / Date:** 2026-12-04  
**Trạng thái / Status:** PASS local; Remote exact-SHA CI: NOT RUN; Release commit: NOT AVAILABLE

## Mục tiêu R5 / R5 objective

Revision 5 không thêm feature MCP. Đây là lần xác minh cuối trước handoff Phase 2: chạy lại binary smoke và regression, đối chiếu CLI/report/plan, đồng thời ghi trung thực commit và working-tree evidence.

## Working-tree và commit evidence

Đã chạy:

```text
git rev-parse HEAD
git diff --check
git diff --stat
git status --short
```

Kết quả:

```text
HEAD: edbc75b4829c436c5b63e8c129c0bbf39096b010
Working tree: DIRTY
Release commit: NOT AVAILABLE
Remote exact-SHA CI: NOT RUN
```

Working tree còn local changes của MCP/R2-R5 và các thay đổi tồn tại trước đó, gồm file MCP chưa commit (`src/modules/mcp/`, `src/cli/commands/mcp.rs`, `tests/mcp_stdio.rs`) cùng các thay đổi skill/FileService liên quan. `HEAD` ở trên không được coi là commit chứa toàn bộ implementation hiện tại. Không commit hoặc push vì R5 không có authorization cho remote mutation.

## CLI và plan consistency

Đã đối chiếu `docs/mcp-tool/plan.md`, `docs/mcp-tool/phase-1/plan.md` và các report R1-R4. Terminology thống nhất:

```text
MCP plan độc lập;
Phase 1 = static stdio skill tools;
Phase 2 = dynamic ToolRegistry/lifecycle;
Phase 3 = HTTP/Streamable HTTP và Agent SDK;
Phase 4 = capability policy/admin/operations.
```

Đã build và chạy:

```bash
cargo build --bin forgerust
./target/debug/forgerust mcp-server --help
```

Help production xác nhận:

- `--project-root`: bind exact registered root, root chưa đăng ký bị reject.
- `--project-id`: bind project đã đăng ký độc lập với cwd.
- Không truyền option: resolve registered cwd; nếu cwd chưa đăng ký thì global-only.
- Root ambiguous/ID không tồn tại/metadata mismatch bị reject.
- Một stdio process chỉ có một bound context.

## Final MCP smoke

`tests/mcp_stdio.rs` chạy production binary qua stdin/stdout với fixture project A/B và global root tạm thời. Đã xác nhận:

- `initialize`, `notifications/initialized`, `tools/list`, `ping`, `skills_discover`, `skills_load`, `skills_discover_and_load` và EOF graceful.
- stdout chỉ parse được JSON-RPC; stderr không chứa secret hoặc full skill content.
- Project A thấy global + A; process B thấy global + B; global-only chỉ thấy global.
- Tool không thể override `project_id`, root, path hoặc loader.
- Global loader và project `FileService` loader đọc source/reference thật.
- Checksum/revision drift, source missing, stale status, scope mismatch, selected ID ngoài discovery và symlink/traversal đều bị reject typed.

Agent CLI vendor cụ thể không có trong repository: **MCP protocol compatibility: PASS local harness; Vendor Agent CLI: NOT AVAILABLE/NOT RUN**.

## Static tool contract

`tools/list` giữ ổn định ba tool:

```text
skills_discover
skills_load
skills_discover_and_load
```

Schema đã kiểm tra có required fields, `additionalProperties: false`, query/limit/reference bounds, scope enum và mô tả yêu cầu agent discovery/load trước coding. `project_id` không phải field caller-controlled.

Không triển khai trong R5: `ToolRegistry`, register/publish/enable/disable/drain/remove, `tools/list_changed`, admin mutation hoặc HTTP/SDK.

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

Full local suite: **PASS**. Failed: **0**. Ignored: 2 test cases có điều kiện môi trường riêng — graph migration cần `R6_ISOLATED_DATABASE_URL`, worker relation fixture bị chặn vì production relation row chưa có. Blocked: remote exact-SHA CI và vendor Agent CLI do chưa có authorization/client. Compiler warnings hiện hữu không làm fail build.

## Phase 2 handoff

| Contract Phase 1 | Trạng thái | Phase 2 action |
|---|---|---|
| Static tool list | PASS local | Bootstrap entries trong registry |
| Tool names/schemas | PASS local | Tạo `ToolDefinition` và schema hash |
| Session project context | PASS local | Gắn tool snapshot vào session |
| Global/project loader | PASS local | Giữ nguyên shared domain services |
| `tools/list` | PASS local | Registry trả theo snapshot |
| `tools/list_changed` | DEFERRED | Triển khai Phase 2 |
| Dynamic lifecycle | DEFERRED | Draft/Published/Enabled/Draining/Disabled/Removed |
| Admin mutation | DEFERRED | Control plane Phase 2/4 |
| HTTP/SDK | DEFERRED | MCP Phase 3 |

Phase 2 phải bắt đầu từ `ToolRegistry`, `registry_revision`, `ToolDefinition { name, version, schema, handler, capabilities, status }`, per-session snapshot và ba static tools làm bootstrap. Không cần sửa lại skill search/load/source-loader khi bắt đầu registry.

## Known limitations / Giới hạn

- Remote exact-SHA CI: **NOT RUN**.
- Release commit: **NOT AVAILABLE** vì working tree chưa commit.
- Vendor Agent CLI: **NOT AVAILABLE/NOT RUN**.
- Filesystem atomic snapshot riêng cho MCP chưa có.
- HTTP/Streamable HTTP/Agent SDK: deferred Phase 3.
- Dynamic registry/`tools/list_changed`: deferred Phase 2.
- Capability policy/admin operations và per-project membership authorization mới: deferred Phase 4.

## Final acceptance

**MCP Phase 1: PASS local.** R4 acceptance đã chạy lại thành công, CLI/help/plan/report nhất quán, production stdio smoke và full local regression đều PASS. **MCP Phase 2: READY FOR IMPLEMENTATION.**
