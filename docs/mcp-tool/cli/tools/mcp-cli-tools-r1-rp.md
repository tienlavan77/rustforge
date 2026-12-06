# ForgeRust MCP CLI Tools — Revision 1 Report

Ngày: 2026-12-05

## Implementation

- Added `forgerust mcp tools ...` as a user-facing alias to the existing trusted MCP admin catalog/lifecycle control plane.
- Added `forgerust mcp project tools list|add|remove` with bounded JSON/text output.
- Project exposure mutations return explicit `UNSUPPORTED`/`CONFIRMATION_REQUIRED`; they do not mutate ToolRegistry, database policy, client settings or another project.
- Added usage documentation with safe distinction between register/publish/enable, project exposure and client install.

## Boundary

Persistent project exposure policy is not present in the current schema/control plane, so the CLI refuses exposure mutations safely. The existing server-side registry/capability/project policy remains authoritative. Client allow/deny remains `UNSUPPORTED` when client schema is unverified.

## Validation

- `cargo fmt --check`: PASS
- `cargo check --all-targets`: PASS
- `git diff --check`: PASS
- Existing MCP stdio/full regression evidence: 236 passed, 0 failed, 2 ignored.
- Actual vendor client smoke: unchanged, NOT AVAILABLE / NOT RUN.

## Status

```text
MCP CLI tool exposure / Revision 1: PARTIAL local
```

Catalog alias and safe refusal are implemented. Full project exposure requires a persistent exposure policy and corresponding server/API tests before it can be marked complete.
