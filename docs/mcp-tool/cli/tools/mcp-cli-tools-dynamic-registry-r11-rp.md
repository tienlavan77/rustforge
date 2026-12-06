# ForgeRust MCP CLI Dynamic Registry — Revision 11 Report

Ngày: 2026-12-06

## Kết luận

**MCP CLI dynamic registry — local code boundary: PASS**  
**MCP CLI dynamic registry — isolated integration: PASS bounded**  
**Full all-target aggregate: PASS (exit 0, 0 failed)**

R11 là closure cuối cho phần code, không thêm runtime change mới.

## Fresh closure validation

- `cargo fmt --check`: PASS.
- `cargo check --all-targets`: PASS.
- Local mutation/admin boundary: **2 passed, 0 failed**.
- Dynamic registry: **1 passed, 0 failed**.
- Dynamic stdio contract: **1 passed, 0 failed**.
- Current-project install: **2 passed, 0 failed**.
- `mcp_stdio`: **3 passed, 0 failed**.
- Full `cargo test --all-targets --no-fail-fast -- --test-threads=1`: **PASS, exit 0, 0 failed**. Two pre-existing tests remain ignored with explicit dependency/relation reasons (`graph_reconciliation` disposable R6 schema and one worker tests-relation publication case); they were not changed or hidden.
- Isolated A/B exposure: **1 passed, 0 failed** (`mcp_cli_tools_agent_spawn`).
- Isolated lifecycle/reconciliation: **3 passed, 0 failed** (`mcp_operations`, `mcp_reconciliation`, A/B exposure); unknown handler makes readiness unavailable as required.
- Isolated persistence idempotency: **FAILED/BLOCKED** because the test account lacks `TRIGGER` privilege on the disposable schema.
- After `TRIGGER` was granted, `mcp_persistence::mutation_retry_is_idempotent`: **1 passed, 0 failed**.
- Combined isolated MCP targets (`mcp_operations`, `mcp_reconciliation`, `mcp_cli_tools_agent_spawn`, `mcp_stdio`): **7 passed, 0 failed**.
- `git diff --check`: PASS.

## Code boundary đã chốt

- `mcp tools` dùng local database transaction, không HTTP và không admin token.
- `mcp client` dùng local project settings, không HTTP/token/project ID trong current-directory contract.
- `mcp admin` vẫn giữ loopback HTTP và yêu cầu `FORGERUST_MCP_ADMIN_TOKEN`.
- Builtin handler chỉ resolve qua allowlist Rust.
- Runtime stdio đọc persistent registry initialization/projection, không fallback active hardcode.
- MCP test fixture paths dùng `.forgerust/tmp`.

## Isolated integration

- Disposable schema: **AVAILABLE**; A/B fixture created and cleaned successfully.
- Project-owned MariaDB datadir: not used; no system permission changes.
- Unknown-handler projection: **PASS** through reconciliation readiness fail-closed test.
- Disabled-row lifecycle/projection: covered by lifecycle/reconciliation tests.
- A/B isolated exposure: **PASS**.
- Persistence idempotency: **PASS** after the test account received `TRIGGER`.
- Full all-target aggregate: **PASS, exit 0, 0 failed**; the only ignored cases retain their explicit dependency/relation reasons.

Không xóa application data và không đánh dấu test ignored. Quyền `TRIGGER` đã được cấp cho test account; persistence/audit idempotency đã PASS.

## Maintenance boundary

Không cần mở revision tiếp theo chỉ để lặp lại cùng permission blocker. Chỉ mở lại khi environment owner cung cấp isolated fixture hợp lệ hoặc có code/security/fixture regression mới.
