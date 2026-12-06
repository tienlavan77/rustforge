# ForgeRust MCP CLI Config — Revision 1 Report

Ngày: 2026-12-05

## Implementation

- Giữ cấu hình project-local: Claude `.mcp.json`, Codex `.codex/config.toml`.
- Bổ sung `mcp client tools list|allow|deny`; vì Claude Code và Codex CLI hiện không cung cấp schema per-tool filtering đã xác minh trong môi trường này, các lệnh trả `UNSUPPORTED` và không ghi field tự phát minh.
- Giữ server policy/ToolRegistry là authorization boundary.
- Từ chối ghi đè entry `forgerust` hiện hữu nếu command khác với executable ForgeRust đã resolve.
- Giữ project binding deterministic bằng `mcp-server --project-id <registered-id>`.
- Không ghi global settings; không truyền `${PWD}`; không ghi token/URL/private key.

## Client schema evidence

| Client | Evidence | Result |
|---|---|---|
| Claude Code | `claude mcp add -s project ...` tạo `.mcp.json` với `mcpServers.<name>.type/command/args/env` | PASS schema smoke |
| Codex CLI | `codex mcp add` trong môi trường hiện tại ghi global config; không có evidence project-local `.codex/config.toml` được client đọc | PROJECT-LOCAL SUPPORT NOT VERIFIED |
| ForgeRust adapter | `.codex/config.toml` syntax được tạo theo documented section `mcp_servers.forgerust` | PASS parser/config generation; client integration NOT VERIFIED |

## Process and scope evidence

- ForgeRust stdio protocol (`initialize`, `tools/list`, `tools/call`, EOF): PASS inherited from `mcp_stdio`.
- Project A/B isolation: PASS inherited from MCP HTTP/worker scope suites; actual client A/B spawn smoke: NOT RUN.
- Claude actual spawn/call smoke: NOT RUN.
- Codex actual spawn/call smoke: NOT RUN.
- Global settings mutation: NOT PERFORMED.

## Validation

- `cargo fmt --check`: PASS
- `cargo check --all-targets`: PASS
- `cargo test --test mcp_stdio --test skills_cli --no-fail-fast -- --test-threads=1`: PASS, 7 tests
- `git diff --check`: PASS
- Full regression after R1 changes: NOT RUN

## Status

```text
MCP CLI config / Revision 1: PARTIAL local
```

The project-local ForgeRust adapter and safety boundaries are implemented. Claude schema is verified, but actual client spawn is not run; Codex project-local settings support and per-tool filtering remain unverified/unsupported. No global configuration was changed.
