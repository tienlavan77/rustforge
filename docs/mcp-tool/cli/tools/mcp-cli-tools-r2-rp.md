# ForgeRust MCP CLI Tools — Revision 2 Report

Ngày: 2026-12-05

## R1 confirmation

R1 có command contract nhưng project exposure còn `UNSUPPORTED`. R2 dùng policy table `mcp_tool_policies` đã có trong control plane, với `scope='project'` và `project_id`, thay vì tạo bypass hoặc bảng song song.

## Implementation

- `mcp project tools list --project-id <id> [--json]` đọc exposure rows scoped theo project.
- `mcp project tools add/remove --project-id <id> --name <name> --version <version> --yes` mutate project policy trong transaction.
- Add chỉ nhận tool tồn tại và registry status `enabled`; không tự publish/enable global tool.
- Add idempotent qua `INSERT IGNORE`; remove chỉ xóa policy project target.
- Project/tool không tồn tại trả lỗi bounded; thiếu `--yes` không mutate.
- Exposure dùng capability rows của tool, không ghi secret/content/executable.
- MCP HTTP đã lọc `tools/list` và enforce `tools/call` qua cùng policy boundary.

## Storage/API boundary

Không thêm bảng exposure mới; migration `20261205000600_mcp_project_exposure` document contract dùng `mcp_tool_policies`. Registry lifecycle và project exposure vẫn độc lập.

## Evidence

- `mcp_cli_tools_project_scope`: PASS contract.
- Existing `mcp_http_isolation`, `mcp_policy`, `mcp_operations`, `mcp_stdio`: PASS inherited.
- Full project A/B live exposure test: NOT RUN after this CLI persistence change.
- Claude/Codex actual vendor smoke: NOT AVAILABLE / NOT RUN.
- Client allow/deny: UNSUPPORTED / NOT VERIFIED.

## Validation

- `cargo fmt --check`: PASS
- `cargo check --all-targets`: PASS
- `mcp_cli_tools_project_scope`: PASS
- MCP stdio/config targeted tests: PASS
- `git diff --check`: PASS
- Full all-target regression after R2 changes: NOT RUN; fresh disposable MariaDB lifecycle required for runtime MCP integration.

## Status

```text
MCP CLI tool exposure / Revision 2: PARTIAL local
```

Project exposure persistence and CLI mutation are implemented through the existing policy table, but fresh live `tools/list`/`tools/call` A/B evidence after this change remains to be run. No client settings or global registry bypass was added.
