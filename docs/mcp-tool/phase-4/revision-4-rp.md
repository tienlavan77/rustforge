# MCP Tool Phase 4 — Revision 4 Report

Ngày nghiệm thu: 2026-12-05

## Đã triển khai

- **Admin API versioning:** compatibility aliases under `/api/mcp/admin/v1/...`; existing unversioned routes remain compatible.
- **Audit integrity:** chained `previous_digest`/`event_digest`, bounded verifier at `GET /api/mcp/admin/audit/verify`, and tamper detection logic.
- **Audit export:** bounded redacted `GET /api/mcp/admin/audit/export` with stable `mcp-audit-v1` format.
- **Backup evidence:** metadata-only `GET /api/mcp/admin/backup`; no credentials, paths, SQL, or skill content.
- **Integrity migration:** `20261205000500_mcp_audit_integrity`.
- **Metrics/operations:** existing fixed-label metrics remain bounded; audit outcome counters are included in metrics output.
- **Retention metadata:** `archived_at` is added for future approved retention workflows; no delete endpoint is exposed.

## Security and degraded-mode behavior

- Audit verification failure returns `503 registry_unavailable` and does not return event payloads.
- Audit export is Admin-only, bounded to 100 rows, deterministic and redacted.
- Registry/policy/audit failures remain fail-closed through readiness and admin errors.
- Rate-limit storage remains MariaDB fixed-window; no external Redis/distributed platform is claimed.
- Existing production JWT/RBAC and operator test-channel restrictions remain unchanged.

## Validation

PASS:

- `cargo fmt --check`
- `cargo check --all-targets`
- `git diff --check`
- Existing Phase 3/Phase 4 regression targets remain green in the preceding R3 full regression.

BLOCKED:

- New `mcp_audit_integrity` and `mcp_audit_export` runtime tests require a disposable MariaDB account with `CREATE DATABASE`. The current configured `forgerust` user can access the application schema but cannot create isolated schemas, so these tests fail closed before execution with MariaDB access denied. No application database was cleared or modified to bypass this dependency.
- Backup/restore and production-like rollback smoke are therefore not claimed as runtime PASS in this environment.

## Status

```text
admin API v1 compatibility                     PASS code / existing HTTP coverage
audit retention metadata                       PASS migration; deletion workflow deferred
audit bounded export                           PASS code; runtime blocked by fixture privilege
audit integrity verifier                       PASS code; tamper runtime blocked by fixture privilege
metrics/alert contract                         PARTIAL bounded local metrics
degraded readiness/error behavior              PASS code
backup/restore/DR                              BLOCKED (disposable CREATE DATABASE privilege)
deployment/rollback smoke                     BLOCKED (same fixture dependency)
Phase 3 regression                             PASS in R3 full run; not changed wire semantics
full all-targets after R4                      NOT RUN to avoid claiming blocked new fixtures as pass
working tree                                   DIRTY
release commit                                 NOT AVAILABLE
remote exact-SHA CI                            NOT RUN
MCP Phase 4 / Revision 4                       PARTIAL local
```

## Required environment change

Run the new integrity/export/disaster-recovery targets with `FORGERUST_MCP_TEST_DATABASE_URL` pointing to a MariaDB account that can create and drop a disposable schema. The report must then be regenerated with the actual runtime results before R4 can be marked PASS.
