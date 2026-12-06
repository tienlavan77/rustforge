# ForgeRust MCP Phase 4 Production Runbook

Revision: 14 (final local acceptance)

## Local implementation acceptance

The MCP Phase 4 implementation is complete when the repository acceptance matrix and runtime regression pass. This local result covers registry/policy/audit persistence, Admin v1 authorization, project isolation, HTTP/stdio transport, SSE, readiness/drain, rate limits, integrity/export/archive and isolated restore/reconciliation.

Local acceptance status: **PASS local — implementation complete**.

## Startup and migrations

Apply migrations in repository order before traffic. The server loads and verifies `mcp_registry_head`, compiled handlers, policy rows and the chained audit store before `/readyz` becomes ready. Missing schema, invalid handler/capability, audit integrity failure or database unavailability fails closed. The minimum database principal needs migration ownership during deployment and CRUD/transaction access to the isolated application schema at runtime; it must not receive arbitrary filesystem or shell access.

## API and security

Use the authenticated Admin namespace under `/api/mcp/admin/v1/...`. JWT validation and MariaDB-loaded Admin roles run at the HTTP boundary. The agent JSON-RPC namespace has no registry mutation method. Protected drain/disable/remove operations require two distinct active Admin identities and an exact payload hash. The test operator side-channel is prohibited when `APP_ENV=production`.

## Bounds and health

Body 1 MiB for agent messages, 16 KiB aggregate headers, 256 sessions, 64 SSE events, 8 in-flight calls, 30-minute idle and 30-second finite request timeout. MariaDB fixed-window budgets are 30 mutations, 60 admin queries and 120 tool calls per authenticated principal per UTC minute. `/healthz` is liveness; `/readyz` is dependency-aware readiness and returns 503 while draining or when registry/audit verification fails.

## Audit and backup

`/api/mcp/admin/v1/audit/export` is a bounded logical redacted export. `/api/mcp/admin/v1/audit/verify` is read-only integrity verification. `/api/mcp/admin/v1/backup` returns metadata only. Physical backup, encryption keys, retention archive and restore access belong to the database/deployment operator; no dump, password, JWT, private key, SQL, absolute path or skill content is returned through MCP.

Retention deletion/archival enforcement is deferred. Audit history is append-only in the application path; any future deletion requires a separately approved control-plane operation and verification/hold policy.

## Production deployment prerequisites

Production backup provider, KMS/encryption/rotation, immutable retention/legal hold, staging/production smoke, deployment alert routing, remote exact-SHA CI and release artifact verification are owned by deployment/database/security/release owners. These prerequisites are outside local Phase 4 acceptance and must not change the local implementation status.

## Ownership and preflight handoff

| Responsibility | Required access/role | Preflight/evidence | Status |
|---|---|---|---|
| Application/runtime | deploy and drain service, no database DDL | `/healthz`, `/readyz`, drain smoke | PASS local / owner: runtime |
| Database | application schema CRUD/transaction; migration role only during deploy | migration version/checksum and isolated restore | PASS isolated / owner: database |
| Backup provider | backup/restore operator role, isolated target | provider identity, scope, success alert, restore run ID | NOT RUN / owner: backup |
| KMS/secret manager | decrypt/use key, no key material export | key ownership, rotation and access audit | NOT RUN / owner: security |
| Security/RBAC | Admin role and trusted proxy/JWT policy | Admin denial matrix and issuer/audience probe | PASS local / owner: security |
| Deployment/rollback | drain, rollback and isolated restore | compatibility marker and readiness probe | PASS isolated / owner: deployment |
| CI/release | exact commit workflow and artifact verification | remote run ID and release commit | NOT RUN / owner: release |
| Incident response | alert routing and disable procedure | alert drill, operator channel disabled | NOT RUN / owner: incident |
| Retention/legal hold | archive storage, hold and deletion authority | policy/hold record and bounded archive review | DEFERRED / owner: legal+database |

No credential, token, private key, database URL or secret-manager value belongs in this runbook.

## Drain, upgrade and rollback

Signal drain before upgrade or rollback. Readiness becomes 503 and new MCP work returns `503 server_draining`; allow in-flight work to finish or hit the configured timeout. Verify schema compatibility before routing traffic: an old binary with an incompatible future migration must refuse readiness. Restore into an isolated target, verify audit integrity and revision monotonicity, reconcile the live registry, then resume traffic. Never delete migration rows or rewrite audit history to force compatibility.

## Incidents and alerts

Alert on readiness loss, registry revision stall, reconciliation failure, audit integrity failure, audit write failure, MariaDB rate-limit errors, 429 spikes, approval rejection/expiry spikes, SSE queue drops, in-flight saturation and Admin authentication denial spikes. Alert fields use bounded reason codes and correlation IDs only.

## Revision 8 release handoff

Soft archive is bounded and verified; physical retention deletion remains deferred. Audit history is append-only in the application path. The deployment/database owner owns archive storage lifecycle, legal hold, immutable backup retention, encryption keys and restore access. Use `release-checklist.md` before deployment; production compliance requires evidence outside this repository.

## Revision 10 deployment verification matrix

| Verification | Probe/order | Expected result | Status |
|---|---|---|---|
| Exact artifact | verify binary checksum and commit in deployment system | artifact matches approved release | NOT RUN |
| Staging startup | migrations, registry/policy/audit load, `/healthz`, `/readyz` | ready only after all checks | NOT RUN |
| Staging protocol | Admin v1, HTTP/stdio initialize/list/call, SSE | bounded responses and isolation | NOT RUN |
| Staging recovery | metadata backup, provider restore, audit verify, reconciliation | isolated restore ready | BLOCKED — provider not supplied |
| Alert drill | backup, integrity, readiness, 429, auth denial and drain events | bounded alert reaches incident owner | NOT RUN |
| Production cutover | approval, drain window, rollback owner | no unapproved production mutation | BLOCKED — authorization not supplied |

Production smoke must use secret-manager credentials and redacted run IDs outside this repository. Local fixtures cannot satisfy this matrix.

## Revision 11 maintenance mode

| Trigger | Required action | Evidence before traffic |
|---|---|---|
| Security patch | open a new revision and run affected regression | targeted tests and security review |
| Migration/schema change | restore into isolated schema first | migration checksum, audit verify, reconciliation |
| Audit integrity incident | fail closed and preserve history | incident record and read-only verification |
| Backup/restore change | deployment-owner drill | redacted provider/run status |
| Rate-limit change | abuse and overflow regression | bounded counters and 429 behavior |
| Admin API breaking change | versioned API revision | compatibility and auth tests |

No production incident may rewrite or delete audit history to hide an event. New Phase 4 work opens only for a listed trigger or an authorized deployment evidence update.


## Revision 13 local acceptance

Implementation local is complete and maintenance mode is active. Production backup/KMS, staging smoke, legal hold, alert routing and remote release remain deployment-owner dependencies. Open a new revision only for an actual code/schema/policy/security change or authorized production evidence.
