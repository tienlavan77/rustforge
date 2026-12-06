# ForgeRust MCP CLI Dynamic Registry — Revision 12 Report

Ngày: 2026-12-06

## Kết luận

**MCP CLI dynamic registry — local code boundary: PASS**  
**MCP CLI dynamic registry — isolated integration: PASS bounded**  
**Full all-target aggregate: PASS, exit 0, 0 failed**

R12 không thêm runtime code; đây là closure report sau khi environment đã được cấp quyền cần thiết.

## Fresh closure validation

- `cargo fmt --check`: PASS.
- `cargo check --all-targets`: PASS.
- Current-project install/no-token: **2 passed, 0 failed**.
- Admin-token boundary: **1 passed, 0 failed**.
- Dynamic registry/handler allowlist: **1 passed, 0 failed**.
- Dynamic stdio projection contract: **1 passed, 0 failed**.
- `mcp_stdio`: **3 passed, 0 failed**.
- Isolated A/B exposure: **1 passed, 0 failed**.
- Isolated lifecycle/reconciliation: **3 passed, 0 failed**.
- Isolated persistence idempotency: **1 passed, 0 failed** after `TRIGGER` privilege was granted.
- Full `cargo test --all-targets --no-fail-fast -- --test-threads=1`: **exit 0, 0 failed**.

Full regression có hai test ignored với lý do dependency rõ ràng, không bị ẩn:

- graph migration test cần `R6_ISOLATED_DATABASE_URL` riêng.
- worker tests-relation invalidation case còn thiếu production relation insert stage.

## Isolated evidence

- Disposable schema creation và cleanup: PASS.
- Seed/migration/registry projection: PASS.
- Unknown handler: readiness fail-closed PASS.
- Disabled/lifecycle projection: PASS.
- A/B project exposure và stdio EOF/no-orphan: PASS.
- Database restore/reconciliation: PASS sau khi restore harness loại bỏ `LOCK TABLES`/`UNLOCK TABLES` khỏi logical dump; không xóa application database.

## Security boundary

`mcp tools` và `mcp client` chạy local, không HTTP/token. `mcp admin` vẫn yêu cầu loopback control plane và `FORGERUST_MCP_ADMIN_TOKEN`. Builtin handler vẫn allowlist Rust; không có arbitrary shell, executable hoặc dynamic library.

## Kết luận cuối

R12 hoàn tất closure cho dynamic registry trong phạm vi evidence hiện có. Không cần thêm revision tuần tự nếu không xuất hiện code, security, fixture, schema/client hoặc regression mới.
