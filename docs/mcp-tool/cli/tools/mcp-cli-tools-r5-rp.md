# ForgeRust MCP CLI Tools — Revision 5 Report

Ngày: 2026-12-06

## R4 confirmation

R4 đã có dedicated A/B stdio matrix và full regression `238 passed, 0 failed, 2 ignored`. R5 là closure/maintenance revision, không thêm capability mới.

## Final closure evidence

Fresh targeted closure:

```text
mcp_cli_tools_agent_spawn      PASS
mcp_cli_tools_project_scope    PASS
mcp_stdio                      3 passed
```

Fresh full all-target regression trong disposable MariaDB lifecycle:

```text
238 passed
0 failed
2 ignored
```

Hai ignored tests giữ nguyên lý do fixture/production relation stage trong source/output. Không có PoolTimedOut.

## Local acceptance

- Persistent project exposure: PASS.
- Project A/B stdio list/call isolation: PASS.
- Registry lifecycle precedence: PASS inherited and enforced by runtime policy.
- Wrong project override: rejected by immutable binding.
- Remove exposure does not disable global registry: PASS policy design.
- EOF/no orphan: PASS.
- HTTP parity: PASS inherited.
- Client settings do not grant server permission: PASS.

## Vendor boundary

- Claude actual vendor smoke: `NOT AVAILABLE / NOT RUN`.
- Codex actual vendor smoke: `NOT AVAILABLE / NOT RUN` or `UNSUPPORTED` for project-local capability.
- Client-side allow/deny: `UNSUPPORTED / NOT VERIFIED`.
- ForgeRust stdio exposure: PASS local.

## Validation

- `cargo fmt --check`: PASS
- `cargo check --all-targets`: PASS
- Full regression: **238 passed, 0 failed, 2 ignored**
- `git diff --check`: PASS
- HEAD: `84ce0c66075d9dde719d590ad5d09d6dba65bdce`
- Working tree: DIRTY (uncommitted current feature/report changes)
- Remote exact-SHA CI: NOT RUN

## Status

```text
MCP CLI tool exposure / Revision 5: PASS local — implementation complete
Maintenance mode: ACTIVE
```

Only actual project-exposure, stdio enforcement, policy, fixture, security, schema/client capability or regression changes should open a future revision. Vendor smoke limitations do not block local acceptance.
