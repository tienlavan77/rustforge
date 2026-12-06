# ForgeRust MCP CLI Dynamic Registry — Revision 10 Report

Ngày: 2026-12-06

## Kết quả

**PARTIAL local — environment-dependent closure**.

R10 không thêm runtime code vì review xác nhận các boundary local đã đúng. Đây là closure report, không lặp lại việc sửa code để vượt giới hạn fixture.

## Fresh verification

- `cargo fmt --check`: PASS.
- `cargo check --all-targets`: PASS.
- Local mutation/admin boundary: **2 passed, 0 failed**.
- Dynamic registry: **1 passed, 0 failed**.
- Dynamic stdio contract: **1 passed, 0 failed**.
- `mcp_stdio`: **3 passed, 0 failed**; EOF/no-orphan PASS.
- `git diff --check`: PASS.

## Boundary review

- `McpCommand::Tools` → local registry transaction, không HTTP/admin token.
- `McpCommand::Client` → local project settings path.
- `McpCommand::Admin` → HTTP loopback + `FORGERUST_MCP_ADMIN_TOKEN`.
- Builtin handler → allowlist Rust; unknown handler fail closed khi projection validate.
- Runtime stdio → persistent initialization/projection, không fallback active hardcode.
- MCP test fixture paths → `.forgerust/tmp`.

## Environment dependency

- Isolated schema: BLOCKED (`ERROR 1044`, test account không có `CREATE DATABASE`).
- Project-owned MariaDB datadir: BLOCKED (`Errcode 13`, daemon không có quyền ghi).
- Unknown-handler isolated row: NOT VERIFIED.
- Disabled-row isolated projection: NOT VERIFIED.
- A/B isolated exposure: BLOCKED.
- Full all-target aggregate sau thay đổi MCP: NOT VERIFIED; không copy số liệu cũ.

Không sửa permission hệ thống, không xóa application data và không chuyển test sang ignored.

## Kết luận

Phần implementation local, security boundary và stdio đã được xác minh. Isolated live registry/A-B và full aggregate cần environment owner cung cấp fixture được cấp quyền. Không tạo revision tiếp theo chỉ để lặp lại cùng dependency.
