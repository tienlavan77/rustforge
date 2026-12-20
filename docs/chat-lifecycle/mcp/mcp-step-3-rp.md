# MCP bước 3 — File read continuation trong chat session

Ngày: 2026-12-17.

## Tóm tắt report trước

Bước 2 đã có canonical timeline, FileService persistence, checksum/recovery, legacy projection và timeline API/CLI renderer. Các giới hạn trước đó là chưa có production tool continuation, chưa có interleaving assistant/tool/assistant, chưa có MariaDB/provider fixture chứng minh tool call và chưa có quit/reopen evidence cho zero replay.

## Đã triển khai

- Thêm ChatTransport.round cho Anthropic Messages và OpenAI Responses, giữ provider wire format riêng, không thêm gateway timeout/retry.
- Thêm parser typed cho text/tool call, chỉ chấp nhận file_read, giới hạn block/call/argument và kiểm tra completion protocol.
- Thêm continuation mapping đúng tool_use_id của Anthropic và call_id/function_call_output của OpenAI.
- Thêm ChatMcp dùng registry/admission/dispatcher MCP production trong process; catalog được thu hẹp lại sau initialize và chỉ còn file_read.
- Tích hợp ChatSessionService::tool_turn: kiểm tra owner/project active/profile version trước mỗi round và trước/sau dispatch; persist ToolCall trước FileService read và ToolResult sau read; đọc bắt buộc qua FileService; giới hạn 8 continuation rounds, 16 calls/turn, 8 MiB history, 1 MiB result; không fallback InvokeRuntime cũ; lưu assistant intermediate/final và tool events vào canonical timeline.
- CLI chọn timeline dựa trên timeline_available từ history mới nhất, nên lượt tool đầu tiên cũng hiển thị đúng; reopen chỉ đọc timeline.
- Thêm API progress/cancel theo project_id, session và request ID. Cancellation chỉ đánh dấu lượt hiện tại; session vẫn mở. Kết quả tool bị ngắt ghi unconfirmed/failed, không giả thành completed.
- Progress không trả file body hoặc provider payload.

## Validation

| Lệnh | Kết quả |
| --- | --- |
| cargo fmt --all --check | PASS sau khi format |
| CARGO_BUILD_JOBS=1 cargo check --all-targets | PASS; chỉ còn warnings dead-code/import hiện hữu |
| cargo test --lib modules::agent_profiles::chat_tools -- --test-threads=1 | PASS — 1 passed |
| cargo test --lib modules::chat_sessions::timeline -- --test-threads=1 | PASS — 2 passed |
| cargo test --test chat_sessions_cli --no-fail-fast | PASS — 3 passed |
| cargo test --test chat_sessions_api --no-fail-fast -- --ignored --test-threads=1 | PASS — 2 passed |
| FORGERUST_CHAT_TEST_USE_CONTROL_PLANE=1 cargo test --lib session_database_flow -- --ignored --test-threads=1 | PASS — 1 passed |

MariaDB integration dùng schema disposable forgerust_mcp_test_chat_*, project root trong .forgerust/tmp, FileService fixture và loopback provider fixture. Evidence xác nhận request đầu trả file_read, request tiếp theo nhận function_call_output, final text hoàn tất, timeline có call/result, retry cùng request ID không gọi provider lần hai và history restore không gọi provider/tool.

Một lần chạy integration không có FORGERUST_CHAT_TEST_USE_CONTROL_PLANE=1 bị NotPresent; đó là thiếu cấu hình fixture, không phải lỗi production. Chạy lại với biến bắt buộc đã PASS.

## Chưa đóng acceptance

- Chưa có live Anthropic provider continuation; Anthropic wire mapping mới có unit evidence.
- Chưa có PTY/live server evidence hiển thị tool.started/tool.finished theo thời gian thực; CLI hiện render timeline sau khi lượt hoàn thành.
- Chưa có integration test thực thi API progress/cancel trong lúc provider/file read đang treo.
- Chưa có crash/failure matrix đầy đủ cho cancellation ở mọi điểm và two-client reconnect.
- Chưa chạy full test suite hoặc remote CI.

## Trạng thái

**PARTIAL** — production path cho file_read continuation, scope, timeline ordering, disposable MariaDB/provider fixture và zero-replay restore đã được code và kiểm chứng. Live Anthropic, live progress/cancel, full regression và remote CI còn cần evidence riêng; không đánh dấu Bước 3 hoàn tất từ targeted validation.

## Cập nhật — chọn agent trong terminal (2026-12-17)

Tóm tắt trạng thái trước cập nhật: continuation file_read và timeline có targeted evidence; Bước 3 vẫn PARTIAL với live Anthropic/progress/cancel và failure matrix chưa nghiệm thu. CLI trước cập nhật chưa có ::agent dù đã được đề cập trong hướng dẫn.

