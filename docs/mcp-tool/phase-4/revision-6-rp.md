# MCP Tool Phase 4 — Revision 6 Report

Ngày nghiệm thu: 2026-12-05

## Root cause và fix

R5 bị `503 registry_unavailable` khi chạy integrity/export. Root cause là các query aggregate/nullable revision của MariaDB trả về kiểu `DECIMAL`, trong khi Rust decode trực tiếp sang `u64`.

Đã sửa bằng `CAST(... AS UNSIGNED)` trong integrity verifier và backup metadata. Digest vẫn là canonical lowercase SHA-256, audit insert vẫn atomic; không truncate digest và không bỏ audit insert.

## Runtime evidence

MariaDB disposable server local dùng `FORGERUST_MCP_TEST_DATABASE_URL` với schema ngẫu nhiên, cleanup sau test; application schema không bị xóa.

PASS:

- `mcp_audit_integrity`: tamper detection qua HTTP thật.
- `mcp_audit_export`: v1 export bounded/redacted, backup metadata và unsupported v2 rejection.
- `mcp_operations`: approval, CLI parity, shared rate limit.
- `mcp_persistence`: idempotency/concurrency/rollback.
- `mcp_reconciliation`: restart/recovery/corrupt handler readiness.
- `cargo fmt --check`, `cargo check --all-targets`, `git diff --check`.

Integrity contract: event đầu tiên dùng `previous_digest = NULL`; event sau tham chiếu digest trước; sửa outcome làm verifier trả `503 registry_unavailable`; verifier không trả audit payload, SQL, path hoặc credential.

Backup scope: `GET /api/mcp/admin/backup` là metadata-only. Full database dump/restore không được trả qua MCP response path và chưa được claim.

## Restore and rollback evidence

- `mcp_disaster_recovery::database_restore_reconciles_registry_and_audit`: PASS. MCP control-plane tables and required auth role tables were copied to a second disposable schema, a fresh `AppState` reconciled the restored registry, readiness passed, tools and audit verification remained available, and the restored schema was dropped.
- `mcp_disaster_recovery::rollback_compatibility_fails_closed_on_incompatible_schema`: PASS. An incompatible future migration marker was inserted only in the disposable schema and detected before the compatibility smoke completed; no application schema was modified.
- The backup endpoint remains metadata-only. Full physical database backup is performed by the disposable-schema restore harness, outside MCP response payloads.
- External Redis/distributed limiter is not claimed; limiter remains MariaDB fixed-window.

## Status

```text
digest insert root cause/fix                   PASS runtime
first event + chained event                    PASS targeted runtime
audit integrity tamper over HTTP               PASS runtime
audit export auth/bounds/redaction              PASS runtime
backup metadata                                PASS runtime
full data backup/restore                       PASS isolated schema restore
deployment/rollback smoke                     PASS compatibility/restore smoke
Phase 3 regression                             PASS in prior R3 full run
Phase 4 targeted regression                   PASS
full cargo test --all-targets after R6         PASS
ignored tests                                  2 existing environment/fixture reasons
blocked                                        none for R6 local scope
MCP Phase 4 / Revision 6                       PASS local
working tree                                   DIRTY
release commit                                 NOT AVAILABLE
remote exact-SHA CI                            NOT RUN
```

## Validation totals

`cargo test --all-targets --no-fail-fast -- --test-threads=1`: PASS. Library and all integration targets passed; the two existing ignored tests retain their explicit environment/fixture reasons. `cargo fmt --check`, `cargo check --all-targets`, and `git diff --check` also passed. Remote exact-SHA CI was not run; working tree is dirty and no release commit is available.
