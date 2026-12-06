# ForgeRust MCP CLI Dynamic Registry — Revision 4 Report

Ngày: 2026-12-06

## Kết quả

**PARTIAL local**.

Đã xử lý một lỗi migration thực tế: migration R2 backfill `handler_key` bằng enum debug (`SkillsDiscover`) trong database cũ, trong khi runtime cần key allowlist (`skills_discover`). R4 bổ sung migration `20261206000200_mcp_normalize_builtin_handler_keys` để chuyển đổi an toàn các giá trị legacy.

## Fresh evidence

- `cargo run -- migrate` trên MariaDB ForgeRust: **PASS**.
- Database sau migration có baseline handler keys hợp lệ: `skills_discover`, `skills_load`, `skills_discover_and_load`; không có duplicate baseline name/version.
- `binary_stdio_protocol`: **PASS** sau khi sửa migration/runtime initialization.
- Sau khi dọn các disposable MariaDB/test-server process còn treo và chạy trên MariaDB chính đã migrate, toàn bộ `mcp_stdio`: **3 passed, 0 failed**. EOF và subprocess cleanup đã PASS cho protocol, scoped workflow và operator notification.
- `cargo fmt --check`: **PASS**.
- `cargo check --all-targets`: **PASS**.
- Contract tests dynamic registry/register/migration/stdio/no-token: **5 passed, 0 failed**.

## Còn bị chặn

- Các test stdio trước đó bị `Filesystem ... QuotaExceeded` do disposable MariaDB bootstrap process bị treo và chiếm `/tmp`; sau cleanup, ba test stdio đã PASS.
- Các fixture MCP stdio/HTTP mới dùng `.forgerust/tmp` trong workspace project, không dùng `std::env::temp_dir()`/`/tmp` hệ thống.
- Chưa có live register/publish/enable qua CLI admin token trong disposable schema; CLI control plane cần JWT admin hợp lệ và server HTTP đang chạy.
- Chưa có live unknown-handler mutation test; runtime mapping đã fail closed theo code nhưng chưa có evidence subprocess riêng.
- Full all-target regression chưa chạy lại trọn vẹn sau cleanup; cần một lượt riêng để lấy số liệu mới.

## Boundary

Migration mới chỉ chuẩn hóa dữ liệu legacy; không mở arbitrary executable/shell/dynamic library. `register-builtin` vẫn qua admin control plane và yêu cầu admin token. `mcp client install` vẫn không qua admin executor.

## Kết luận

R4 đã sửa blocker dữ liệu `handler_key` và chứng minh fresh migration cùng protocol stdio cơ bản hoạt động. Filesystem quota vẫn chặn các fixture ghi file, live lifecycle CLI và A/B isolation, nên chưa đủ điều kiện PASS local.
