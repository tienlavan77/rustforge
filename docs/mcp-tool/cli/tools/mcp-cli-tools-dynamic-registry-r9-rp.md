# ForgeRust MCP CLI Dynamic Registry — Revision 9 Report

Ngày: 2026-12-06

## Kết quả

**PARTIAL local — environment-blocked**.

R9 là closure review theo policy không false pass. Không có code/runtime change mới vì các boundary cần kiểm tra đã đúng từ R6-R8.

## Code boundary verification

- `McpCommand::Tools` gọi local registry executor, không gọi `admin_execute()`.
- `McpCommand::Client` dùng local project settings path.
- `admin_execute()` vẫn kiểm tra `FORGERUST_MCP_ADMIN_TOKEN`.
- Builtin handler chỉ resolve qua allowlist.
- Runtime stdio dùng persistent initialization/projection, không fallback active list hardcode.
- Fixture MCP dùng `.forgerust/tmp`.

## Fresh validation

- `cargo fmt --check`: PASS.
- `cargo check --all-targets`: PASS.
- Dynamic registry: **1 passed, 0 failed**.
- Dynamic stdio contract: **1 passed, 0 failed**.
- Local mutation/admin boundary: **2 passed, 0 failed**.
- `mcp_stdio`: **3 passed, 0 failed**.
- `git diff --check`: PASS.

## Environment-blocked evidence

- Isolated database/schema: BLOCKED; test account không có quyền `CREATE DATABASE` (`ERROR 1044`).
- Project-owned MariaDB datadir: BLOCKED; daemon không có quyền ghi (`Errcode 13`).
- Unknown-handler isolated projection: NOT VERIFIED.
- Disabled-row isolated projection: NOT VERIFIED.
- A/B exposure trên isolated fixture: BLOCKED.
- Full all-target aggregate sau các thay đổi MCP: NOT VERIFIED; không dùng số liệu cũ để thay thế.

Không sửa permission hệ thống, không xóa application database/data và không chuyển test thành ignored.

## Security boundary

Local `mcp tools`/`mcp client` không cần HTTP server hoặc admin token. `mcp admin` vẫn yêu cầu loopback control plane và admin token. Không cho arbitrary shell, executable hoặc dynamic library handler.

## Kết luận

Implementation local đã được xác minh bounded; stdio/EOF/no-orphan PASS. Isolated database, unknown-row, A/B và full regression vẫn phụ thuộc environment chưa được cấp quyền. Không mở revision tiếp theo chỉ để lặp lại cùng blocker.
