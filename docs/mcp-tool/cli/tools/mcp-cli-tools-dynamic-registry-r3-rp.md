# ForgeRust MCP CLI Dynamic Registry — Revision 3 Report

Ngày: 2026-12-06

## Kết quả

**PARTIAL local**.

R3 đã bổ sung backfill idempotent trong transaction khởi tạo persistence: khi registry head còn revision 1, từng builtin row được kiểm tra theo `(name, version)` trước khi insert. Runtime vẫn chỉ đọc projection database và resolve `handler_key` qua allowlist Rust.

## Đã triển khai

- Seed/backfill không còn phụ thuộc điều kiện toàn bảng rỗng; database revision đầu tiên có thể bổ sung từng baseline row còn thiếu mà không duplicate row hiện hữu.
- `handler_key` được lưu và kiểm tra cùng legacy `handler`; mapping không hợp lệ fail closed.
- Các test R2 contract tiếp tục chạy: **5 passed, 0 failed**.
- `cargo check --all-targets`: PASS.
- `cargo fmt` hoàn tất.

## Kiểm thử mới nhất

- Bộ test dynamic registry/register/migration/stdio/no-token: **5 passed, 0 failed**.
- `mcp_stdio`: **0 passed, 3 failed**. Lỗi đầu tiên là `Filesystem ... QuotaExceeded` khi fixture ghi dữ liệu; các lỗi còn lại là hậu quả server stdio không khởi động được. Đây là lỗi môi trường disk quota, không được đánh dấu PASS.
- Full all-target regression chưa có summary đáng tin cậy sau thay đổi vì fixture database/filesystem bị chặn; không ghi số cũ thay thế.

## Giới hạn còn lại

- Seed baseline vẫn nằm trong explicit `persistence::initialize` transaction thay vì SQL migration tự chứa JSON schema. Đây là strategy fallback được plan cho phép nhưng cần live MariaDB evidence.
- Chưa có live disposable MariaDB evidence cho register/publish/enable, disabled-row projection, unknown handler và A/B stdio isolation trong lượt này.
- Chưa có EOF/no-orphan evidence do quota làm subprocess stdio test dừng sớm.

## Security boundary

Builtin handler vẫn allowlisted; không có shell, arbitrary executable hoặc dynamic library loading. `register-builtin` tiếp tục đi qua admin control plane và yêu cầu `FORGERUST_MCP_ADMIN_TOKEN`. `mcp client install` không dùng admin executor.

## Kết luận

R3 đã cải thiện idempotent backfill và giữ runtime database projection, nhưng live MariaDB/stdio regression bị chặn bởi filesystem quota và chưa đủ evidence để kết luận PASS local.
