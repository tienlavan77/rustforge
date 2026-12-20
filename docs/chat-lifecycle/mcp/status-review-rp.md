# Rà soát tiến độ chat–MCP và phần còn lại

Ngày: 2026-12-20. Trạng thái tổng thể: **PARTIAL**.

Đây là báo cáo tổng hợp đầu tiên tại file này. Nội dung dựa trên báo cáo từng bước và evidence đã ghi trong phiên làm việc; không có test hoặc provider call mới trong lượt ghi báo cáo.

## Tóm tắt trạng thái trước cập nhật

Đã đối chiếu `mcp-step-1-rp.md` đến `mcp-step-7-rp.md`, `execution-tools-rp.md`, `mcp-todo-list.md` và `tool-progress-spinner-plan.md`. Binding/schema đã có targeted evidence; chat, tool call/result, timeline restore, overlay và guarded commit có implementation cùng evidence local/live giới hạn. Các gate integration, recovery, isolation và regression vẫn chưa đầy đủ. Một số tài liệu còn mô tả trạng thái cũ, cần được đối chiếu lại trước khi dùng làm kế hoạch triển khai.

## Phần đã triển khai

- Chat liên tục qua profile Anthropic/OpenAI, session và lịch sử hội thoại bền vững.
- Catalog tool đọc/tìm code/skills, staged edit, review/commit và execution Cargo/Git đã nối vào chat–MCP; mức nghiệm thu chi tiết theo báo cáo từng bước.
- Timeline lưu tool call/result theo correlation; quit/reopen đã có xác nhận sử dụng thực tế của owner.
- CLI có SSE và polling fallback, ESC/Ctrl+C và hiển thị tiến độ.
- Renderer compact bỏ tiền tố `forgerust.`, giữ tool call cùng summary; đã sửa nhánh polling xử lý correlation hai lần.
- Đã thêm khoảng cách giữa tool block và sửa việc xóa activity trước khi render spinner.
- Lượt kiểm tra renderer gần nhất được ghi trong phiên: **5 passed / 0 failed / 0 ignored**; format PASS. Đây không phải full regression hoặc PTY acceptance.
- CLI đã build và cài lại thành công sau lần linker thất bại; không suy ra nguyên nhân linker đã được chứng minh chỉ từ việc build lại thành công.

## Các hạng mục còn lại

| Hạng mục | Hiện trạng và điều kiện đóng |
| --- | --- |
| Auto-resume sau restart | Đã nối continuation/startup recovery nhưng disposable `session_database_flow` còn FAIL với `SESSION_BUSY`. Cần sửa đường giữ advisory lock và chạy crash/restart evidence, chứng minh không dispatch lại tool/mutation đã hoàn tất. |
| SSE/reconnect | CLI đã nối SSE và polling fallback. Còn evidence hai client, cursor/dedupe, gap, disconnect/reconnect, slow subscriber và PTY; chỉ subscribe/reopen không làm phát sinh execution mới. |
| Isolation | Còn matrix cross-session/cross-project/actor/profile, gồm overlay A không bị B đọc/sửa và request bị từ chối không thay đổi disk/overlay. |
| Cancel/cleanup | Cần chứng minh cancel process tree của Cargo/Git, process con đã dừng, timeout/receipt/cleanup đúng thực tế; tách cancellation khỏi disconnect và không báo Closed khi chưa có termination proof. |
| N6 Ca A | Có evidence `file_read(README.md)` call/result; thiếu summary ngay sau đọc trước khi sang Ca B trong attempt đã đối chiếu. Giữ PARTIAL, không gọi là BLOCKED hoàn toàn. |
| N6 Ca B | Đã có PASS offline fixture cho overlay/review/commit/delete, receipt/checksum/readback và `post_processing_pending=false`. Không dùng kết quả này thay live acceptance hoặc toàn bộ mutation/isolation matrix. |
| N6 Ca C | Chưa có đủ cargo invocation/cancel/cleanup evidence trong cùng chat–MCP flow. C-SSE và C-RPC phải được ghi nhận riêng theo gate hiện hành. |
| Regression/CI | Full all-targets trước đó INCONCLUSIVE/TIMEOUT; chưa có PASS toàn bộ hoặc Remote CI mới cho source hiện tại. Targeted PASS không thay thế các gate này. |
| Đồng bộ tài liệu | Một số plan/report vẫn ghi PLANNED hoặc thiếu cập nhật cho code đã có; cần bổ sung trạng thái hiện hành mà giữ lịch sử, không biến mục chưa test thành PASS. |

## Thứ tự đề xuất tiếp tục

1. Sửa và kiểm chứng auto-resume/`SESSION_BUSY` bằng fixture disposable.
2. Chạy matrix SSE/cursor/reconnect và isolation qua production chat–MCP.
3. Chạy cancel/process-tree/cleanup, bổ sung evidence N6 A/B/C-SSE/C-RPC.
4. Chạy regression phù hợp, ghi kết quả CI riêng và đồng bộ báo cáo từng bước.

Đây là thứ tự đề xuất, chưa phải yêu cầu tự khởi động server, chạy provider hoặc thực hiện test mới trong lượt ghi báo cáo này. Bước 7 và N6 giữ **PARTIAL** cho tới khi đủ evidence bắt buộc; không cần thêm tool mới chỉ để thu bằng chứng mà harness có thể đọc từ timeline/log/receipt hiện có.

## Nguồn đối chiếu

- [Bước 3](mcp-step-3-rp.md): live file-read, agent switching, quit/reopen và cancel; crash/two-client còn deferred.
- [Bước 4](mcp-step-4-rp.md): SSE server/CLI và các gate integration/live còn thiếu.
- [Bước 5](mcp-step-5-rp.md), [Bước 6](mcp-step-6-rp.md): read tools và matrix scope/stale/output/redaction/PTY.
- [Bước 7](mcp-step-7-rp.md): guarded commit evidence và các gate deferred.
- [Execution tools](execution-tools-rp.md): Cargo/Git, continuation và lỗi integration auto-resume.
- [Prompt nghiệm thu N6](n6-offline-acceptance-prompt.md): kịch bản chạy qua chat–MCP.
