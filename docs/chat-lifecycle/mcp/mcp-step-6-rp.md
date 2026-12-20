# Bước 6 — Báo cáo triển khai read-only tools trong chat MCP

Ngày: 2026-12-18

## Tóm tắt trạng thái trước khi cập nhật

Kế hoạch Bước 6 yêu cầu nối các implementation read-only đã có vào cùng chat session, giữ project/session binding server-side và không mở mutation hoặc execution. Trước lượt này catalog/parser đã được mở lên bảy tên tool, nhưng adapter chưa có guard tập trung cho tên tool và còn dùng request ID cố định cho mọi lần gọi. Chưa có báo cáo Bước 6 trước đó.

## Thay đổi trong lượt này

- Giữ catalog chat canonical gồm đúng bảy tool:
  `file_read`, `code_search`, `code_read`, `code_grep`, `skills_discover`, `skills_load`, `skills_discover_and_load`.
- Thêm `is_chat_read_tool` tại `src/modules/mcp/chat_session.rs` để chặn mọi tên mutation/unknown trước khi vào MCP dispatcher.
- `ChatMcp::call` tăng request ID theo session thay vì gửi ID cố định, giữ correlation cho nhiều tool call liên tiếp.
- Các call hợp lệ vẫn đi qua `server::agent_reader_request` và registry/domain handler production; không sao chép hoặc viết lại logic `code_grep`/skills.
- Parser Anthropic/OpenAI tiếp tục giữ allowlist bảy tool, call ID và arguments bounded; mutation/unknown tool bị từ chối.

## Kiểm thử

- `cargo fmt --all`: PASS.
- `cargo check --bin forgerust`: PASS.
- `cargo test --lib modules::mcp::chat_session -- --test-threads=1`: PASS về compile, không có test runtime được đăng ký trong module hiện tại.
- `cargo test --lib modules::agent_profiles::chat_tools -- --test-threads=1`: 1 passed, 0 failed, 0 ignored.
- MCP `code_search -> code_read` sau chỉnh sửa xác nhận `is_chat_read_tool` hiện hành với checksum `sha256:3ad7857c17ba99f0bcca6418d8551fa56f8627dea26007bf6fa62be7391b6547`.
- Domain dispatch được kiểm tra bằng source path: `ChatMcp::call -> agent_reader_request -> handle_request/admit_tool`.

## Trạng thái acceptance

**PARTIAL — implementation local đã hoàn tất cho catalog/adapter/parser guard.**

Chưa đánh dấu hoàn tất Bước 6 vì các evidence sau chưa chạy trong lượt này:

- disposable MariaDB/HTTP integration cho `code_grep` và ba skills tool;
- kiểm thử cross-project, stale checksum/revision, output bounds và redaction qua production fixture;
- timeline/renderer runtime evidence cho từng tool và reopen không replay;
- CLI/API parity, PTY live test, full regression và Remote CI.

Server đang chạy hiện tại không được restart tự động, nên live process chưa được xác nhận đã nạp source mới.

## Cập nhật live và danh sách kiểm tra tạm hoãn — 2026-12-19

### Tóm tắt báo cáo trước cập nhật

Báo cáo trước xác nhận catalog bảy tool, adapter và parser guard đã triển khai; kiểm tra compile và một test provider mapping đã PASS. Bước 6 còn PARTIAL do chưa có đủ disposable integration, runtime timeline/restore, CLI/API parity và PTY evidence. Full regression/Remote CI chưa được xác nhận; không dùng targeted PASS để thay thế các bằng chứng đó.

### Kết quả mới

- Owner xác nhận chạy live được toàn bộ bảy tool trong terminal chat. Đây là xác nhận sử dụng thực tế, không phải integration/PTY tự động PASS.
- Đã xác định nguyên nhân TIMELINE_CONFLICT ở lượt 122: validator timeline thiếu ba tên skills tool; event 604 của skills_discover_and_load bị từ chối trước khi ghi. Đã bổ sung ba tên tool.
- Targeted timeline tests: 3 passed, 0 failed, 0 ignored; gồm encode/decode call/result của bảy tool và giữ guard tên lạ, correlation sai, secret arguments.
- Đã thêm log đầu vào/đầu ra/lỗi tool và timeline để truy vết bằng session/request/operation ID. Log ghi qua FileService tại `.forgerust/log/forgerust-server.log`.

### Các ca cần kiểm tra khi tiếp tục nghiệm thu

Theo yêu cầu owner, tạm ghi lại các mục sau; không chạy thêm trong lượt cập nhật tài liệu này:

| Nhóm | Ca kiểm tra và tiêu chí cần đạt |
| --- | --- |
| Project isolation | Chuẩn bị project A/B; chat A không tìm/đọc code hoặc skill riêng của B; project/root override bị từ chối. |
| Skills project/global | Discovery ở A trả skill của A và global được phép, không lẫn skill riêng của B; load giữ đúng scope từ discovery. |
| Stale checksum/revision | Discover rồi thay đổi skill; load bằng evidence cũ phải báo stale rõ ràng; discovery/load lại bằng evidence mới thành công. |
| Output bounds | Kết quả grep/code/skills lớn áp đúng limit, truncation/reference contract; continuation nhận kết quả hợp lệ, không treo hoặc vượt payload. |
| Redaction | Dùng secret marker tổng hợp để xác minh kết quả/log không lộ credential, header xác thực hoặc metadata nội bộ bị cấm; không dùng secret thật trong fixture. |
| Timeline/restore | Nhiều tool call/result đúng thứ tự và correlation; progress không trùng; quit/reopen và reconnect không chạy lại provider/tool. |
| PTY/cancel | Kiểm tra renderer, ESC/Ctrl+C giữa lượt tool; lưu trạng thái đúng, không mất lịch sử hoặc để session bị kẹt. |
| CLI/API parity | Trên cùng fixture, đối chiếu semantic result qua các adapter đang bật; cùng scope và domain handler. |

Chuẩn bị fixture và MariaDB schema disposable riêng, project fixture trong `.forgerust/tmp`; không seed vào database nghiệp vụ. Chạy luồng production chat → MCP → handler → FileService/database, ghi request ID, kết quả mong đợi/thực tế và bằng chứng PASS/FAIL từng ca.

Harness chịu trách nhiệm lưu bằng chứng qua FileService; không bắt buộc cấp thêm tool ghi cho agent để nghiệm thu các tool đọc. Có thể soạn plan live để agent lần lượt dùng bảy tool, lấy timeline/log làm bằng chứng rồi tổng hợp báo cáo. Tool chỉnh sửa/thực thi thuộc phạm vi tiếp theo.

### Trạng thái

**PARTIAL về acceptance tự động; owner đã xác nhận live gọi được đủ bảy tool.** Các ca trong bảng được tạm hoãn, chưa coi là PASS. Full regression và Remote CI tiếp tục báo riêng theo kế hoạch; cập nhật này không nâng N6 lên release COMPLETE.
