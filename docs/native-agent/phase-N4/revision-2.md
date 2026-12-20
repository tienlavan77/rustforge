# Phase N4 — Revision 2: xác nhận kết thúc tool operation khi hủy

Nguồn: [báo cáo N4 Revision 1](revision-1-rp.md). Runtime nhiều request, quota, ordering, cancel HTTP/output và staged approval đã PASS local; 13 test N4 và 2 regression N3 đã pass trên source của báo cáo. **Chỉ gate xác nhận domain operation đã dừng sau khi quá hạn drain còn PARTIAL.** Không viết lại runtime và không chạy lại các test cũ chỉ để lấy số mới.

## 1. Tách quyền của phiên khỏi trạng thái operation

- `Cancelled` / `TimedOut` là outcome của turn; không dùng nó làm bằng chứng DB/FileService đã dừng. Giữ nguyên primary outcome khi cleanup thất bại.
- Khi hủy hoặc host drop, khóa admission và thu hồi quyền stage/review/commit ngay bằng boundary hiện có. Không chờ drain mới thu hồi quyền sửa. Tách việc thu hồi authority khỏi việc đóng transport nếu cần giữ đường nhận completion. Không chạy call sau trong batch, không gửi continuation và không replay.
- Chỉ kết luận `Closed` nếu vừa xác nhận operation đã kết thúc (hoặc không được admit), vừa xác nhận owner cleanup. Nếu quá hạn, lỗi framing hoặc không có chứng cứ đúng operation, giữ `Unconfirmed`. `close()` idempotent, TCP EOF, abort task, drop future và revoke overlay không phải chứng cứ operation đã dừng. Không claim rollback.

## 2. Các lát code, theo thứ tự

1. **Sửa đường drain trước, không đụng DB.** Trong `src/modules/mcp/agent_session/native.rs`, `rpc()` lưu `pending_reply` trước khi gửi; `read_reply()` đọc từng byte nhưng giữ phần frame đã đọc trong `Vec` cục bộ. Nếu future bị hủy giữa frame, `close()` bắt đầu đọc lại từ giữa dòng. Chuyển partial frame sang state của connection hoặc dùng bounded decoder có state tương đương. Giữ byte cap trước khi tích lũy và chỉ xóa pending sau frame hợp lệ đúng JSON-RPC ID. Nếu lần ghi request có thể bị cắt, không gửi lại bytes; chỉ kết luận not-admitted nếu server xác nhận được. Thêm test `native_n4r2_partial_reply_drain` với barrier sau prefix, trước phần còn lại; kiểm cả reply sai ID không cho `Closed`.
2. **Gắn cancellation và receipt cho đúng invocation native.** Dùng side channel nội bộ do host/bound endpoint sở hữu (không thêm field model có thể điều khiển). Ràng buộc với session/connection và RPC ID; tại một thời điểm chỉ một operation in-flight. Đăng ký trước khi gọi dispatcher production. Sau khi domain đã quiescent, phát receipt phân biệt `not admitted`, `returned`, hoặc `cooperatively stopped`; receipt không có nghĩa rollback. Có thể đến sau khi mất đường reply, nhưng caller chỉ dùng receipt tương ứng trong ngân sách cleanup hiện có. Nếu timeout, giữ owner/handle nào còn quản lý được cho explicit cleanup; không spawn waiter vô chủ và không reset `Unconfirmed` của báo cáo đã trả. Không tạo dispatcher hoặc catalog thứ hai.
3. **Nối stop vào một đường production nhỏ trước.** Bắt đầu với `file_read` qua FileService/project lookup, rồi thử `write_file` qua EditWorkspace. Truyền context nội bộ qua admission, kiểm tra ở checkpoint trước khi bắt đầu I/O tiếp theo và trước publication vào overlay **bên trong boundary hiện có**, đồng bộ với revoke để tránh check-then-mutate. Nếu mutation đã bắt đầu, phải join đến khi kết thúc hoặc trả `Unconfirmed`; không báo đã dừng chỉ vì kết quả sẽ bị bỏ. Không đưa `edit_commit` vào catalog, không thay đổi host approval, không đổi ACP. Giữ đường không có context native hoạt động như trước nếu cần chạm interface dùng chung.
4. **Chỉ xác nhận điều đã chứng minh ở DB.** Với fixture khóa bảng `projects`, giữ barrier xác nhận query thực sự đang chờ. Nếu chỉ cancel được ở checkpoint sau khi query trả, test phải giữ `Unconfirmed` khi lock kéo dài quá hạn. Nếu bổ sung cơ chế dừng DB, giới hạn nó ở operation/connection thuộc phiên; phải kiểm chứng query đã biến mất và connection được hoàn trả hoặc đóng an toàn trước khi phát receipt. Không dùng kill theo processlist, không dừng DB, không mở rộng quyền DB của app. Nếu chưa có cơ chế và evidence, giữ gate PARTIAL, ghi rõ đường nào chưa được hỗ trợ; không tăng timeout để che khoảng trống.

## 3. Test hẹp, chạy theo phần vừa code

| Vừa sửa | Chạy |
| --- | --- |
| Decoder/partial frame | `cargo test --lib native_n4r2_partial_reply_drain` |
| Drain/owner hoặc cancellation query | `cargo test --lib native_n4_cancel_inflight_mcp_cleanup -- --test-threads=1` (mở rộng fixture hiện có nếu cần) |
| Revoke và publication vào overlay | `cargo test --lib native_n4r2_cancel_before_overlay_publish -- --test-threads=1` (test mới qua production dispatcher, dùng barrier trước publication) |

Fixture chỉ dùng disposable schema/project. Assert không có call sau, không continuation, host review/commit bị thu hồi và disk không đổi; nhả lock rồi join controller/server trong nhánh quá hạn. Không dùng `sleep` để suy operation đã bắt đầu hay kết thúc. Nếu chạm boundary dùng chung, chỉ thêm đúng test hồi quy bao phủ nhánh đã đổi. Lúc bàn giao dùng lại kết quả trên source cuối nếu còn hợp lệ, chạy `cargo fmt --all && cargo fmt --all --check`, `git diff --check` và compile check cho target bị ảnh hưởng. Giữ build cache; **không chạy full suite**, không `cargo clean`, không gọi API thật hay Remote CI trong revision này.

## 4. Tiêu chí báo cáo

Ghi riêng: operation đã admit hay chưa, bằng chứng đã trả/dừng, owner/overlay cleanup và primary outcome. Chỉ đóng gate cho các đường production có evidence bắt đầu → cancel → quiescent trước khi báo `Closed`; bất kỳ đường còn không quan sát được sau deadline vẫn là **PARTIAL**. Không mở scope sang N5 CLI. Giữ comment file/hàm Anh–Việt và dùng `code_search` → `code_read` với checksum trước/sau khi sửa Rust. Khi soạn hướng dẫn này, method `rpc`/`close` được đọc bằng `file_read` trên file đã đối chiếu checksum vì kết quả index trả struct, không trả các method đó.
