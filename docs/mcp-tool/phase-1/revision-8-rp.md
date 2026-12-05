# ForgeRust MCP Phase 2 Foundation — Revision 8 Report

**Ngày / Date:** 2026-12-04  
**Trạng thái / Status:** PARTIAL local; Phase 1 regression PASS; Remote exact-SHA CI: NOT RUN

## Đã triển khai

- Thêm [src/modules/mcp/registry.rs](/home/data/sites/rust-programs/forgerust/src/modules/mcp/registry.rs) với `ToolRegistry`, `ToolDefinition`, `ToolDescriptor`, `ToolPolicy`, `ToolSnapshot`, `ToolCapability`, `ToolStatus` và typed registry errors.
- Bootstrap ba Phase 1 tools bằng definition thật từ schema/description hiện tại:
  - `skills_discover`
  - `skills_load`
  - `skills_discover_and_load`
- Tính `schema_hash` SHA-256 từ input schema.
- Registry revision khởi tạo deterministic ở `1`; lifecycle mutation tăng revision đúng một lần.
- Implement transition validation: Draft → Published → Enabled → Draining/Disabled → Disabled → Enabled/Removed; Removed không hồi sinh.
- Wire registry vào stdio session production: `tools/list` đọc `ToolSnapshot`, `tools/call` kiểm tra enabled tool và session snapshot trước khi delegate vào skill domain hiện hữu.
- MCP initialize công bố `capabilities.tools.listChanged = true` để chuẩn bị Phase 2 client contract.
- Giữ nguyên project context, skill search/load, FileService/global loader, checksum/revision/status/scope guards.
- Thêm registry unit tests cho bootstrap, deterministic snapshot, schema evidence, duplicate/invalid definition và lifecycle transitions.
- Cập nhật stdio integration assertion cho `listChanged` capability.

## Validation

Đã chạy PASS:

```text
cargo fmt
cargo fmt --check
cargo check --all-targets
cargo test --lib modules::mcp --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio -- --test-threads=1 --nocapture
cargo test --test skill_load --test skill_source --test skills_agent_workflow --test skills_agent --test skills_cli --test skill_search --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Full regression trước khi wire registry đã PASS ở Revision 7; targeted registry/stdio sau thay đổi đều PASS. Compiler warnings hiện hữu (`unused_mut`, `dead_code`, `rpassword`) không làm fail build.

## Acceptance matrix

| Hạng mục | Kết quả |
|---|---|
| Registry production module | PASS |
| Ba static tools bootstrap qua registry | PASS |
| `tools/list` đọc session snapshot | PASS |
| `tools/call` kiểm tra registry/snapshot rồi delegate domain | PASS |
| Revision/schema hash | PASS |
| Lifecycle model/unit transitions | PASS |
| Project context isolation/regression | PASS |
| Dynamic admin mutation boundary | NOT IMPLEMENTED |
| `tools/list_changed` runtime notification queue | NOT IMPLEMENTED |
| In-flight guard/draining timeout | NOT IMPLEMENTED |
| Trusted admin/operator service | NOT IMPLEMENTED |
| HTTP/Streamable HTTP/Agent SDK | DEFERRED Phase 3 |

Vì registry lifecycle mutation chưa được nối vào control-plane runtime, chưa có notification queue và chưa có in-flight drain guard, Revision 8 được đánh dấu **PARTIAL**, không claim Phase 2 foundation hoàn tất.

## Giới hạn và bước tiếp theo

Cần triển khai tiếp:

1. `ToolRegistryAdmin` với authorization boundary riêng, không expose qua `tools/call`.
2. Registry event/notification queue cho `notifications/tools/list_changed`.
3. Invocation lease/active counter để Draining từ chối request mới nhưng chờ request đang chạy.
4. Tests riêng cho snapshot stale, notification capability, drain và admin authorization.
5. HTTP/SDK vẫn deferred Phase 3; capability policy hoàn chỉnh/admin API lớn deferred Phase 4.

## Release evidence

```text
HEAD: edbc75b4829c436c5b63e8c129c0bbf39096b010
Working tree: DIRTY
Release commit: NOT AVAILABLE
Remote exact-SHA CI: NOT RUN
Vendor Agent CLI: NOT AVAILABLE/NOT RUN
```

Không commit, push hoặc trigger remote CI trong Revision 8.

## Kết luận

Revision 8 đã tạo nền tảng registry production và wire bootstrap/snapshot vào MCP stdio. Phase 1 skill workflow vẫn PASS local. Phase 2 foundation hiện **PARTIAL local** cho đến khi hoàn tất mutation event, notification, draining và admin boundary.
