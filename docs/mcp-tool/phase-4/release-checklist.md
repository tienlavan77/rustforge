# ForgeRust MCP Phase 4 Release Checklist

Revision: 14

This checklist separates repository evidence from deployment-owner evidence. It contains no credentials, dumps or private key material.

## A. Required for local MCP implementation acceptance

All rows in this section must be PASS for local acceptance.

| Check | Evidence | Status | Owner/dependency |
|---|---|---|---|
| Migration checksum/version before listener bind | `mcp_disaster_recovery` | PASS local | ForgeRust |
| Audit chain before readiness | `mcp_audit_integrity`, readiness smoke | PASS local | ForgeRust |
| Registry/policy reconciliation | `mcp_reconciliation`, recovery smoke | PASS local | ForgeRust |
| Admin v1 auth/RBAC/two-person approval | `mcp_admin_auth`, `mcp_operations` | PASS local | ForgeRust |
| Agent cannot mutate control plane | `mcp_admin_auth` | PASS local | ForgeRust |
| Soft archive and integrity guard | `mcp_audit_retention` | PASS local | ForgeRust |
| Physical retention deletion | No endpoint; append-only evidence preserved | DEFERRED | Deployment/database owner |
| Metadata-only MCP backup | `mcp_audit_export` | PASS local | ForgeRust |
| Logical backup/restore/reconcile | `mcp_disaster_recovery` with isolated MariaDB | PASS isolated | ForgeRust |
| Production backup provider | No authorized provider in this environment | NOT VERIFIED / NOT RUN | Deployment/database owner |
| Encryption/key ownership/rotation | Requires deployment KMS evidence | NOT VERIFIED / NOT RUN | Deployment/security owner |
| Immutable retention/legal hold | Requires provider policy evidence | NOT VERIFIED / NOT RUN | Deployment/legal owner |
| Metrics/alerts/degraded mode | MCP operations/HTTP tests/runbook | PASS bounded local | ForgeRust + operations |
| Rate-limit failure closed | `mcp_operations` | PASS local | ForgeRust |
| Production operator channel disabled | startup security test | PASS local | ForgeRust |
| Health/readiness/drain | HTTP/startup/shutdown tests | PASS local | ForgeRust |
| Secret-safe responses/logs | auth/export/backup/security tests | PASS local | ForgeRust |
| Rollback compatibility | recovery smoke | PASS isolated | ForgeRust |
| Full regression | `cargo test --all-targets --no-fail-fast -- --test-threads=1` | PASS local | ForgeRust |
| Remote CI/release commit | Not run/requested | NOT RUN | Release owner |

## B. Required before production deployment

The following dependencies do not block local Phase 4 acceptance and remain owner-controlled.

## Revision 9 deployment-owner preflight

| Dependency | Required role/access | Probe | Expected result | Status |
|---|---|---|---|---|
| Backup provider | backup operator + isolated restore target | provider identity and restore run ID | scoped backup restores and verifies | BLOCKED / not provided |
| KMS/secret manager | decrypt/use only; no key export | key ownership/rotation/access audit | decrypt succeeds without exposing key | BLOCKED / not provided |
| Immutable retention/legal hold | policy administrator | WORM/hold policy probe | retention and hold are enforced | BLOCKED / not provided |
| Trusted proxy/TLS | deployment security role | forwarded identity and TLS probe | only approved boundary accepted | NOT RUN |
| Alert routing | incident-response role | backup/readyz/audit/429 drill | alert arrives with bounded labels | NOT RUN |

All blocked/not-run items belong to deployment owners. Do not replace them with fake local providers or fixtures.

## Handoff

1. Deployment owner records provider, KMS key, immutable retention and restore run IDs in the deployment system, never in this repository.
2. Run an isolated restore, verify audit integrity, registry revision and readiness.
3. Confirm legal/operational hold and deletion authority before designing physical deletion.
4. Attach exact commit and remote CI evidence before claiming production readiness.

## Revision 10 alert and incident drill matrix

| Drill | Required signal | Expected bounded fields | Status |
|---|---|---|---|
| Backup failure | provider/job failure | service, scope, reason, time, correlation ID | NOT RUN |
| Restore/integrity failure | restore or digest failure | `registry_unavailable`, target class, time | NOT RUN |
| Readiness loss | `/readyz` 503 | service, dependency, time | NOT RUN |
| Rate-limit failure/429 spike | rejection/backend error counter | fixed scope and reason only | PASS local contract / NOT RUN deployment |
| Approval/auth denial spike | policy/auth counters | fixed reason and correlation ID | PASS local contract / NOT RUN deployment |
| SSE/in-flight saturation | queue/drop/limit counter | fixed transport scope | PASS local contract / NOT RUN deployment |
| Server drain | readiness 503 and new-work rejection | drain state and time | PASS local |

Alert backends must never receive Authorization, JWT, database URL, SQL, source path, skill content, KMS value or dump data.

## Maintenance ownership

| Area | Owner | Review cadence | Trigger for new revision |
|---|---|---|---|
| Security and Admin API | security/runtime | each security patch and API change | incident or breaking change |
| Database migrations | database owner | every migration | schema or rollback change |
| Backup/KMS/restore | deployment/security owner | each provider/key change and scheduled drill | provider/KMS evidence |
| Retention/legal hold | legal/database owner | policy review and hold change | approved deletion policy |
| Alerts/incidents | incident-response owner | each drill and incident | alert routing or incident |
| CI/release | release owner | each release | authorized exact-SHA run |


## Revision 14 closure

Local implementation and acceptance are complete. Keep production rows as `NOT RUN`, `BLOCKED` or `DEFERRED` until deployment owners provide redacted evidence outside this repository; these rows do not change the local PASS status.
