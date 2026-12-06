# ForgeRust MCP CLI Config — Revision 3 Report

Ngày: 2026-12-05

## R2 confirmation

R2 đã pass adapter/merge/schema parsing và stdio foundation, nhưng actual Claude/Codex client lifecycle chưa chạy. R3 bổ sung evidence rõ ràng mà không giả nhận vendor compatibility.

## Client availability and schema

| Client | Version | Project-local status | Tool filtering | Actual client smoke |
|---|---|---|---|---|
| Claude Code | `2.1.314` | `.mcp.json` schema verified bằng `claude mcp add -s project`; ForgeRust now emits `type=stdio` | NOT VERIFIED; CLI returns UNSUPPORTED | NOT RUN — no safe headless project fixture run |
| Codex CLI | `0.174.0` | `codex mcp add` probe writes global config; `.codex/config.toml` project loading NOT VERIFIED | NOT VERIFIED/UNSUPPORTED | NOT RUN |

No global settings were changed by ForgeRust or the R3 probes.

## R3 implementation

- Claude generated entry now includes the verified `type: "stdio"` field.
- Added read-only client compatibility tests for installed binary/version and Claude schema.
- Added real ForgeRust child EOF lifecycle test target.
- Kept per-tool filtering explicitly `UNSUPPORTED`; no invented client fields.
- Preserved project-local paths, deterministic `--project-id` binding, unrelated entries and server-side policy authority.

## Evidence

- `mcp_cli_config`: PASS
- `mcp_cli_config_merge`: PASS
- `mcp_cli_config_scope`: PASS
- `mcp_cli_client_compat`: PASS
- `mcp_cli_client_spawn`: PASS — child exits after stdin EOF with valid disposable database configuration.
- `mcp_stdio`: PASS — protocol/initialize/tools/list/tools/call/EOF harness.
- Claude actual client load/spawn/tools call: NOT RUN.
- Codex project-local load/spawn/tools call: NOT VERIFIED / NOT RUN.
- Project A/B actual vendor-client isolation: NOT RUN; generated project binding remains deterministic.

## Validation

- `cargo fmt --check`: PASS
- `cargo check --all-targets`: PASS
- R3 targeted tests: PASS
- Full `cargo test --all-targets --no-fail-fast -- --test-threads=1`: attempted; **224 passed, 12 failed, 2 ignored**. The 12 failures are existing MCP integration targets blocked by disposable MariaDB `PoolTimedOut` during fixture startup, not assertion failures from the R3 adapter tests.
- `git diff --check`: PASS

## Status

```text
MCP CLI config / Revision 3: PARTIAL local
```

The ForgeRust adapter and protocol lifecycle are verified. Vendor client smoke remains unrun; Codex project-local support and client-side filtering remain unverified/unsupported. No global configuration was changed.
