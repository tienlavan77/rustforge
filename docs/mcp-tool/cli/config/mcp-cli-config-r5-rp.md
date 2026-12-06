# ForgeRust MCP CLI Config — Revision 5 Report

Ngày: 2026-12-05

## R4 confirmation

R4 bị `224 passed, 12 failed, 2 ignored` do disposable MariaDB fixture `PoolTimedOut`. Vendor client smoke vẫn chưa có evidence.

## Fixture root cause and fix

Root cause được xác định ở test fixture connection lifecycle: `tests/support/mcp_http.rs` dùng pool mặc định cho owner/disposable schema, giữ quá nhiều connection trong chuỗi full regression và timeout khi server disposable đang recovery/restart. Đây là fixture resource issue, không phải production pool regression.

Đã sửa fixture bằng pool bounded riêng cho owner và restored schema:

- `max_connections=2`;
- `min_connections=0`;
- bounded acquire timeout;
- bounded idle timeout;
- không đổi production `create_pool`;
- không dùng application schema khác;
- cleanup/restore vẫn đóng pool và drop schema riêng.

## Fresh targeted evidence

Các MCP integration targets trước đây fail đều PASS sau fix:

```text
mcp_admin_tools             PASS
mcp_admin_versioning        PASS
mcp_audit_export            PASS
mcp_audit_integrity         PASS
mcp_audit_retention         PASS
mcp_disaster_recovery       PASS
mcp_operations              PASS
mcp_persistence             PASS
mcp_reconciliation          PASS
mcp_cli_client_spawn        PASS
```

## Full regression

Chạy trong một disposable MariaDB lifecycle riêng với `--test-threads=1`:

```text
236 passed
0 failed
2 ignored
```

Hai test ignored giữ nguyên lý do fixture/environment đã ghi trong test source. Đây là full regression mới sau R5 fixture change.

## Client evidence boundary

| Hạng mục | Trạng thái |
|---|---|
| Claude Code `2.1.314` schema | PASS probe (`.mcp.json`, `type=stdio`) |
| Claude actual client spawn/call | NOT AVAILABLE / NOT RUN — no safe headless smoke executed |
| Codex CLI `0.174.0` project-local loading | UNSUPPORTED/NOT VERIFIED — probe writes global config; ForgeRust does not write global |
| Codex actual client spawn/call | NOT RUN |
| Client allow/deny | UNSUPPORTED / NOT VERIFIED |
| ForgeRust stdio initialize/list/call/EOF | PASS |
| Project A/B generated config binding | PASS targeted |
| Project A/B vendor-client isolation | NOT RUN |

## Validation

- `cargo fmt --check`: PASS
- `cargo check --all-targets`: PASS
- Targeted R5 CLI/MCP tests: PASS
- Full all-targets regression: **236 passed, 0 failed, 2 ignored**
- `git diff --check`: PASS

Warnings remain existing non-blocking warnings (`unused_mut`, legacy dead code and unused dependency). No global Claude/Codex settings were modified.

## Status

```text
MCP CLI config / Revision 5: PASS local
```

Local adapter, fixture, protocol, lifecycle and full regression are now passing. Vendor client smoke remains `NOT AVAILABLE / NOT RUN` or `UNSUPPORTED` where the client capability was not verified; this boundary is explicit and no fake compatibility is claimed.
