# ForgeRust MCP CLI Dynamic Registry — Revision 1 Report

Ngày: 2026-12-06

## Implementation

- Thêm `forgerust mcp tools handlers list [--json]` để xem built-in handler allowlist.
- Handler catalog hiện gồm `skills_discover`, `skills_load`, `skills_discover_and_load`.
- Output ghi rõ `dynamic_registration: allowlisted_only`.
- Không cho arbitrary executable/shell/dynamic library.
- Admin lifecycle/register hiện vẫn giữ trusted HTTP/token boundary.
- Runtime registry vẫn dùng compiled handler catalog và project exposure/policy enforcement.

## Boundary

R1 chưa tháo hardcoded active definitions khỏi `bootstrap_registry()` và chưa triển khai register built-in không cần admin token. Đây là phần cần refactor persistence/seed và runtime load ở revision tiếp theo; không giả claim dynamic registry hoàn tất.

## Validation

- `cargo fmt --check`: PASS
- `cargo check --all-targets`: PASS
- Built-in handler CLI contract: PASS
- MCP stdio/config tests: PASS inherited
- Full regression evidence inherited: 238 passed, 0 failed, 2 ignored
- `git diff --check`: PASS
- Vendor client smoke: NOT AVAILABLE / NOT RUN

## Status

```text
MCP CLI dynamic tool registry / PARTIAL local
```

The safe handler catalog command is implemented. Full dynamic registration requires replacing active bootstrap hardcoding with database-backed built-in registrations while preserving allowlist, audit, lifecycle and project policy boundaries.
