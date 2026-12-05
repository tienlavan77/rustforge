# MCP Tool Phase 4 — Revision 7 Report

Ngày nghiệm thu: 2026-12-05

## R6 confirmation

R6 đã sửa MariaDB `DECIMAL` decode và đạt audit digest, export, isolated restore/reconciliation, rollback compatibility và full all-target regression. R7 giữ nguyên agent wire contract, digest format, project isolation và MariaDB fixed-window limiter.

## Production runbook

Runbook đầy đủ tại [production-runbook.md](production-runbook.md), gồm:

- migration/startup order và minimum database privileges;
- registry/policy/audit readiness dependencies;
- Admin v1 JWT/RBAC và two-person approval;
- body/header/session/in-flight/request/idle bounds;
- healthz/readyz, drain/shutdown và operator channel prohibition;
- metadata-only MCP backup vs database operator physical backup;
- audit verify/export, rollback/upgrade compatibility và incident alerts.

Retention deletion enforcement: **DEFERRED / NOT IMPLEMENTED**. A bounded Admin-only soft-archive workflow is implemented at `/api/mcp/admin/v1/audit/archive`; it requires an explicit confirmation, marks `archived_at`, excludes archived rows from normal export, and never deletes append-only evidence.

R7 implementation verifies the embedded migration set before the server binds its listener and verifies the complete audit chain before MCP registry readiness. Retention archiving is serialized with the audit head, bounded to verified records older than 30 days, and fails closed after tampering. A full logical dump/restore smoke now runs through local `mariadb-dump`/`mariadb` clients in an isolated schema; no production credentials or dump is returned through MCP.

## Runtime evidence

Using the disposable MariaDB server configured through `FORGERUST_MCP_TEST_DATABASE_URL`:

- `mcp_admin_versioning`: PASS — v1 tools/audit/metrics/reconcile/backup/verify aliases and unsupported v2 rejection.
- `mcp_audit_retention`: PASS — Admin-only soft archive, explicit confirmation and append-only preservation.
- `mcp_audit_retention::audit_archive_fails_closed_on_tamper`: PASS — retention mutation is refused after digest tampering.
- `mcp_audit_integrity`: PASS — authenticated HTTP verifier detects tampered outcome.
- `mcp_audit_export`: PASS — bounded redacted v1 export and metadata backup.
- `mcp_disaster_recovery`: PASS — full logical dump/restore through local database clients, migration verification, reconcile, readiness and incompatible migration refusal.
- `mcp_operations`, `mcp_persistence`, `mcp_reconciliation`: PASS.

Backup evidence scope is isolated schema restore. Production backup provider, encryption key ownership and external archive are **NOT VERIFIED / NOT RUN**.

Metrics use fixed code-defined labels. Degraded registry/audit failures return bounded `503 registry_unavailable`; draining returns readiness 503 and new work 503. MariaDB rate-limit failure is fail-closed through the typed control-plane error; external Redis/distributed limiter is not claimed.

## Validation

- `cargo fmt --check`: PASS
- `cargo check --all-targets`: PASS
- R7 new targets: PASS
- R6 Phase 3/Phase 4 targeted targets: PASS
- Full `cargo test --all-targets --no-fail-fast -- --test-threads=1`: PASS after final R7 changes — 226 passed, 0 failed, 2 ignored with explicit environment/fixture reasons.
- `git diff --check`: PASS

Warnings are non-blocking existing warnings (`unused_mut`, unused legacy repository method, unused `rpassword`).

## Security and release state

- Production JWT/RBAC remains required for Admin v1.
- Agent data plane has no admin mutation/verify/export route.
- Operator test channel is disabled under `APP_ENV=production`.
- Metrics, exports, backup metadata and alerts do not contain JWT, Authorization, credentials, SQL, paths, skill content or internal handles.
- Working tree: DIRTY.
- Release commit: NOT AVAILABLE.
- Remote exact-SHA CI: NOT RUN.

## Status

```text
admin API v1 compatibility                     PASS runtime
startup/migration/upgrade checks               PASS runtime
audit retention deletion                       DEFERRED / NOT IMPLEMENTED
audit soft archive policy                      PASS runtime
audit integrity/export                         PASS runtime
metrics/alerts/degraded behavior               PASS bounded local contract
isolated logical backup/restore/reconciliation PASS runtime
production backup provider                     NOT VERIFIED / NOT RUN
rollback compatibility smoke                  PASS isolated runtime
Phase 3 HTTP/stdio regression                  PASS
Phase 4 regression                             PASS
full cargo test --all-targets                  PASS
ignored                                       2 explicit environment/fixture reasons
blocked                                       production backup provider only
MCP Phase 4 / Revision 7                       PARTIAL local
```

R7 remains `PARTIAL local` because retention enforcement and production backup provider evidence are explicitly outside the current local environment. The implemented control plane is operationally hardened for the verified isolated deployment scope.
