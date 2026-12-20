# Chat lifecycle — công việc cần triển khai

Tài liệu này chia công việc từ chat text ổn định đến quy trình làm việc code có kiểm soát.

## 1. Ổn định chat nền

- Chat nhiều lượt.
- Giữ lịch sử trong phiên.
- Không tools, không project context.
- Lỗi một lượt không làm mất phiên.

## 2. Quản lý session

- Tạo `session_id`.
- Lưu lịch sử vào database.
- Thoát rồi vào lại vẫn tiếp tục được phiên cũ.
- Có lệnh liệt kê, mở và đóng session.

## 3. Chọn project và profile

- Gắn session với `project_id`.
- Kiểm tra project active.
- Đọc profile từ database.
- Không cho agent tự đổi project, gateway hoặc model.

### Phần 3 còn thiếu cần hoàn tất

- Bổ sung kiểm tra project active nhất quán cho mọi lifecycle endpoint: `list`, `history/open`, `close/reopen` và `delete`, không chỉ `create` và gửi message.
- Quyết định và triển khai cơ chế pin cấu hình profile theo session:
  - lưu snapshot hoặc `profile_version` của provider, gateway và model khi tạo session; hoặc
  - quy định rõ session luôn dùng cấu hình profile hiện hành và ghi nhận thay đổi phiên bản.
- Chặn mọi yêu cầu thay đổi `project_id`, profile, provider, gateway hoặc model từ message/request của agent; các giá trị này chỉ lấy từ session và database.
- Thêm test project isolation cho mọi lifecycle endpoint, gồm project đúng, project khác, project không tồn tại và project bị deactivate giữa hai lượt.
- Thêm test profile isolation, gồm profile disabled, profile bị cập nhật gateway/model sau khi session tạo và request cố gửi trường cấu hình trái phép.
- Ghi nhận acceptance riêng cho:
  - session-project binding;
  - active-project guard;
  - database profile resolution;
  - gateway/model immutability;
  - cross-project và cross-profile rejection.

## 4. Nhận diện yêu cầu công việc

- Phân biệt chat thường và yêu cầu làm việc.
- Hiển thị kế hoạch trước khi thực hiện.
- Cho người dùng sửa hoặc dừng kế hoạch.

## 5. Đọc code

- Thêm `file_read`.
- Thêm `code_search`.
- Thêm `code_read`.
- Bắt buộc đọc qua FileService và giữ project boundary.

## 6. Phân tích trước khi sửa

- Agent nêu file, hàm và lý do sửa.
- Kiểm tra checksum và index version.
- Không sửa khi chưa có kế hoạch rõ.

## 7. Workspace chỉnh sửa

- `edit_begin`.
- `edit_file` hoặc `apply_patch`.
- `edit_diff`.
- Giữ mọi thay đổi trong overlay trước khi ghi thật.

## 8. Approval thủ công

- Hiển thị diff.
- Người dùng xác nhận.
- Có thể hủy hoặc discard.
- Agent không tự commit thay đổi.

## 9. Ghi code qua FileService

- Commit workspace transaction.
- Kiểm tra checksum trước và sau.
- Enqueue index hoặc re-index.
- Không ghi vượt root project.

## 10. Chạy kiểm tra

- Agent đề xuất lệnh test.
- Người dùng duyệt từng lệnh.
- Thu kết quả terminal bounded.
- Phân biệt pass, fail, timeout và chưa chạy.

## 11. Sửa theo kết quả test

- Đọc lỗi.
- Đề xuất patch mới.
- Hiển thị diff lần nữa.
- Lặp chu kỳ đọc → sửa → test có kiểm soát.

## 12. Theo dõi công việc dài

- Tạo `task_id` và trạng thái task.
- Hiển thị tiến độ.
- Hỗ trợ pause, resume và cancel.
- Không mất trạng thái khi terminal đóng.

## 13. Audit và an toàn

- Lưu actor, project, session, file, checksum và approval.
- Không ghi API key, JWT hoặc secret vào log.
- Chặn cross-project access.
- Giới hạn số file, kích thước diff và số lệnh.

## 14. CLI hoàn chỉnh

- `forgerust chat`
- `forgerust session list/open/close`
- `forgerust task status/cancel`
- `forgerust edit diff/approve/discard`
- `forgerust test run`

## 15. Nghiệm thu thực tế

- Chat liên tục.
- Mở lại session.
- Đọc file.
- Tìm symbol.
- Sửa một file.
- Duyệt diff.
- Chạy test.
- Xác nhận project khác không bị truy cập.

## Thứ tự triển khai

```text
chat ổn định
→ session lưu được
→ đọc code
→ phân tích
→ overlay chỉnh sửa
→ approval
→ commit FileService
→ chạy test
→ task dài
→ CLI hoàn chỉnh
```

Mỗi bước phải được nghiệm thu trước khi mở bước tiếp theo để giữ phạm vi lỗi nhỏ và duy trì quyền kiểm soát công việc.
