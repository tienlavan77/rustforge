# Prompt nghiệm thu offline N6 — A/B/C qua chat-MCP

Đây là bài nghiệm thu offline qua **chat-MCP production path**. Chỉ dùng các tool có trong MCP catalog của phiên hiện tại. Không dùng shell, không dùng tool ngoài catalog, không gửi credential/project/root override trong arguments. Chỉ thao tác trên fixture dưới `.forgerust/tmp`; không sửa file source thật, không commit Git hoặc push Git.

## Quy tắc đối chiếu evidence

Trước khi bắt đầu, báo `session_id` và project đang được session bind. ForgeRust tự ghi
`request_id`, `turn_sequence`, tool event và kết quả vào timeline/log; không tự tạo hoặc
ghi đè log. Với mỗi ca, đọc và đối chiếu:

- `request_id`, `turn_sequence`, `tool_call_id` và `invocation_id` nếu có từ timeline/log;
- tool/action và input tóm tắt;
- kết quả tool bounded đã được hệ thống lưu;
- event timeline theo đúng thứ tự;
- trạng thái `PASS`, `FAIL`, `BLOCKED`, `NOT RUN` hoặc `UNCONFIRMED` dựa trên evidence đọc được.

Không được suy đoán PASS từ spinner hoặc câu trả lời cuối. Sau mỗi ca, đọc timeline và log server; ghi rõ bằng chứng nào thực tế quan sát được và chỉ ra `request_id` tương ứng.

## Ca A — tool call, tool result và câu trả lời cuối

1. Dùng `file_read` đọc `README.md`.
2. Tóm tắt ngắn nội dung sau khi nhận `tool_result`.
3. Xác nhận timeline có đủ thứ tự:
   `user_message → tool_call(file_read) → tool_result → assistant_text`.
4. Xác nhận không có tool ngoài catalog và không có provider/tool request lặp do restore.

Báo `request_id`, `tool_call_id`, path, kết quả đọc và PASS/FAIL.

## Ca B — overlay, review, receipt và cleanup

1. Gọi `edit_begin`.
2. Tạo fixture `tmp/n6-offline-overlay.txt` bằng tool chỉnh sửa được cấp, nội dung đúng:
   `N6_OFFLINE_OVERLAY_V1`.
3. Gọi `edit_status` và `edit_diff`; xác nhận thay đổi chỉ nằm trong overlay.
4. Gọi `edit_review`; ghi `workspace_id`, generation và fingerprint.
5. Nếu catalog có `edit_commit`, commit bằng đúng generation/fingerprint. Nếu không có, ghi `BLOCKED` và dừng phần commit, không giả định kết quả.
6. Nếu commit thành công, ghi receipt, path, checksum trước/sau và `post_processing_pending`; dùng `file_read` xác nhận nội dung disk.
7. Tạo workspace mới, xóa fixture bằng tool chỉnh sửa và commit xóa nếu được phép; dùng `file_read` xác nhận file không còn.
8. Dọn mọi overlay còn active bằng `edit_discard`.

Báo rõ phần nào là overlay-only, phần nào đã ghi disk, receipt/checksum và PASS/BLOCKED/FAIL. Không dùng fixture này để sửa file source.

## Ca C — cancel, disconnect và cleanup

1. Chạy một tác vụ `cargo` hợp lệ có thể kéo dài đủ để hủy, ví dụ test targeted của project; không chạy lệnh shell tùy ý.
2. Trong lúc invocation đang chạy, nhấn ESC hoặc Ctrl+C một lần.
3. Ghi `invocation_id`, trạng thái cuối (`cancelled`, `failed` hoặc `unconfirmed`), exit evidence, cleanup task/process và workspace.
4. Không retry tự động. Nếu reconnect hoặc gửi tiếp tục, chỉ xác nhận timeline tiếp tục từ cursor mà không tạo lại tool call cũ.
5. Xác nhận không có request/tool mới phát sinh sau cancel ngoài thao tác tiếp tục do người dùng yêu cầu.

Báo PASS chỉ khi có exit/cleanup evidence. Nếu process đã dừng nhưng chưa có bằng chứng kết thúc đầy đủ, ghi `UNCONFIRMED`.

## Kết luận bắt buộc

Cuối báo cáo, lập bảng:

| Ca | Request/tool evidence | Timeline evidence | Cleanup/receipt | Kết quả |
|---|---|---|---|---|
| A | ... | ... | ... | PASS/FAIL |
| B | ... | ... | ... | PASS/BLOCKED/FAIL |
| C | ... | ... | ... | PASS/UNCONFIRMED/FAIL |

Không nâng Bước 10 lên COMPLETED nếu thiếu live A/B/C-SSE/C-RPC hoặc nếu chỉ có fixture/local evidence. Phân biệt rõ `offline fixture`, `local integration` và `live provider`.
