# ForgeRust MCP CLI Config — Revision 6 Report

Ngày: 2026-12-05

## R5 confirmation

R5 đã sửa disposable MariaDB fixture bằng pool bounded và đạt `236 passed, 0 failed, 2 ignored`. R6 là closure report, không mở rộng transport, adapter hoặc vendor integration giả định.

## Final local acceptance

| Hạng mục | Trạng thái |
|---|---|
| Project-local Claude `.mcp.json` adapter | PASS |
| Project-local Codex adapter/safe refusal | PASS adapter; client runtime NOT VERIFIED |
| Deterministic `mcp-server --project-id` binding | PASS |
| Safe merge/unrelated entries/remove scope | PASS |
| Tool filtering | UNSUPPORTED / NOT VERIFIED; no invented fields |
| ForgeRust stdio initialize/list/call/EOF | PASS |
| MariaDB disposable fixture | PASS bounded owner/restored-schema pools |
| Full all-target regression | **236 passed, 0 failed, 2 ignored** |
| `cargo fmt --check` | PASS |
| `cargo check --all-targets` | PASS |
| `git diff --check` | PASS |

## Fresh final validation

Full regression was rerun in a fresh disposable MariaDB lifecycle with `--test-threads=1`; it completed with 236 passed, 0 failed and 2 ignored. The two ignored tests retain explicit fixture/environment reasons in source/output. HEAD remains `84ce0c66075d9dde719d590ad5d09d6dba65bdce`; working tree is dirty because the current feature/report changes are not committed.

## Explicit vendor boundary

- Claude Code schema: PASS probe (`.mcp.json`, `mcpServers`, stdio command/args/type).
- Claude actual vendor spawn/call: `NOT AVAILABLE / NOT RUN` because no safe headless smoke was executed.
- Codex project-local loading: `UNSUPPORTED / NOT VERIFIED` for tested `0.174.0` probe; `codex mcp add` wrote global configuration, and ForgeRust never writes global config automatically.
- Codex actual vendor spawn/call: `NOT RUN`.
- Client-side allow/deny: `UNSUPPORTED / NOT VERIFIED`; server ToolRegistry/capability/project policy remains authoritative.
- Project A/B vendor-client isolation: `NOT RUN`; generated project bindings and ForgeRust server isolation are PASS targeted.

## Maintenance boundary

```text
MCP CLI config / Revision 6: PASS local — implementation complete
```

Maintenance mode is active. Open a new revision only for an actual fixture regression, config schema/client capability change, adapter/security/policy change, EOF lifecycle regression or a new full-regression failure. Do not open another revision merely to repeat unavailable vendor smoke or unsupported Codex/project filtering.

Production/remote HTTP scope and vendor client compatibility remain outside this local acceptance.
