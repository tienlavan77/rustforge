# MCP Tool Phase 4 — Revision 3 Report

Ngày nghiệm thu: 2026-12-05

## Kết quả nghiệm thu

Revision 3 đã chạy lại full regression sau các thay đổi persistent MCP state.

### Persistent database và migration

- MariaDB disposable fixture dùng schema riêng, không xóa dữ liệu application schema.
- Migration sequence áp dụng thành công, gồm control-plane registry/policy/audit, registry serialization, schema/payload hash correction, approval requests và MariaDB fixed-window rate budgets.
- Database sạch bootstrap `mcp_registry_head` ở revision 1.
- Runtime schema hash có prefix `sha256:`; column migration đã phù hợp.
- Re-run migration không tạo duplicate.

### Admin control plane

- Production HTTP + JWT/RBAC admin list/register/publish/enable flow PASS.
- Stale revision trả conflict, không tạo committed success.
- Cùng mutation ID/payload trả cùng receipt; payload khác trả conflict.
- Agent `tools/call` không thể gọi admin mutation.
- Database commit xảy ra trước projection và notification.
- Audit failure rollback được kiểm tra bằng MariaDB trigger fixture.

### Approval

- Hai active Admin identities trong MariaDB fixture.
- Requester tự approve, payload thay đổi, approval hết hạn và replay đều bị từ chối.
- Admin thứ hai approve exact payload thì protected mutation commit.
- Destructive operations không có approval hợp lệ vẫn deny-by-default.

### Restart/reconciliation

- Dựng AppState mới từ cùng persistent database và giữ revision.
- State không bị reset hoặc resurrect.
- Corrupt handler mapping làm readiness trả not-ready.
- Reconciliation endpoint là read-only và không tạo duplicate audit.

### CLI, metrics và rate limits

- CLI admin gọi cùng HTTP control-plane API qua loopback, JWT và FileService.
- CLI/API receipt parity PASS.
- Metrics chỉ dùng fixed labels/code-defined counters và gauges.
- MariaDB fixed-window budget dùng chung cho query/mutation/tool.
- Vượt quota trả 429 và Retry-After.

## Validation

- `cargo fmt --check`: PASS
- `cargo check --all-targets`: PASS
- `cargo test --all-targets --no-fail-fast -- --test-threads=1`: PASS
- Library: 55 passed.
- Phase 3 HTTP/stdio targets: PASS.
- Phase 4 admin/persistence/policy/audit/reconciliation/operations targets: PASS.
- 2 ignored tests có lý do rõ ràng: graph migration cần `R6_ISOLATED_DATABASE_URL`; worker relation test thiếu production `code_index_tests` row.
- Không có test failed.
- Warnings không blocking: `unused_mut`, legacy unused repository method, unused `rpassword`.
- `git diff --check`: PASS.

## Security review

PASS local: Authorization/JWT/token, DB URL/password, absolute path, SQL và skill content không xuất hiện trong diagnostics. Operator test channel bị vô hiệu ở production. Rate-limit key lấy từ authenticated database user. Approval không bypass bằng `approved=true`. Agent data plane không có admin mutation route.

## Trạng thái

```text
migration/isolation/re-run                     PASS runtime
persistent mutation/revision/idempotency       PASS runtime
rollback/audit ordering                        PASS targeted runtime
restart/reconciliation                         PASS runtime
approval identity/expiry/replay                PASS runtime
HTTP/CLI parity                                PASS runtime
metrics bounded/secret-safe                    PASS runtime
shared MariaDB rate limits                     PASS runtime
Phase 3 HTTP/stdio regression                  PASS
Phase 4 regression                             PASS
full cargo test --all-targets                  PASS
ignored tests                                  2 explicit environment/fixture reasons
blocked                                        none for R3 acceptance scope
working tree                                   DIRTY
release commit                                 NOT AVAILABLE
remote exact-SHA CI                            NOT RUN
MCP Phase 4 / Revision 3                       PASS local
```

## Handoff

MCP Phase 4 Revision 3 is locally release-ready. Further work can focus on admin API versioning, audit retention/export/integrity verification, dashboards/alerting and disaster recovery. No external Redis or other distributed rate-limit platform is claimed; the implemented shared contract is MariaDB fixed-window limiting.
