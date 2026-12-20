# Work request hoặc chat thường

## Trạng thái hiện tại

Mục 4 ở tầng chat lifecycle chưa được triển khai. Chat hiện chỉ nhận `MessageRequest`, gửi thẳng qua `ChatTransport` và lưu transcript. Chưa có phân loại yêu cầu công việc, kế hoạch chờ duyệt, chỉnh sửa hoặc dừng kế hoạch.

`src/modules/agent/supervisor.rs::Plan` là plan dành cho native acceptance, không dùng trực tiếp cho work plan của chat.

## Mục tiêu

- Phân biệt chat hỏi đáp thông thường với yêu cầu agent thực hiện công việc.
- Hiển thị kế hoạch trước khi thực hiện.
- Cho người dùng sửa, duyệt, tạm dừng hoặc dừng kế hoạch.
- Giữ session, project và agent profile cố định trong toàn bộ vòng đời kế hoạch.

## Thiết kế dự kiến

### 1. Phân loại intent

Các loại trạng thái:

- `Conversation`: chat thông thường.
- `WorkRequest`: yêu cầu thực hiện công việc.
- `PlanRevision`: người dùng chỉnh kế hoạch.
- `PlanApproval`: người dùng duyệt kế hoạch.
- `PlanStop`: người dùng dừng kế hoạch.

#### Dấu hiệu nhận diện work request

ForgeRust kiểm tra lệnh điều khiển trước, sau đó nhận diện các nhóm dấu hiệu sau:

- **Đọc và điều tra:** `đọc file`, `tìm code`, `kiểm tra lỗi`, `phân tích`, `xem log`, `đối chiếu`, `tìm nguyên nhân`.
- **Thiết kế và lập kế hoạch:** `lập kế hoạch`, `thiết kế`, `đề xuất cách làm`, `chuẩn bị fixture`.
- **Thay đổi code hoặc dữ liệu:** `sửa`, `thêm`, `đổi`, `cập nhật`, `refactor`, `fix`, `khắc phục`, `triển khai`.
- **Vận hành:** `build`, `cài lại CLI`, `restart`, `rebuild`, `activate`, `deactivate worker`.
- **Kiểm thử và nghiệm thu:** `chạy test`, `nghiệm thu`, `verify`, `benchmark`, `regression`, `test live`.
- **Git và phát hành:** `commit`, `push`, `merge`, `release`, `deploy`, `rollback`.
- **Yêu cầu tool hoặc file cụ thể:** `code_search`, `code_read`, `file_read`, `edit_file`, `edit_diff`, `FileService`.

Bộ nhận diện phải kết hợp từ khóa với ngữ cảnh. Ví dụ, “sửa câu trả lời” vẫn là chat thường; “sửa file `src/...`” là work request. ForgeRust chỉ tạo work request khi có dấu hiệu hành động trên project.

Phân loại chỉ tạo trạng thái đề xuất; không tự động sửa file, chạy lệnh hoặc gọi tool. Agent chỉ được soạn kế hoạch ở chế độ plan-only.

### 2. Trạng thái kế hoạch theo session

Lưu trong database/transcript:

- `intent`
- `plan_id`
- `plan_version`
- `plan_status`: `none`, `draft`, `awaiting_approval`, `approved`, `running`, `paused`, `cancelled`, `completed`, `failed`
- `plan_content`
- `approved_by`
- `approved_at`

`project_id`, `profile_id`, provider, gateway và model chỉ lấy từ session/profile database; plan không được thay đổi các giá trị này.

### 3. Chat thường

1. Nhận message.
2. Phân loại `Conversation`.
3. Gọi agent theo profile của session.
4. Lưu câu hỏi và câu trả lời như hiện tại.
5. Không tạo approval hoặc tool execution state.

### 4. Yêu cầu công việc

1. Nhận message.
2. Tạo `plan_id` và plan version 1.
3. Trả kế hoạch cho terminal.
4. Đặt session thành `awaiting_approval`.
5. Không gọi tool, sửa file, chạy test hoặc commit ở bước này.

### 5. Lệnh CLI

Dự kiến hỗ trợ:

```text
::plan show
::plan approve
::plan edit
::plan stop
::plan resume
```

- `::plan show`: hiển thị kế hoạch hiện tại.
- `::plan approve`: chuyển `awaiting_approval` sang `approved`.
- `::plan edit`: tạo plan version mới và quay lại `awaiting_approval`.
- `::plan stop`: chuyển sang `cancelled`, không chạy phần còn lại.
- `::plan resume`: tiếp tục plan đã pause nếu project active và profile enabled.

### 6. Ràng buộc an toàn

- Không nhận `project_id`, gateway, model hoặc provider từ nội dung plan.
- Không cho agent tự chuyển session, project hoặc profile.
- Kiểm tra project active và profile enabled trước khi approve và trước mỗi bước thực thi.
- Mỗi lần sửa plan phải tăng `plan_version`.
- Approval chỉ hợp lệ với đúng `session_id + plan_id + plan_version`.
- Plan cũ hoặc approval cũ bị từ chối sau khi plan được sửa.
- Dừng plan phải idempotent và không làm mất transcript.

### 7. API và response

Response cần phân biệt rõ:

- `conversation_reply`
- `plan_proposed`
- `plan_updated`
- `plan_waiting_approval`
- `plan_cancelled`
- `plan_running`

Trạng thái phải được lưu và kiểm tra server-side, không suy ra bằng cách phân tích text tự do ở các bước thực thi.

### 8. Kiểm thử bắt buộc

- Chat thường không tạo plan.
- Work request tạo plan nhưng chưa gọi tool.
- Approve đúng version mới chuyển trạng thái.
- Approve version cũ bị từ chối.
- Edit plan tạo version mới và vô hiệu approval cũ.
- Stop plan không gọi provider/tool tiếp theo.
- Project bị deactivate khi chờ duyệt thì approve bị từ chối.
- Profile bị disable khi chờ duyệt thì approve bị từ chối.
- Cross-project session không thể xem hoặc điều khiển plan.
- Restart CLI khôi phục đúng plan `awaiting_approval`.

## Acceptance

Mục 4 chỉ được đánh dấu hoàn tất khi có bằng chứng riêng cho phân loại intent, plan persistence, approval/version guard, edit/stop flow, project/profile guard và các test cross-project tương ứng.
