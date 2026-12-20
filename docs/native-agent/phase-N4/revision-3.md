# Phase N4 — Revision 3: giới hạn truy vấn project root đang chờ khóa

Nguồn: [báo cáo Revision 2](revision-2-rp.md). R2 đã có reply decoder giữ state qua cancel, receipt theo invocation, revoke trước drain và gate publication đồng bộ với cancel. Giữ nguyên các phần đó. **Chỉ xử lý nhánh native `FileService::root` đã gửi SQL nhưng MariaDB còn chờ khóa khi hết ngân sách drain.** Chưa mở N5; không đổi ACP, catalog, host approval hay cơ chế overlay.

## 1. Thử cơ chế nhỏ nhất: deadline ở phía MariaDB

- Tại `src/modules/files/service.rs`, giữ nguyên FileService, câu tra cứu project đã bind và logic chuẩn hóa root. Chỉ khi đang có context native của invocation, dùng giới hạn thời gian thi hành **theo statement** cho truy vấn tra root. Kiểm chứng trên bản MariaDB hỗ trợ thực tế xem `SET STATEMENT max_statement_time=… FOR SELECT …` có ngắt được **đúng loại lock wait** trong fixture đang có hay không. Không dùng `SET GLOBAL` hay để lại cấu hình session trên connection trong pool. Giá trị giới hạn do host quyết định, không đến từ prompt/tool args; không nội suy `project_id` hay input vào SQL.
- Giữ checkpoint trước khi gửi query và sau khi query kết thúc. Chọn ngân sách statement hữu hạn nằm trong budget của turn và chừa thời gian cho drain/cleanup; không tăng drain để làm test pass. Deadline statement là **giới hạn thời gian còn phải đợi sau cancel**, không phải lệnh hủy tức thời. Nếu đang đợi lấy connection từ pool, dừng ở giai đoạn đó nếu có thể và không gửi query sau cancel. Đường không có native context dùng SQL như cũ.
- Nghiệm thu dựa trên **kết quả cuối của statement từ DB** và xử lý connection đúng contract của driver, không dựa trên timeout ở phía Rust. Kiểm tra kết quả chính xác trên phiên bản/driver đang dùng: nếu có lỗi deadline do DB trả, phân biệt nó với lỗi SQL bất kỳ. Connection ở trạng thái không chắc chắn không được trả lại pool như connection sạch. Khi không có cancel mà query hết hạn, dùng đường lỗi tool hiện có, không giả là user cancel và không retry.
- Nếu statement deadline không ngắt được lock wait trên cấu hình hỗ trợ, hoặc không xác nhận được trạng thái connection, **giữ `Unconfirmed` và ghi lại kết quả**. Dừng ở đó thay vì thêm `KILL` theo processlist, thêm quyền DB, đổi timeout toàn cục hay thay toàn bộ DB layer. Không mở rộng sang `indexed_checksum`, truy vấn index khác hoặc công việc blocking ngoài scope này.

## 2. Giữ nguyên ngữ nghĩa cleanup

- Tại `src/modules/mcp/native_operation.rs` và `src/modules/mcp/agent_session/native.rs`, tái sử dụng receipt của R2: chỉ phát sau khi dispatcher thực sự kết thúc, hoặc khi ngăn được admission. Sau cancel, kết quả SQL không được kích hoạt thao tác file/overlay tiếp theo. Không cấp lại quyền review/commit, không chạy tool kế tiếp, không gửi continuation và không replay.
- `Cancelled`/`TimedOut` vẫn là outcome chính; chỉ báo `Closed` nếu **có receipt đúng invocation và owner đã cleanup trước deadline**, đồng thời không có lỗi framing cũ. Nếu client timeout, drop future, mất kết nối hoặc hết budget mà không biết DB đã dừng, giữ `Unconfirmed`. Receipt muộn chỉ phục vụ explicit cleanup, không sửa báo cáo đã trả. Không claim rollback.

## 3. Test hẹp theo phần vừa code

Mở rộng fixture production `native_n4_cancel_inflight_mcp_cleanup` trong `src/modules/agent/anthropic/tests/n4.rs`, hoặc tách test mới `native_n4r3_db_statement_deadline` để chạy riêng. Dùng schema disposable, quan sát đúng connection/query của fixture; processlist chỉ để quan sát, không điều khiển DB.

1. Giữ khóa `projects` và xác nhận đúng query tra root đã chờ lock **rồi mới cancel**. Giữ nguyên khóa tới khi runner trả. Nhánh PASS phải chứng minh server đã kết thúc statement khi khóa còn giữ, receipt đúng invocation và owner đã cleanup trong budget, outcome `Cancelled + Closed`. Không dùng `sleep` làm bằng chứng; kiểm chứng connection có thể dùng tiếp an toàn hoặc đã bị loại bỏ theo contract, và không còn query đang chạy trên connection tương ứng.
2. Kiểm nhánh không có xác nhận trong budget: giữ `Cancelled + Unconfirmed`, không receipt giả. Nhả lock rồi join fixture/owner theo đường explicit cleanup. Dùng cơ chế test có giới hạn thời gian riêng để cleanup được cả khi assertion không đạt. Giữ các assert không có tool kế tiếp, không continuation, review/commit bị thu hồi và disk còn nguyên.
3. Nếu xử lý thêm trường hợp query hết hạn khi chưa cancel, kiểm riêng lỗi tool và không retry. Nếu chạm đường FileService dùng chung, chỉ chạy thêm đúng một test đọc file hoặc staged approval qua đường không có native context.

```bash
# Chọn đúng lệnh theo tên test đã chỉnh/thêm; không chạy cả hai nếu cùng bao phủ một nhánh.
cargo test --lib native_n4_cancel_inflight_mcp_cleanup -- --test-threads=1
cargo test --lib native_n4r3_db_statement_deadline -- --test-threads=1
# Chỉ khi sửa đường dùng chung cần đối chiếu staged approval:
cargo test --test agent_mcp agent_staged_edits_require_host_snapshot_approval -- --test-threads=1
```

Giữ Cargo cache và incremental. Khi bàn giao, format/check (`cargo fmt --all && cargo fmt --all --check`, `git diff --check`) và dùng kết quả compile từ test mục tiêu; `cargo check --lib` nếu cần check riêng phần production. **Không chạy full suite**, không gọi API thật, không chạy Remote CI. Dùng `code_search` → `code_read` có checksum trước/sau khi sửa Rust; giữ chú thích Anh–Việt. Khi soạn hướng dẫn, index trả `FileService` nhưng không trả riêng impl method `root`; dùng báo cáo R2 cho vị trí checkpoint, không suy ra caller/callee từ related results rỗng.

**Bàn giao:** ghi bản MariaDB/driver đã kiểm, loại lock, deadline cấu hình, bằng chứng statement kết thúc khi còn khóa, và trạng thái owner/connection. Chỉ PASS cho nhánh project-root đã chứng minh; nếu không chứng minh được, nhánh đó vẫn PARTIAL. Không biến kết quả của một truy vấn thành cam kết mọi domain operation đều hủy được.
