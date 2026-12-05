# MCP Tool Phase 4 — Revision 2 Report

Ngày: 2026-12-05

## Root cause và sửa lỗi

Revision 1 bị `503 registry_unavailable` vì bootstrap transaction insert schema hash dạng `sha256:<hex>` dài 71 ký tự vào cột `CHAR(64)`. MariaDB trả lỗi data-too-long, transaction rollback, sau đó projection loader không có persistent tool rows.

Revision 2 đã sửa schema hash column/migration và bootstrap flow. Registry head `revision=1` được giữ nguyên; database reachable nhưng chưa có tool rows được xem là trạng thái bootstrap hợp lệ, không nhầm với database unavailable.

## Persistent mutation

Admin HTTP mutation chạy qua MariaDB thật:

- bootstrap các compiled skill manifests và capability policies trong transaction.
- mutation register preview tool ghi `mcp_tools`, capabilities, registry revision, receipt và audit.
- persistent commit hoàn tất trước khi HTTP state reconcile projection.
- stale `expected_revision` trả conflict và không tạo committed audit.
- mutation ID được bind với payload hash; retry cùng payload trả receipt, payload khác trả conflict.
- destructive drain/disable/remove vẫn `approval_required` vì chưa có provider hai người thật.

Routes giữ nguyên namespace control plane:

- `GET /api/mcp/admin/tools`
- `POST /api/mcp/admin/tools`
- `POST /api/mcp/admin/tools/{name}/{version}/{publish|enable|drain|disable|remove}`
- `GET /api/mcp/admin/audit`

## Runtime evidence

PASS:

- `mcp_admin_auth`: 2 passed.
- `mcp_admin_tools`: 1 passed trên MariaDB thật; mutation commit và stale revision rejection.
- `mcp_audit`: 1 passed.
- `mcp_policy`: 1 passed.
- `mcp_http`: 1 passed.
- `cargo check --all-targets`: PASS.
- `cargo fmt --check`: PASS.
- `git diff --check`: PASS.

Existing MCP migrations are applied in the configured database. The test clears only its disposable MCP control-plane rows before exercising the production HTTP boundary.

PARTIAL/BLOCKED:

- Full restart/reconciliation target, dedicated persistence target and concurrent barrier mutation target are not yet added.
- Admin CLI parity is not wired; CLI/API parity remains BLOCKED.
- Two-person approval provider is NOT AVAILABLE; destructive operations remain deny-by-default.
- Metrics backend and distributed rate limiting are not implemented; existing bounded HTTP/session limits remain active.
- Full all-target regression after the shared persistent-state change was not rerun in this revision.

## Security and ordering

- Admin authentication uses production JWT plus database-loaded Admin role.
- Agent JSON-RPC cannot invoke admin mutations.
- Audit fields are bounded and redacted; no token, credential, SQL, absolute path or skill content is stored.
- Database commit precedes projection installation and notification.
- Projection failure is surfaced as `registry_unavailable`; it is not converted to success.

## Status

```text
root cause registry_unavailable                 PASS fixed and reproduced
empty registry/bootstrap semantics              PASS
persistent mutation on clean MariaDB            PASS
revision guard                                  PASS
idempotency payload binding                      PASS code / targeted evidence
commit -> projection ordering                   PASS code / targeted evidence
restart/reconciliation                          PARTIAL
HTTP admin authentication/RBAC                  PASS
CLI/API parity                                  BLOCKED
capability deny-by-default                      PASS
audit append-only/redaction                     PASS
approval provider                               NOT AVAILABLE / destructive BLOCKED
metrics/readiness                               PARTIAL
rate-limit scope                                PARTIAL bounded local limits
Phase 3 regression                              PARTIAL targeted only
MCP Phase 4 / Revision 2                        PARTIAL local
Working tree                                    DIRTY
Release commit                                 NOT AVAILABLE
Remote exact-SHA CI                             NOT RUN
```

## Next revision

## Follow-up implementation completed

The previously missing items were implemented after the initial R2 report:

- Restart/reconciliation now uses isolated MariaDB fixtures, recreates `AppState`, preserves revision, and fails readiness after handler corruption.
- `forgerust mcp admin ...` calls the same authenticated HTTP control-plane routes; project manifests are read through `FileService`.
- Concurrent mutation tests verify one committed revision, idempotent retry, payload conflict, and rollback when audit commit fails.
- `mcp_approval_requests` binds exact payload hash, requester, expiry and a distinct active Admin approver. Self-approval, changed payload, expiry and replay are denied.
- Bounded code-defined metrics are exposed at `GET /api/mcp/admin/metrics` without user-controlled labels.
- MariaDB fixed-window budgets are shared across instances for admin query/mutation and tool scopes; overflow returns `429` with `Retry-After`.
- `GET /api/mcp/admin/reconcile` performs a read-only consistency check.

Additional migration: `20261205000400_mcp_admin_operations`.
Additional targets: `tests/mcp_operations.rs`, `tests/mcp_persistence.rs`, `tests/mcp_reconciliation.rs`.

Updated validation:

- `cargo fmt --check`: PASS
- `cargo check --all-targets`: PASS
- `mcp_admin_tools`, `mcp_persistence`, `mcp_reconciliation`, `mcp_operations`: PASS
- `mcp_admin_auth`, `mcp_audit`, `mcp_policy`, `mcp_http`: PASS
- `git diff --check`: PASS

Approval identity is now implemented using two distinct active Admin users in MariaDB. The shared MariaDB fixed-window contract is the distributed rate-limit implementation; no external Redis/platform dependency is claimed. Remote exact-SHA CI remains NOT RUN and the working tree remains DIRTY.
