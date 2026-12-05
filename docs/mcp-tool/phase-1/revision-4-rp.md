# ForgeRust MCP Tool — Phase 1 Report (Revision 4)

**Ngày / Date:** 2026-12-04  
**Trạng thái / Status:** PASS local; Remote exact-SHA CI: NOT RUN

## Kết quả chốt Phase 1 / Phase 1 closeout

Revision 4 không mở thêm feature MCP. Mục tiêu là kiểm tra lại consistency, chạy release smoke bằng binary thật, xác nhận regression và bàn giao rõ sang Phase 2.

Phase 1 hiện cung cấp static stdio skill tools:

```text
skills_discover
skills_load
skills_discover_and_load
```

MCP Phase 2 dynamic registry và Phase 3 HTTP/Streamable HTTP + Agent SDK vẫn deferred.

## CLI/document consistency

Đã đối chiếu:

- `docs/mcp-tool/plan.md`
- `docs/mcp-tool/phase-1/plan.md`
- `revision-1-rp.md`, `revision-2-rp.md`, `revision-3-rp.md`

Plan độc lập của MCP được giữ thống nhất với roadmap bốn phase. CLI help đã được cập nhật để mô tả rõ behavior:

```bash
cargo build --bin forgerust
./target/debug/forgerust mcp-server --help
```

Output production binary:

```text
Run MCP over stdio. Without options, bind the registered current directory or use global skills only if it is unregistered. Invalid or ambiguous projects are rejected.
--project-root: Bind the exact registered project root; an unregistered root is rejected
--project-id: Bind one registered project by ID, independent of the current directory
```

`--project-root` và `--project-id` là mutually exclusive. Một stdio process chỉ có một bound project context; agent không thể override context trong tool call.

## Final binary smoke evidence

`tests/mcp_stdio.rs` chạy binary `CARGO_BIN_EXE_forgerust` thật, tạo fixture database/project/global root tạm thời và gửi sequence JSON-RPC qua stdin. Đã xác nhận:

- `initialize`, `notifications/initialized`, `tools/list`, `ping` và `tools/call` hoạt động.
- stdout parse được từng JSON-RPC frame; stderr không chứa secret hoặc full skill content.
- process kết thúc graceful khi stdin EOF.
- root A, explicit ID A và current cwd trong A đều bind cùng project A.
- cwd ngoài project với explicit ID vẫn bind đúng A.
- cwd tạm chưa đăng ký tạo global-only session theo policy R2/R3.
- A chỉ thấy global + A, B chỉ thấy global + B.

Không dùng production project/root để mutate trong smoke fixture.

## Static schema và security matrix

`tools/list` trả đúng ba tool, schema ổn định, required fields, bounds, enum scope và `additionalProperties: false`. `project_id` không nằm trong caller-controlled schema; root/path/loader/FileService cũng không được nhận.

Đã chạy qua binary boundary:

| Kiểm tra | Kết quả |
|---|---|
| malformed JSON | parse error, process không panic |
| unknown method/tool | `method_not_found` / `tool_not_found` |
| wrong type/missing/big argument | `invalid_request` |
| frame trên 64 KiB | `request_too_large` |
| project override | `project_context_mismatch` |
| selected skill ngoài discovery | `selected_skill_not_in_result_set` |
| scope/checksum/revision mismatch | reject typed |
| source missing/stale | `skill_source_not_found` / `skill_not_active` |
| traversal/absolute/symlink escape | reject |
| external URL/shell/arbitrary filesystem | không có capability |

Global source dùng canonical configured root; project source và project reference dùng FileService bounded read. Không lộ SQL, absolute host path hoặc credential.

## Validation results

Đã chạy:

```text
cargo fmt --check                         PASS
cargo build --bin forgerust              PASS
./target/debug/forgerust mcp-server --help PASS
cargo check --all-targets                 PASS
cargo test --test mcp_stdio -- --test-threads=1 --nocapture PASS
cargo test --test skill_load --test skill_source --test skills_agent_workflow --test skills_agent --test skills_cli --test skill_search --no-fail-fast -- --test-threads=1 PASS
cargo test --all-targets --no-fail-fast -- --test-threads=1 PASS
git diff --check                          PASS
```

Full local suite: **PASS**. Ignored: 2 test cases có điều kiện môi trường riêng — graph migration cần `R6_ISOLATED_DATABASE_URL`, worker relation test bị chặn vì production relation row chưa có. Failed: **0**. Blocked: remote/vendor integration chưa có evidence.

Compiler warnings hiện hữu (`unused_mut`, `dead_code`, dependency `rpassword`) không làm fail build.

## Release evidence

```text
HEAD: edbc75b4829c436c5b63e8c129c0bbf39096b010
Working tree: còn thay đổi local MCP/R2-R4 và các thay đổi trước đó; chưa commit
Remote exact-SHA CI: NOT RUN
Vendor Agent CLI: NOT AVAILABLE/NOT RUN
```

Không commit hoặc push trong Revision 4 vì chưa có authorization cho remote action. HEAD được ghi để nhận diện trạng thái repository, không phải SHA chứa toàn bộ thay đổi local hiện tại.

## Handoff MCP Phase 2

Phase 1 bàn giao contract sau:

```text
static registry revision hiện tại;
mỗi process có một trusted project context;
global-only là scope riêng, không phải all-project;
tool list gồm ba skill tools;
search/load dùng shared domain và checksum/revision evidence;
HTTP/SDK chưa triển khai.
```

Phase 2 bắt đầu với `ToolRegistry`, registry revision, tool definition/version/schema hash, lifecycle Draft → Published → Enabled → Draining → Disabled → Removed, per-session tool snapshot và `tools/list_changed`. Không code các phần này trong R4.

## Known limitations / Giới hạn

- Remote exact-SHA CI: **NOT RUN**.
- Vendor Agent CLI: **NOT AVAILABLE/NOT RUN**; protocol harness local đã PASS.
- Filesystem atomic snapshot riêng cho MCP chưa có.
- HTTP/Streamable HTTP, Agent SDK, authenticated MCP HTTP session: deferred Phase 3.
- Dynamic registry, admin lifecycle và capability policy: deferred Phase 2/4.
- Per-project membership authorization mới: deferred.

## Final acceptance

**MCP Phase 1: PASS local.** Production binary smoke, CLI consistency, root/ID/global-only policy, A/B isolation, static schema, loader boundary, negative/security matrix và full local regression đều đã có evidence. **MCP Phase 2: READY FOR IMPLEMENTATION.**
