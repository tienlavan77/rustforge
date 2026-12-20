# Work request hoặc chat thường

## Bổ sung Bước 8 — Agent khảo sát nền trước khi code

Trạng thái: **PLANNED — chưa triển khai**. Thiết kế bổ sung này được chốt ngày 2026-12-20, ưu tiên áp dụng khi khác với thiết kế ban đầu bên dưới. Bước 8 không mặc định yêu cầu approve từng tool hoặc từng plan/version; authorization theo policy server hiện hành.

### Luồng khảo sát và bàn giao

1. Nhận yêu cầu và kế hoạch của owner trong chat session hiện tại; xác định mục tiêu, phạm vi và điều kiện hoàn thành. Tôn trọng yêu cầu chỉ lập kế hoạch hoặc không gọi tool.
2. Trước khi sửa code, server chạy một agent khảo sát nền dựa trên prompt và kế hoạch. Agent chỉ dùng tool đọc/tìm kiếm đã cấp để xác định file, symbol, caller, dependency, API, migration và test liên quan; không sửa file, chạy mutation hoặc tự cấp quyền.
3. Agent khảo sát tạo bộ ngữ cảnh công việc có bằng chứng, phân biệt rõ kết quả quan sát với giả thuyết và phần chưa xác minh.
4. Server kiểm tra bộ ngữ cảnh và bàn giao cho agent code chính. Agent chính kiểm tra binding, phiên bản kế hoạch và checksum hiện tại trước khi dùng; đọc bổ sung hoặc khảo sát lại phần stale/thiếu rồi mới sửa code theo policy được cấp.
5. Agent chính tiếp tục làm việc trong cùng session và timeline. Kết quả khảo sát hỗ trợ triển khai, không tự mở rộng phạm vi yêu cầu hoặc thay thế các guard của tool.

### Bộ ngữ cảnh công việc

Đường dẫn dự kiến dưới root project, mọi thao tác filesystem đi qua FileService:

```text
.forgerust/context/<work-id>/
  manifest.json
  briefing.md
  evidence.jsonl
```

- `manifest.json`: schema version, work/session/project/actor/profile binding, profile version, plan version, trạng thái khảo sát, thời điểm tạo và danh sách file kèm checksum/version đã đọc. Database lưu tham chiếu tới manifest, không nhân đôi toàn bộ source.
- `briefing.md`: mục tiêu, luồng hiện tại, ràng buộc cần giữ, file dự kiến sửa, test đề xuất, câu hỏi còn mở và điểm chưa đủ bằng chứng.
- `evidence.jsonl`: tham chiếu path/symbol/range, checksum, nguồn tool call/result và trích đoạn cần thiết. Không sao chép toàn bộ repo; giới hạn dung lượng và redaction theo policy, không lưu secret.
- Work ID và đường dẫn do server tạo, không nhận đường dẫn tùy ý từ model. Chỉ công bố bundle hoàn tất sau khi ghi đủ và kiểm tra manifest; bundle dở dang không được dùng để bắt đầu sửa code.
- Không coi briefing là bằng chứng source luôn còn đúng. File thay đổi hoặc plan/profile version đổi phải được đối soát trước khi bàn giao và trước mutation.

### Điều phối, quyền và timeline

- Agent khảo sát có task/request/correlation và trạng thái riêng, gắn với work và parent session; server điều phối nội bộ để không tranh lock lượt chat hoặc tạo hai writer đồng thời.
- Agent khảo sát bị giới hạn quyền đọc của đúng project/actor/profile; không tạo quyền mutation, không tự đổi project, gateway hoặc model. Agent chính cũng dùng binding và policy server.
- Lưu trạng thái tối thiểu: `pending`, `scouting`, `context_ready`, `coding`, `cancelled`, `failed`; ghi sự kiện bắt đầu, tiến độ, bàn giao và kết thúc vào timeline. Timeline tham chiếu bundle, không nhân đôi nội dung chat user-agent đã lưu trong message file.
- Terminal hiển thị gọn: “Đang khảo sát code”, hoạt động đọc/tìm kiếm, “Đã chuẩn bị ngữ cảnh · N file liên quan · M file dự kiến sửa”, rồi trạng thái agent chính triển khai. Mở lại session vẫn xem đúng thứ tự.
- Dừng công việc phải dừng khảo sát/bàn giao liên quan và không khởi động mutation tiếp theo. Failure hoặc bundle incomplete không được báo thành context-ready.
- Restart/reconnect đối soát task và bundle bền vững theo cơ chế recovery hiện có; không tự chạy lại mutation hoặc tạo hai agent code cho cùng work.

### Kiểm thử và điều kiện nghiệm thu bổ sung

- Agent khảo sát đọc đúng prompt/plan, dùng tool chỉ đọc và không sửa disk/overlay.
- Bundle đầy đủ được bàn giao đúng work/session/project/profile/plan version; bundle partial/cross-project bị từ chối.
- File đổi checksum sau khảo sát được phát hiện; agent chính nhận ngữ cảnh cập nhật trước mutation.
- Không có hai writer cùng session; retry/reconnect không bàn giao hoặc khởi chạy coding hai lần.
- Cancel/failure trước bàn giao không gọi agent code; restart không dùng bundle incomplete.
- Message file vẫn là nguồn nội dung chat; timeline lưu hoạt động/correlation và tham chiếu ngữ cảnh, reopen không nhân đôi nội dung.
- Có integration evidence cho khảo sát → bundle → bàn giao → agent chính, bao gồm lỗi tool, stale source, project/profile guard và redaction.

Các mục “Trạng thái hiện tại” và “Thiết kế dự kiến” bên dưới là bản thiết kế ban đầu: cần đối chiếu lại với chat-MCP production path khi viết kế hoạch implementation chi tiết. Chưa dùng bản cũ làm bằng chứng đã triển khai hoặc bắt buộc approval mặc định.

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
