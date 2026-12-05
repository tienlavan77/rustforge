# MCP Tool Phase 4 — Revision 5 Report

Ngày nghiệm thu: 2026-12-05

## Fixture và preflight

- Đã dựng MariaDB disposable server local trên port `33997`.
- `FORGERUST_MCP_TEST_DATABASE_URL` trỏ tới tài khoản root local của disposable server.
- Harness tạo database tên ngẫu nhiên, chạy migrations và cleanup/drop database sau test.
- Không xóa hoặc sửa application schema đang phục vụ.
- Không ghi credential vào source hoặc report.

## Runtime evidence

PASS:

- `mcp_operations`: CLI/API parity, two-person approval, expiry and shared rate-limit behavior.
- `mcp_persistence`: concurrent/idempotent mutation, payload conflict and audit rollback.
- `mcp_reconciliation`: restart projection, revision preservation and corrupted handler readiness failure.
- `cargo fmt --check`.
- `cargo check --all-targets`.
- `git diff --check`.

BLOCKED:

- `mcp_audit_integrity` and `mcp_audit_export` reach the disposable HTTP/MariaDB boundary but return `503 registry_unavailable` when the first post-integrity-migration audit mutation is written. The new `previous_digest/event_digest` write path is the remaining R5 defect; tests fail visibly and are not ignored.
- Because audit chain creation fails, backup metadata verification and restore/rollback smoke cannot be claimed runtime PASS.
- Full all-target regression after the R4 integrity changes is not claimed until the audit insert defect is fixed.

## Implemented R5 scope

- Disposable schema provisioning and cleanup in `tests/support/mcp_http.rs`.
- Runtime integrity verifier and tamper test target.
- Versioned v1 audit export and bounded backup metadata target.
- Chained digest fields and migration.
- Existing fail-closed readiness/error behavior remains active.

## Security

The blocked responses are stable `registry_unavailable`; no SQL, database URL, path, token, audit body or skill content is returned. Export remains Admin-only and bounded. No external Redis/distributed limiter is claimed.

## Status

```text
fixture CREATE/DROP DATABASE preflight           PASS
audit integrity runtime                          BLOCKED (digest audit insert defect)
audit export HTTP runtime                        BLOCKED (same dependency)
backup metadata                                  BLOCKED by integrity dependency
restore/reconciliation after backup              BLOCKED
deployment/rollback smoke                        BLOCKED
R3/R4 targeted regressions                       PASS where rerun
full cargo test --all-targets                    NOT RUN after blocked R5 targets
working tree                                     DIRTY
release commit                                   NOT AVAILABLE
remote exact-SHA CI                              NOT RUN
MCP Phase 4 / Revision 5                         PARTIAL local
```

## Next fix

Inspect the first audit insert after migration `20261205000500_mcp_audit_integrity`, verify column widths/constraints and make digest insertion transactional with the existing audit path. Then rerun integrity tamper, export, backup/restore, rollback and full regression before changing R5 to PASS.
