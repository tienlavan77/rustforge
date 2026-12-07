# Sửa đăng ký `code_search` qua ForgeRust CLI

## Lỗi cần sửa

```text
cargo run -- mcp tools register-builtin --builtin code_search --yes
MCP admin command failed: MCP local builtin registration failed: registry_unavailable
```

Lệnh đã build và chạy, sau đó thoát với mã 1. Warning `find_by_slug` không liên quan. Đây là **CLI local**, không phải MCP admin HTTP; không cần token HTTP, plugin hay dependency mới. `registry_unavailable` chưa đủ để kết luận thiếu admin, sai migration hay lỗi audit. Chỉ nghiệm thu khi coder sửa code và chạy được lifecycle cùng một truy vấn MCP thật trên fixture cô lập.

## 1. Tái hiện và sửa nguyên nhân, không chỉ đổi thông báo

- Viết test gọi **binary ForgeRust thật** trên database mới tạo riêng cho test, dùng `Fixture::isolated()` và mẫu truyền cấu hình child ở `tests/mcp_cli_tools_agent_spawn.rs`. Dùng runtime/migrations hiện tại. Không dùng database lấy từ `.env` của người dùng làm test target. Tái hiện với trạng thái registry tương tự: ba skill tools đã seed và `skills_discover_preview` là `draft`.
- Trace từ `src/cli/commands/mcp.rs` → `local_register_builtin` → `mutate` trong `src/modules/mcp/persistence.rs`. Phân biệt theo từng điểm: lookup actor không có row; đọc/khóa head; insert manifest/capability; ghi revision/receipt; append audit; commit. Nếu fixture không tái hiện được lỗi của DB hiện tại, ghi rõ khác biệt và chỉ đối chiếu metadata **read-only**, không chạy các lần ghi thử vào shared DB.
- Kiểm tra sớm `src/modules/mcp/audit.rs`: `event_digest` nullable nhưng `query_scalar(...).fetch_optional()` hiện được suy ra là `String` từ kiểu `Option<String>` bên ngoài. Row cũ có `event_digest = NULL` có thể gây lỗi decode; chưa có bằng chứng đó là nguyên nhân của lần lỗi trên. Tạo test có audit row legacy để xác nhận. Nếu đúng, đọc thành `Option<Option<String>>` để phân biệt không có row với có row mang `NULL`. Sửa theo contract của `integrity::verify_on`: không chỉ `.flatten()` rồi ghi event mới nếu việc trộn legacy và chain mới làm verifier từ chối. Test xác minh audit sau mutation và sau restart; không tắt verifier, xóa audit hoặc tự ghi lại audit lịch sử để qua test.
- Nếu lỗi ở actor, trả thông báo chỉ rõ điều kiện thực tế còn thiếu. Không chọn user active đầu tiên rồi ghi audit như thể họ đã chạy lệnh. Kiểm tra lại thay đổi thử nghiệm đó trong `local_register_builtin`; giữ quy tắc actor/approval hiện có cho tới khi có thiết kế local operator được xác thực và có thể audit. Phân biệt actor DB dùng cho audit với xác thực admin qua HTTP.
- Kiểm tra các migration đã áp dụng và kiểu cột thực tế nếu bước SQL báo lỗi. Nếu cần đổi schema, thêm migration mới có test; không sửa migration đã áp dụng hoặc chèn tay row để bỏ qua lifecycle.

## 2. Nối lỗi CLI vào `AppError` chung

- Map lỗi ở biên CLI sang `crate::shared::error::AppError`. Trường hợp invalid input, conflict và lỗi nội bộ phải được phân biệt; không bọc tất cả thành `InternalServerError("… registry_unavailable")`. Giữ `McpAdminError` và mã phản hồi HTTP ổn định ở biên HTTP; không thêm một error enum riêng cho CLI.
- Lấy context an toàn **trước khi** nguồn lỗi bị rút gọn thành `Unavailable`. Với lỗi DB, giữ tên bước và loại lỗi, kèm SQLSTATE/mã vendor nếu có; ví dụ `register-builtin: ghi audit thất bại (column_decode)`. Không in SQL, bind values, `DATABASE_URL`, mật khẩu, token hoặc source. Kiểm tra stderr của subprocess thật; `RUST_LOG=error` không phải evidence nếu đường CLI chưa khởi tạo subscriber.
- Sửa `src/cli/dispatcher.rs` để lệnh local không in tiền tố `MCP admin command failed`. Test ít nhất một failure path với exit code khác 0 và stderr có bước lỗi cụ thể, không có chuỗi bí mật từ fixture.

## 3. Sửa các blocker tiếp theo trong lifecycle

1. **Register:** chỉ nhận manifest/handler compiled, tạo `code_search@1` ở `draft`; revision, receipt và audit commit nguyên tử. Chạy lại phải idempotent. `load()` hiện `LIMIT 5` nhưng chỉ reject khi `len > 5`, nên không phát hiện tràn. Đặt bound theo catalog cộng preview và đọc thêm một row để phát hiện overflow. Test cả năm manifest và trường hợp overflow. Bound này không giải thích được lỗi `register-builtin` nếu transaction thất bại trước khi `load()` được gọi.
2. **Publish và enable:** `mutate()` hiện chỉ có nhánh enable thành công cho preview; `code_search` sẽ gặp `policy_required` nếu chưa có nhánh phù hợp. Giữ trạng thái enable và quyền chạy ở từng project là hai việc khác nhau. Triển khai enable theo contract đã chọn, nhưng **không** seed global allow cho `code_search` trong `initialize` hoặc trong `Register`. Không mở HTTP visibility cho tool stdio. Giữ nguyên các guard approval của thao tác protected. `McpTransitionArgs` hiện yêu cầu `--expected-revision` và `--mutation-id`; local executor lại không dùng giá trị CLI truyền. Cho local dùng đúng các tham số đó hoặc tách contract CLI local rõ ràng và cập nhật help/test; không tài liệu hóa lệnh thiếu tham số.
3. **Expose project:** dùng `mcp project tools add` với đúng fixture project ID, không hard-code ID `10`. Chỉ project được expose mới thấy và gọi được `code_search`; server bind project từ session, không nhận `project_id` trong tool arguments. Tool chỉ gọi shared `code_search::search`, không thêm SQL, ranking hay scan riêng trong adapter.

## 4. Bằng chứng nghiệm thu

- Chạy `cargo check --all-targets` và targeted tests cho registry, lỗi CLI và stdio. Ghi command, exit code, số pass/fail/ignored; test skill hiện có không thay thế test `code_search`.
- Trên fixture cô lập: `register-builtin` → kiểm tra `draft` → `publish` → `enable` → xác nhận chưa project nào thấy tool → `project tools add` cho project A. Chụp receipt/revision và trạng thái đã lọc; xác nhận restart vẫn load được registry và audit hợp lệ.
- Tạo file Rust và symbol biết trước qua production parser/index/reconciliation path. Spawn `mcp-server` thật, gọi `initialize`, `tools/list`, `tools/call code_search`. Ghi query, limit, **số kết quả thực tế**, và một bản tóm tắt `structuredContent` gồm path, symbol, score, `matched_fields` và index version; không in raw source. Test project B và phiên không có project không thấy tool; test request chèn `project_id` bị từ chối và `limit=51` bị reject. Nếu B cũng được expose, chứng minh truy vấn ở B không trả symbol chỉ có ở A.
- Không có permission để ghi shared DB thì giữ trạng thái **chưa đăng ký trên DB hiện tại**. Kết quả fixture không phải bằng chứng deploy, full all-targets PASS, remote CI hay production SLO.
