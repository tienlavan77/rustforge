# ForgeRust MCP CLI Dynamic Registry — Revision 2 Report

Ngày: 2026-12-06

## Kết quả

**PARTIAL local**.

Revision này đã chuyển runtime stdio sang đọc projection bền vững từ database, đồng thời giữ catalog handler Rust built-in dạng allowlist. Unknown handler bị từ chối khi projection được kiểm tra; không có shell, executable hoặc dynamic library dispatch.

## Đã triển khai

- Thêm `handler_from_key` và `handler_key` trong `src/modules/mcp/registry.rs`.
- Tách `builtin_definitions()` khỏi active runtime state. `run_stdio` gọi `persistence::projection`, dựng registry từ các row đã lưu và giữ project exposure filter.
- `persistence::manifest`, validation và insert dùng trusted handler key; row có handler key không khớp sẽ fail closed.
- Thêm migration `20261206000100_mcp_builtin_handler_keys` để lưu/backfill `handler_key` tách khỏi cột legacy `handler`.
- Thêm CLI contract `forgerust mcp tools register-builtin --builtin <key> --yes`; command vẫn đi qua HTTP admin control plane và giữ yêu cầu `FORGERUST_MCP_ADMIN_TOKEN`.

## Bằng chứng kiểm tra

- `cargo fmt --check`: PASS.
- `cargo check --all-targets`: PASS.
- `git diff --check`: PASS.
- Compiler chỉ còn các warning tồn tại trước đó; không có lỗi compile.
- Năm test R2 mới: **5 passed, 0 failed** (`dynamic_registry`, `register_builtin`, `registry_migration`, `dynamic_stdio`, `no_admin_token`).

## Phần chưa đạt acceptance R2

- Các test contract/unit R2 đã có; chưa có live MariaDB integration tương ứng với từng flow.
- Baseline seed vẫn được thực hiện trong transaction khởi tạo persistence khi registry rỗng; migration hiện backfill `handler_key`, chưa tự seed đầy đủ JSON manifest độc lập.
- Full `cargo test --all-targets --no-fail-fast -- --test-threads=1` đã khởi chạy nhưng bị dừng vì các test database cần MariaDB disposable/configuration hợp lệ; không ghi nhận số passed/failed tổng hợp đáng tin cậy từ lượt này.
- Chưa có evidence live `tools/list`/`tools/call` qua một database disposable mới.

## Boundary được giữ

`mcp client install` không đi qua admin executor. Các mutation registry, bao gồm register built-in, vẫn yêu cầu admin token và policy server-side. Project exposure và capability policy tiếp tục được đánh giá từ database theo project context.

## Kết luận

Dynamic registry R2 đã có runtime database projection và handler allowlist an toàn, nhưng chưa đủ evidence migration seed và integration regression để kết luận PASS local.
