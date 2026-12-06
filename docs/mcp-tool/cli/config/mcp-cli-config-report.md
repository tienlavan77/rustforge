# ForgeRust MCP CLI Project Settings Report

Ngày: 2026-12-05

## Scope

Implemented project-local MCP settings management for the existing `forgerust mcp` CLI. The command never writes global Claude or Codex configuration.

## CLI contract

```bash
forgerust mcp client install --client claude|codex|all [--project-root PATH|--project-id ID]
forgerust mcp client status --client claude|codex|all [--project-root PATH|--project-id ID]
forgerust mcp client doctor --client claude|codex|all [--project-root PATH|--project-id ID]
forgerust mcp client enable --client claude|codex|all [--project-root PATH|--project-id ID]
forgerust mcp client disable --client claude|codex|all [--project-root PATH|--project-id ID]
forgerust mcp client remove --client claude|codex|all [--project-root PATH|--project-id ID]
```

`--project-root` and `--project-id` are mutually exclusive. Without either, the current directory must resolve to exactly one registered project. Resolution validates the database record and project metadata through `FileService`.

## Project-local schemas

| Client | File | Entry |
|---|---|---|
| Claude Code | `<project-root>/.mcp.json` | `mcpServers.forgerust` |
| Codex CLI | `<project-root>/.codex/config.toml` | `mcp_servers.forgerust` |

The generated stdio command uses the resolved executable and pins `--project-id <id>`. This avoids unsupported shell interpolation and binds each project process to its own registered context.

The adapter preserves unrelated settings and MCP servers. Writes go through `FileService`, including its root confinement, checksum and atomic-write boundary.

## Scope and security

- No writes to `~/.claude`, `~/.codex` or other global settings.
- No JWT, database URL, token, skill content or private key is written.
- Client settings are only a UX filter; server registry and capability policy remain authoritative.
- Project A and project B resolve and write only their own project-local files.
- `all` reports each client separately if one adapter fails.

## Status

`install`, `status`, `doctor`, `enable`, `disable` and `remove` are implemented for both verified file locations. Actual Claude/Codex client spawn smoke is **NOT RUN** in this change; the installed binaries are available, but no project settings were written outside an explicitly selected registered project.

## Validation

- `cargo fmt --check`: PASS
- `cargo check --all-targets`: PASS
- CLI help parse: PASS
- `git diff --check`: PASS
- Actual Claude/Codex client smoke: NOT RUN
- Full regression: NOT RUN after this code change; targeted compile validation passed.

## Limitations

Per-tool allow/deny commands from the plan are not exposed yet because the verified client schemas differ and the current change focuses on safe project-local server lifecycle/configuration. Server-side MCP policy remains the authorization boundary.