- Đã thêm ::agent hoặc ::agent list: gọi API Admin hiện có, phân trang profile, hiển thị ID/tên/provider/model/enabled và dấu * ở profile hiện tại; không hiển thị secret.
- Đã thêm ::agent use <id>: kiểm tra ID dương, profile enabled, tạo session mới với profile được chọn; giữ nguyên session cũ. Không chuyển nội dung lệnh cho provider.
- Request chưa rõ kết quả chặn đổi agent, vẫn cho xem danh sách.
- Subprocess test agent_selection_inside_chat xác nhận list/use/invalid ID và hai session tồn tại độc lập.
- cargo test --test chat_sessions_cli --no-fail-fast: PASS, 4 passed, 0 failed, 0 ignored.
- cargo fmt --all --check: PASS. cargo check --all-targets: PASS (warnings hiện hữu).
- cargo build --bin forgerust: PASS. Cài lại CLI bằng install-bin --force; không chủ động restart server.
- Trạng thái acceptance Bước 3 giữ PARTIAL; cập nhật này bổ sung cách chọn profile để kiểm thử từng provider.

## Xác nhận nghiệm thu CLI thực tế từ owner — 2026-12-17

Tóm tắt trước cập nhật: report đang PARTIAL; tool continuation, timeline và agent selection đã code, có targeted unit/API/CLI và disposable MariaDB fixture PASS. Chưa có xác nhận live Anthropic; live progress/cancel và crash/reconnect matrix còn thiếu. Không có full-suite hoặc remote CI evidence.

Owner xác nhận trực tiếp trong phiên trao đổi:
> ::agent đã hoạt động, chuyển sang anthropic chat gọi được tool, quit và quay trở vào vẫn load đúng timeline.

Kết quả nghiệm thu thủ công do owner cung cấp:
- Chọn agent trong terminal: PASS.
- Chat qua profile Anthropic và gọi tool: PASS theo xác nhận owner.
- Quit rồi mở lại hiển thị đúng timeline: PASS theo xác nhận owner.
- Trước đó owner cũng cung cấp output profile Codex/OpenAI đọc README.md và trả lời thành công.

Phạm vi evidence: đây là xác nhận thao tác CLI thực tế của owner, không phải automated test run mới. Không có request/session ID, model ID hay số đếm provider/tool từ lần live này; không suy ra zero replay từ hiển thị đúng timeline. Evidence zero replay vẫn thuộc fixture đã ghi ở trên.

Cập nhật acceptance: luồng sử dụng chính chọn agent → chat → file_read → trả lời → quit/reopen đã được owner kiểm tra trên Codex/OpenAI và Anthropic. Đóng gap thiếu live Anthropic confirmation. Bước 3 tổng thể vẫn PARTIAL: progress trực tiếp, Ctrl+C/Stop nối từ CLI đến cancel API, integration progress/cancel, crash/cancel và two-client reconnect còn cần hoàn thiện/kiểm chứng.

## Cập nhật — ESC/Ctrl+C dừng lượt chat (2026-12-17)

Tóm tắt trước cập nhật: smoke CLI Anthropic/file_read/quit-reopen đã PASS theo xác nhận owner; Bước 3 còn thiếu cơ chế dừng trực tiếp từ terminal và evidence integration tương ứng.

- CLI đã bắt cả phím ESC và Ctrl+C trong lúc chờ POST message.
- Hai phím dùng cùng cancel API theo đúng project/session/request_id; không gửi lại message hoặc provider request.
- Client giữ request gốc đến khi nhận trạng thái cuối, khôi phục raw mode trước khi quay về composer.
- Server đã có cancel control scoped theo owner/project/session/request; session không bị đóng.
- cargo test --test chat_sessions_cli --no-fail-fast: PASS — 4 passed, 0 failed, 0 ignored.
- cargo build --bin forgerust: PASS; cài binary mới vào ~/.local/bin/forgerust.
- Chưa có PTY test thật cho ESC/Ctrl+C với provider treo và chưa có live integration đo trạng thái CANCELLED/UNCONFIRMED; phần này vẫn PARTIAL.
 Full regression/remote CI chưa chạy; không coi đây là kết quả thất bại của smoke CLI.

## Tạm nghiệm thu và hoãn phần còn lại

- ESC/Ctrl+C đã được nghiệm thu thực tế: request bị hủy, session vẫn mở, prompt quay lại và timeline lưu trạng thái `CANCELLED`.
- Tạm thời giữ Bước 3 ở trạng thái **PARTIAL**.
- Crash/reconnect hai client và full regression được để lại, chỉ thực hiện khi có phiên làm việc thực tế cần các tình huống đó. Khi có evidence thực tế, sẽ cập nhật riêng kết quả PASS/FAIL và điều chỉnh acceptance.
- Không dùng việc chưa chạy các bài kiểm tra hoãn này để phủ nhận smoke test ESC đã PASS; cũng không đánh dấu hoàn tất Bước 3 trước khi có evidence tương ứng.


