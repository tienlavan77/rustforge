# MCP Tool Phase 4 — Revision 1 Report

Ngày: 2026-12-05

## Đã triển khai

- Persistent control-plane migrations: `mcp_tools`, `mcp_tool_capabilities`, `mcp_tool_policies`, `mcp_registry_revisions`, `mcp_registry_head`, `mcp_audit_events`.
- Persistent modules: `src/modules/mcp/persistence.rs`, `policy.rs`, `audit.rs`, `error.rs`.
- Authenticated Admin-only routes:
  - `GET /api/mcp/admin/tools`
  - `POST /api/mcp/admin/tools`
  - `POST /api/mcp/admin/tools/{name}/{version}/{publish|enable|drain|disable|remove}`
  - `GET /api/mcp/admin/audit`
- Admin routes remain outside agent JSON-RPC and use production JWT plus database RBAC.
- Capability policy is deny-by-default and uses fixed compiled handlers.
- Audit responses are bounded and redacted; secrets, paths, SQL and skill content are excluded.
- Persistent projection/reconciliation hooks were added to HTTP state and readiness.

## Approval and policy boundary

Destructive `drain`, `disable`, and `remove` operations return `approval_required`. A two-person approval provider/identity is not present, so this capability remains BLOCKED/deny-by-default rather than being simulated by a client boolean. Distributed metrics and rate-limit backends remain follow-up work.

## Runtime evidence

PASS:

- `cargo fmt --check`
- `cargo check --all-targets`
- `mcp_admin_auth`: 2 passed
- `mcp_audit`: 1 passed
- `mcp_policy`: 1 passed
- Existing `mcp_http`: 1 passed
- Migrations are present and applied in configured MariaDB.

BLOCKED:

- `mcp_admin_tools::admin_mutation_is_persistent_and_revision_guarded` returns `503 registry_unavailable` while persistent registry rows are empty. This real runtime boundary test remains failing; it was not ignored or converted into a false pass.
- Full Phase 3 and full all-target regression after shared persistence changes are not claimed until the projection/mutation transaction issue is fixed.

Warnings are non-blocking existing warnings (`unused_mut`, legacy unused repository method, unused `rpassword`).

## Status

```text
persistent schema/migrations                 PASS compile + migration presence
control-plane/data-plane separation          PASS
admin authentication/RBAC                    PASS
capability deny-by-default                   PASS
audit redaction/query bounds                 PASS
registry persistence/restart recovery        BLOCKED
optimistic concurrency/idempotency           PARTIAL / blocked runtime evidence
approval policy                              BLOCKED
metrics/health/readiness                     PARTIAL
rate-limit contract                          PARTIAL
CLI/API parity                               BLOCKED (admin CLI not wired)
Phase 3 regression                           PARTIAL
MCP Phase 4 / Revision 1                    PARTIAL local
Working tree                                 DIRTY
Release commit                              NOT AVAILABLE
Remote exact-SHA CI                          NOT RUN
```

## Next revision

Fix the persistent projection/mutation transaction failure first, then add CLI service parity, restart reconciliation, concurrent mutation tests, approval identity workflow, metrics and rate-limit evidence.
