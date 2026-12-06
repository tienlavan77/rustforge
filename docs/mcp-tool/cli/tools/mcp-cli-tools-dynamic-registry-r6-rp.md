# ForgeRust MCP CLI Dynamic Registry — Revision 6 Report

Ngày: 2026-12-06

## Kết quả

**PARTIAL local**.

R6 đã xử lý boundary mà R5 yêu cầu: `McpCommand::Tools` không còn tự động gọi `admin_execute()`. Các mutation local dùng database transaction trực tiếp; `McpCommand::Admin` vẫn giữ HTTP loopback và `FORGERUST_MCP_ADMIN_TOKEN`.

## Đã triển khai

- Thêm local registry executor cho `mcp tools list/register-builtin/publish/enable/disable`.
- `register-builtin` lấy metadata từ trusted builtin catalog, từ chối key lạ và trả kết quả idempotent khi row cùng metadata đã tồn tại.
- Lifecycle local dùng persistence transaction, revision head và audit path hiện có.
- Admin executor không bị thay đổi: vẫn yêu cầu token.
- Thêm test `tests/mcp_cli_tools_local_mutation.rs` kiểm tra routing local và negative admin-token boundary.

## Kiểm thử

- Dynamic registry, register builtin, local mutation, migration, dynamic stdio, no-token: **6 test targets, 7 passed, 0 failed**.
- `cargo check --all-targets`: **PASS**.
- `cargo fmt --check`: **PASS**.
- MCP stdio trước đó: **3 passed, 0 failed** sau khi fixture chuyển sang `.forgerust/tmp`.
- Live local CLI trên MariaDB chính đã migrate, không có listener HTTP ở port 3300 và `FORGERUST_MCP_ADMIN_TOKEN` unset:
  - `mcp tools handlers list --json`: PASS.
  - `mcp tools register-builtin --builtin skills_discover --yes`: PASS, idempotent row `enabled`.
  - `mcp tools publish --name skills_discover --version 1 ...`: PASS, local receipt revision 2.
  - `mcp tools enable --name skills_discover --version 1 ...`: PASS, local receipt status `enabled`.
  - `mcp tools list --json`: PASS, persistent rows đọc lại sau process exit.
  - `mcp admin tools list` không token: PASS negative control, trả `MCP admin token is required`.
- Combined `mcp_cli_tools_local_mutation` + `mcp_stdio`: **5 passed, 0 failed**.
- Disposable-schema attempt: **BLOCKED**. The configured MariaDB account cannot create a database on the application instance (`ERROR 1044`), and a project-owned MariaDB datadir under `.forgerust/tmp` cannot be initialized because the daemon account lacks write permission (`Errcode 13`). No production data was changed.

## R5 report gap

`mcp-cli-tools-dynamic-registry-r5-rp.md` hiện có trong workspace dưới nhóm tài liệu CLI, nhưng chưa có evidence live local mutation riêng trước thay đổi R6. R6 report này không sao chép số liệu cũ và chỉ ghi test mới chạy.

## Chưa đạt acceptance đầy đủ

- Live CLI process boundary đã chạy với HTTP server tắt và token unset; evidence trên dùng database application đã migrate, chưa phải disposable schema riêng.
- Full `cargo test --all-targets --no-fail-fast -- --test-threads=1` was started with `TMPDIR=.forgerust/tmp` but did not finish with a reliable aggregate summary in this run; it is therefore `NOT VERIFIED`, not PASS.
- Chưa có full all-target regression summary mới sau khi đổi routing.
- Chưa có live unknown-handler row test và A/B exposure flow riêng cho local mutation.

## Boundary

`mcp tools ...` và `mcp client ...` là local path, không cần HTTP server hoặc admin token. `mcp admin ...` vẫn là remote control-plane path và bắt buộc admin token. Không có arbitrary shell, executable hoặc dynamic library handler.

## Kết luận

R6 đã triển khai đúng local CLI routing và giữ admin security boundary. Vì live process/database matrix và full regression mới chưa hoàn tất, trạng thái là **PARTIAL local**.
