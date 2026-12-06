# ForgeRust MCP CLI Dynamic Registry — Revision 12
## Hướng dẫn nghiệm thu cuối và xử lý code dứt điểm

> Ngày: 2026-12-06
>
> Nguồn: `mcp-cli-tools-dynamic-registry-r11-rp.md`.
>
> Trạng thái: FINAL ACCEPTANCE BOUNDARY / MAINTENANCE MODE

## 1. Quyết định nghiệm thu R11

R11 đủ điều kiện nghiệm thu phần code local với phạm vi được phân tầng:

```text
MCP CLI dynamic registry — local code boundary: ACCEPTED / PASS
MCP CLI dynamic registry — isolated integration: BLOCKED
Full all-target aggregate: NOT VERIFIED
```

Không được chuyển trạng thái thành `PASS` cho toàn bộ dynamic registry, vì R11 chưa có evidence mới cho:

```text
unknown-handler row trên isolated database;
disabled-row projection trên isolated database;
A/B project exposure trên isolated fixture;
full all-target aggregate sau thay đổi MCP.
```

Đây là giới hạn evidence do environment, không phải một code defect đã biết.

## 2. Quyết định code R12

**Không thực hiện runtime code change trong R12.**

R11 đã xác nhận các boundary cần giữ:

```text
mcp tools register/publish/enable/disable
  -> local database/service transaction
  -> không HTTP
  -> không FORGERUST_MCP_ADMIN_TOKEN

mcp client install/status/doctor/enable/disable/remove
  -> current managed project settings
  -> không HTTP
  -> không admin token
  -> không cần project ID trong workflow bình thường

mcp admin ...
  -> loopback HTTP control plane
  -> FORGERUST_MCP_ADMIN_TOKEN bắt buộc

runtime stdio
  -> persistent registry projection
  -> builtin handler allowlist
  -> unknown handler fail closed
  -> không fallback active hardcoded
```

Không sửa code chỉ để làm cho một fixture bị thiếu quyền trở thành PASS.

## 3. Những thay đổi bị cấm trong R12

Không thực hiện các workaround sau:

```text
đổi production pool hoặc schema để né lỗi fixture;
đổi permission hệ thống hoặc chown/chmod datadir;
xóa application database/data/logs;
chuyển local mcp tools qua HTTP/admin executor;
bỏ yêu cầu token của mcp admin;
cho phép shell, executable, arbitrary filesystem, network hoặc dynamic library handler;
fallback sang danh sách tool hardcoded khi database không khả dụng;
nuốt lỗi projection thành tools/list rỗng;
đánh dấu test ignored hoặc sửa assertion để che lỗi;
ghi PASS cho test chưa chạy hoặc bị environment-blocked.
```

## 4. Closure validation tối thiểu

Nếu cần ghi nhận closure mới, chỉ chạy các kiểm tra không yêu cầu tạo database hoặc datadir mới:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_cli_tools_local_mutation --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_dynamic_registry --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_dynamic_stdio --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_install_current_project --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_no_admin_token --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
git diff --check
```

Chỉ ghi số test từ command đã chạy đến exit. Không copy aggregate từ R10 hoặc R11. Nếu không có code change và environment không đổi, không cần chạy lại để tạo thêm revision.

## 5. Nếu environment owner cung cấp fixture mới

Đó là một verification event mới, không phải lý do sửa code R12. Khi có disposable MariaDB instance/schema được cấp quyền, chạy một matrix fresh:

```text
migration/seed mới;
register/publish/enable/disable local, không HTTP/token;
unknown handler fail closed;
disabled row không xuất hiện và call bị reject;
project A/B exposure isolation;
EOF/no-orphan cho các child process;
cargo test --all-targets và aggregate mới.
```

Chỉ nâng isolated integration thành `PASS` khi toàn bộ matrix thực sự chạy và có kết quả mới với `0 failed`. Nếu fixture vẫn không có, giữ nguyên:

```text
isolated integration: BLOCKED — environment owner dependency
```

## 6. Điều kiện mở lại revision

Sau R12, không tạo R13 chỉ vì các lỗi cũ vẫn còn:

```text
ERROR 1044;
Errcode 13;
vendor Claude/Codex smoke unavailable;
full aggregate chưa chạy do fixture không có.
```

Chỉ mở revision mới nếu xuất hiện ít nhất một sự kiện mới:

```text
code/runtime change;
security hoặc policy finding;
regression mới;
fixture/harness implementation change;
isolated environment đã được cấp quyền;
MCP schema/client capability change.
```

Nếu chỉ có isolated fixture mới, mở một verification task/acceptance run mới; không cần tiếp tục tăng revision tài liệu để lặp lại cùng kết luận.

## 7. Kết luận cuối

R12 chốt công việc như sau:

```text
Code/local implementation: ACCEPTED / PASS bounded
Security boundaries: ACCEPTED / PASS bounded
MCP stdio, EOF và no-orphan: ACCEPTED / PASS bounded
Isolated integration: BLOCKED
Full all-target aggregate: NOT VERIFIED
Runtime code change required now: NO
Maintenance mode: ACTIVE
```

Phần code đã được xử lý dứt điểm trong phạm vi evidence hiện có. Phần còn lại thuộc environment owner. Không tiếp tục tạo revision hoặc sửa runtime nếu không có thay đổi code, security, fixture, schema/client hoặc regression mới.
