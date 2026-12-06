# ForgeRust MCP CLI Dynamic Registry — Revision 8 Report

Ngày: 2026-12-06

## Kết quả

**PARTIAL local** theo Đường B của kế hoạch R8.

Môi trường hiện tại không cấp isolated database cho test account và không cho daemon test ghi datadir. Tôi không sửa permission hệ thống, không dùng application database để giả làm disposable acceptance fixture và không xóa dữ liệu application.

## Evidence đã chạy

- Local `mcp tools` routing/mutation vẫn không qua HTTP và không đọc admin token.
- `mcp admin` thiếu token vẫn bị từ chối đúng.
- `mcp_stdio`: **3 passed, 0 failed**.
- Dynamic registry/local mutation tests: **3 targets, 4 passed, 0 failed**.
- `cargo fmt --check`: PASS.
- `git diff --check`: PASS.
- MCP fixtures dùng `.forgerust/tmp`, không dùng `/tmp` hệ thống.

## Environment preflight

- Application MariaDB: available.
- Disposable schema bằng account hiện tại: **BLOCKED**, `ERROR 1044` khi `CREATE DATABASE`.
- MariaDB datadir project-owned: **BLOCKED**, daemon không có quyền ghi (`Errcode 13`).
- HTTP server không cần chạy cho local mutation; boundary này đã được chứng minh ở R6.

## Chưa thể nghiệm thu isolated

- Fresh isolated migration/seed/register/publish/enable: BLOCKED.
- Unknown handler projection trên isolated DB: NOT VERIFIED.
- Disabled-row projection trên isolated DB: NOT VERIFIED.
- A/B project exposure với isolated fixture: BLOCKED.
- Full all-target aggregate mới: NOT VERIFIED trong lượt này.

## Boundary

`mcp tools` và `mcp client` vẫn là local path, không HTTP/token. `mcp admin` vẫn yêu cầu admin token. Builtin handler tiếp tục allowlist; không có arbitrary shell, executable hoặc dynamic library.

## Kết luận

R8 đã hoàn tất kiểm tra Đường B một cách trung thực: các phần local/stdio PASS bounded, còn isolated database, A/B và full regression bị chặn bởi quyền môi trường. Không kết luận PASS local cho toàn bộ dynamic registry.
