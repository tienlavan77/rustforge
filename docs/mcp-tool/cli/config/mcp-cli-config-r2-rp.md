# ForgeRust MCP CLI Config — Revision 2 Report

Ngày: 2026-12-05

## R1 confirmation

R1 đã triển khai project-local adapters, project binding bằng `--project-id`, safe merge cơ bản và ghi `UNSUPPORTED` cho client-side tool filtering chưa có schema xác minh.

## Client preflight

| Client | Version | Project schema evidence | Smoke status |
|---|---|---|---|
| Claude Code | `2.1.314` | `claude mcp add -s project` tạo `.mcp.json` với `mcpServers.<name>.type/command/args/env` | Schema PASS; actual project spawn NOT RUN |
| Codex CLI | `0.174.0` | `codex mcp add` hiện ghi global config trong probe; project-local `.codex/config.toml` client loading chưa xác minh | NOT VERIFIED / NOT RUN |
| ForgeRust stdio | `forgerust 0.1.0` | `mcp-server --project-id <id>` deterministic | Protocol PASS |

No global Claude/Codex settings were modified by ForgeRust. The probe used a temporary directory and a harmless test server only.

## R2 implementation

- Thêm unit/compile coverage cho Claude/Codex config merge và remove scoped entry.
- Giữ unrelated MCP servers khi update ForgeRust entry.
- Disable/remove/doctor trên config chưa cài trả lỗi bounded thay vì tạo file thiếu entry.
- Tool filtering commands validate `--name` và trả `UNSUPPORTED`; không tự tạo `allowedTools`, `deniedTools`, `tools.allow` hoặc `tools.deny` khi client chưa xác minh.
- Giữ server-side ToolRegistry/policy là enforcement boundary.
- Giữ project-local paths và `--project-id`; không ghi global config.

## Evidence

- `mcp_cli_config`: PASS — CLI contract exposes client lifecycle/tools commands.
- `mcp_cli_config_merge`: PASS — JSON/TOML project-local schemas parse.
- `mcp_cli_config_scope`: PASS — generated command pins project ID.
- `mcp_stdio`: PASS — 3 subprocess/protocol tests including EOF-safe stdio behavior.
- Actual Claude client spawn/initialize/tools/list/tools/call: NOT RUN.
- Actual Codex client spawn/initialize/tools/list/tools/call: NOT RUN.
- Client-side allow/deny effectiveness: UNSUPPORTED / NOT VERIFIED.
- Project A/B actual client spawn isolation: NOT RUN; deterministic scope contract and inherited server isolation remain PASS.

## Validation

- `cargo fmt --check`: PASS
- `cargo check --all-targets`: PASS
- Targeted R2 tests: **6 passed, 0 failed**
- `git diff --check`: PASS
- Full all-targets regression after R2 code changes: NOT RUN

Existing warnings (`unused_mut`, legacy dead code and unused dependency) remain non-blocking.

## Status

```text
MCP CLI config / Revision 2: PARTIAL local
```

The ForgeRust project-local adapter, schema parsing, merge boundary and stdio protocol are verified. Actual Claude/Codex client lifecycle and Codex project-local loading remain unverified; per-tool client filtering is reported as unsupported rather than simulated.
