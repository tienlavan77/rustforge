# ForgeRust MCP CLI Dynamic Registry — Revision 7 Report

Ngày: 2026-12-06

## Kết quả

**PARTIAL local**.

R7 xác minh lại local CLI boundary và cố gắng hoàn tất disposable fixture/A-B evidence theo plan. Local registry path vẫn hoạt động không cần HTTP server hoặc admin token.

## Evidence mới

- MariaDB application instance còn hoạt động.
- Disposable schema tạo bằng account ứng dụng bị từ chối `ERROR 1044` vì account không có quyền `CREATE DATABASE`.
- Disposable MariaDB datadir trong `.forgerust/tmp` không khởi động được vì daemon account không có quyền ghi (`Errcode 13`). Không thay đổi permission hệ thống và không xóa application data.
- Live local CLI trên database đã migrate trước đó: register-builtin idempotent, publish/enable local, admin missing-token negative control đều PASS.
- `mcp_stdio`: **3 passed, 0 failed**.
- Dynamic registry/local mutation contract targets: **7 passed, 0 failed**.
- A/B exposure target không chạy được vì fixture yêu cầu `CREATE DATABASE` và nhận `ERROR 1044`; trạng thái `BLOCKED`, không đánh dấu ignored.
- Full all-target regression đã được khởi chạy với `TMPDIR=.forgerust/tmp`, nhưng không hoàn tất aggregate summary đáng tin cậy trong lượt này; trạng thái `NOT VERIFIED`.

## Boundary

`mcp tools` và `mcp client` tiếp tục dùng local path, không HTTP/token. `mcp admin` tiếp tục yêu cầu `FORGERUST_MCP_ADMIN_TOKEN`. Unknown handler chỉ được resolve qua builtin allowlist; không có arbitrary shell/executable/dynamic library.

## Phân loại

- Passed: local routing, local mutation contract, registry handler allowlist, stdio protocol/EOF/no-orphan.
- Blocked: disposable schema, A/B project exposure live fixture.
- Not verified: full all-target aggregate, live unknown-row projection trên disposable schema.
- Ignored: không có test nào bị chuyển sang ignored để che blocker.

## Kết luận

R7 đã xác nhận các boundary và stdio runtime, nhưng môi trường không cấp quyền tạo disposable schema/database và daemon datadir test không có quyền ghi. Vì vậy chưa đủ acceptance cho isolated live registry/A-B/full regression; trạng thái giữ **PARTIAL local**.
