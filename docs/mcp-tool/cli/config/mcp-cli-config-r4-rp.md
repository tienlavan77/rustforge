# ForgeRust MCP CLI Config — Revision 4 Report

Ngày: 2026-12-05

## R3 confirmation

R3 đã pass ForgeRust adapter, Claude schema fixture, stdio protocol/EOF harness và client compatibility probes. Actual Claude/Codex vendor smoke vẫn chưa chạy; full regression của R3 có `12 PoolTimedOut` failures.

## PoolTimedOut investigation

Đã reproduce riêng `mcp_admin_tools` và các MCP integration targets với `--test-threads=1`. Failure xảy ra tại `tests/support/mcp_http.rs` khi fixture cố kết nối disposable MariaDB, trước assertion production. MariaDB port `33997` từng được khởi động lại và báo `ready for connections`, nhưng fixture pool vẫn timeout và tiến trình disposable server không giữ ổn định qua các lần chạy. Đây là environment/fixture availability issue; không sửa bằng cách tăng timeout vô hạn, bỏ test hoặc đánh dấu ignored.

Phân loại R4:

```text
MCP integration fixture: BLOCKED — disposable MariaDB pool unavailable/stale
Production code regression: NOT INDICATED
Test assertion regression: NOT INDICATED
```

## R4 implementation/evidence

- Giữ Claude `.mcp.json` project-local với `type=stdio`, command absolute và `--project-id`.
- Giữ Codex `.codex/config.toml` adapter ở trạng thái safe refusal boundary; Codex project-local runtime loading chưa được xác minh.
- Giữ client-side tool filtering `UNSUPPORTED`; không ghi field giả.
- `mcp_cli_client_spawn`: PASS với disposable database configuration hợp lệ; child exits sau stdin EOF.
- `mcp_cli_client_compat`: PASS — Claude/Codex binaries available (`2.1.314`, `0.174.0`) và Claude schema fixture parse.
- `mcp_stdio`: PASS.
- Project A/B actual vendor client smoke: NOT RUN.

## Validation

- `cargo fmt --check`: PASS
- `cargo check --all-targets`: PASS
- R4 targeted CLI/config/stdio tests: PASS khi fixture không yêu cầu MariaDB disposable integration.
- `git diff --check`: PASS
- Full regression rerun: **224 passed, 12 failed, 2 ignored**; 12 failures vẫn là `PoolTimedOut` ở MCP disposable fixture.
- Ignored tests giữ nguyên lý do fixture/environment đã ghi trong test output.

## Client boundary

| Hạng mục | Trạng thái |
|---|---|
| Claude schema | PASS fixture/schema probe |
| Claude actual client spawn/call | NOT RUN |
| Codex project-local loading | NOT VERIFIED / NOT RUN |
| Codex actual client spawn/call | NOT RUN |
| Client tool allow/deny | UNSUPPORTED / NOT VERIFIED |
| ForgeRust subprocess initialize/list/call/EOF | PASS |
| Project A/B vendor-client isolation | NOT RUN |

## Status

```text
MCP CLI config / Revision 4: PARTIAL local
```

R4 không thể nâng status vì full regression vẫn có 12 failures do disposable MariaDB fixture unavailable. Vendor client smoke cũng chưa được chạy. Không có global Claude/Codex settings nào bị sửa.
