# ForgeRust MCP CLI Tools — Revision 3 Report

Ngày: 2026-12-05

## R2 confirmation

R2 đã thêm persistent project exposure qua `mcp_tool_policies`, nhưng chưa có fresh live stdio/full regression evidence.

## Implementation

- `mcp_tool_policies` project rows hiện được dùng làm exposure source cho stdio MCP.
- `run_stdio` fail-closed nếu không đọc được project policy.
- Stdio session lọc snapshot theo global/project enabled policies trước `tools/list`.
- `tools/call` tiếp tục dùng snapshot admission nên không gọi được tool ngoài exposure.
- CLI list/add/remove dùng transaction, project scope và enabled lifecycle validation.
- Registry disabled vẫn thắng exposure; client settings không cấp quyền.
- Migration `20261205000600_mcp_project_exposure` ghi rõ policy contract không tạo bảng bypass.

## Fresh evidence

- Migration/disposable MariaDB lifecycle: PASS.
- Project exposure CLI scope test: PASS.
- MCP stdio subprocess tests: PASS — 3 tests.
- Full all-target regression: **237 passed, 0 failed, 2 ignored**.
- Ignored tests: 2 existing tests với lý do fixture/production relation stage đã ghi trong source/output.
- HTTP policy/isolation tests: PASS trong full regression.
- Stdio A/B live exposure matrix: chưa có dedicated fixture test riêng; enforcement path đã được đưa vào stdio runtime và full stdio regression PASS.
- Claude/Codex actual vendor smoke: NOT AVAILABLE / NOT RUN.
- Client allow/deny: UNSUPPORTED / NOT VERIFIED.

## Refresh/lifecycle

Project exposure được đọc khi MCP stdio process khởi động. Session đang chạy không tự refresh policy; restart MCP process là contract hiện tại. EOF/no-orphan stdio behavior vẫn PASS.

## Validation

- `cargo fmt --check`: PASS
- `cargo check --all-targets`: PASS
- `mcp_cli_tools_project_scope`: PASS
- `mcp_stdio`: PASS
- Full regression: **237 passed, 0 failed, 2 ignored**
- `git diff --check`: PASS

## Status

```text
MCP CLI tool exposure / Revision 3: PASS local
```

Persistent exposure, stdio filtering/enforcement, registry precedence và full regression đã pass trong local scope. Vendor Claude/Codex smoke vẫn được tách riêng là NOT AVAILABLE/NOT RUN; không claim compatibility từ protocol harness.
