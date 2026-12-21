# Usage và thời gian phản hồi trong chat

## Trạng thái trước triển khai

Chưa có báo cáo riêng cho hạng mục này. CLI chỉ hiển thị thời gian đợi local và `usage: unavailable`; ChatTurnAgent chưa lưu usage, continuation không có bộ đếm để khôi phục. Các thay đổi session selection và builtin web search đang có sẵn trong working tree, không được tính là thay đổi mới của hạng mục usage.

## Implementation — 2026-12-20

- Thêm ChatUsage và ChatRoundUsage: input/output, cache read/write, tổng latency provider, thời gian lượt, số round và chi tiết từng response round. Field mới optional/default, transcript cũ không bị bắt buộc có metrics.
- Usage được lấy từ response JSON thật của tool-chat provider. OpenAI Responses đọc `input_tokens_details.cached_tokens`, hỗ trợ alias `prompt_tokens_details.cached_tokens` của gateway. Anthropic đọc cache_read_input_tokens và cache_creation_input_tokens. Không suy ra OpenAI cache-write từ input, không dùng token estimate của context budget thay usage thật.
- Chuẩn hóa input tổng: Anthropic cộng input chưa cache + cache read + cache creation; OpenAI input đã gồm cached tokens nên không cộng cache lần hai. Cache là breakdown của tổng input, không được cộng vào input lần nữa khi tính tổng. Field thiếu giữ None/unavailable; số 0 tường minh vẫn là 0.
- Mỗi response round ghi counters và latency riêng, dedupe theo số round trong một request. Tổng chỉ cộng số liệu quan sát được. Lượt lỗi hoặc thiếu counters được đánh dấu partial/incomplete, không tạo token usage cho request không nhận được response.
- Timing dùng Instant: provider_latency_ms là tổng thời gian các request đã nhận response; turn_elapsed_ms gồm cả tool work trong lượt. Không lấy thời gian wall clock do provider tự khai báo. Resume cộng thời gian thực thi các đoạn đã lưu, không tính downtime server như thời gian provider chạy.
- Continuation envelopes dispatching/response_received/tool checkpoint/ready/completed lưu snapshot usage; resume lấy tổng đã lưu và số round tiếp theo, không cộng lại response đã hạch toán. Final-text recovery dùng metrics của envelope thay vì bộ đếm rỗng.
- JSONL lưu usage ở cấp turn để giữ được cả lượt failed/cancelled không có agent response; phản hồi agent có optional usage để tương thích contract agent metadata. Database không có schema/migration mới cho usage.
- CLI footer hiển thị time, input/output, cache read/write, rounds, partial. Phần thiếu hiện unavailable. Reopen legacy và timeline lấy số liệu đã lưu; không đo lại thời gian lượt cũ bằng thời gian mở terminal.
- Không thêm event tool hoặc tên tool mới; timeline validator giữ nguyên. Không tự gọi provider trả phí hoặc restart server để kiểm tra.

## Kiểm chứng

Kiểm thử targeted gồm normalization của hai provider, explicit zero/missing fields, dedupe round và serialize/deserialize trước resume; legacy JSONL không usage; continuation compatibility; loopback OpenAI provider hai round qua MCP/MariaDB disposable và lượt lỗi sau khi có usage; mở lại failed turn vẫn giữ số liệu. Kết quả thực thi và build được bổ sung sau khi các lệnh hoàn tất.

## Giới hạn

- Chưa có live provider evidence hoặc Remote CI riêng; gateway có thể không trả usage/cache counters.
- Usage đã quan sát không phải hóa đơn: chưa tính phí builtin search, giá model, reasoning breakdown hoặc tiền tệ.
- Không tạo request provider, account hoặc API key phụ. Không làm thay đổi cache policy của provider chỉ để có cache-write metrics.
- Provider HTTP/network failure trước khi nhận response không có token count xác nhận; usage trước đó được giữ dưới nhãn partial. Nếu crash trước khi envelope response được publish, không tự suy ra usage đã mất.
- Chưa bổ sung timing cho route chat text-only ngoài persistent session; phạm vi hiện tại là chat session/tool loop.
- Các kiểm thử resume trong process và journal không đại diện full process-kill/restart matrix production. Các counters không có trong transcript cũ sẽ vẫn unavailable.

## Bổ sung kiểm chứng — 2026-12-21

`docs/chat-lifecycle/report.md` không tồn tại cho workstream này; báo cáo riêng hiện tại là
`usage-timing-rp.md`, nên phần này được nối thêm để giữ lịch sử evidence thay vì tạo lại trạng thái.

- Thêm transport-level loopback tests cho `ChatTransport::observed_round`:
  - `observed_round_extracts_openai_usage`: PASS. Response fixture giữ
    `input_tokens=41`, `output_tokens=9`, `cached_tokens=17`, cache write unavailable,
    round number 4.
  - `observed_round_extracts_anthropic_usage`: PASS. Response fixture giữ
    `input_tokens=13`, `output_tokens=5`, `cache_read_input_tokens=29`,
    `cache_creation_input_tokens=7`; tổng normalized input là 49 và round number 2.
- MariaDB/loopback history-provider fixture `history_tools_database_provider_flow`: PASS
  (1 test, 6.02s). Fixture xác nhận hai round usage cộng dồn, retry cùng request không gọi
  provider lần hai, failed turn vẫn lưu usage và `service.history` đọc lại được usage sau
  reopen.
- Usage unit tests `usage_legacy_jsonl` và `usage_round_accounting`: PASS (2 tests).
- `cargo fmt --all --check`: PASS.
- `cargo check --all-targets`: PASS.
- `cargo build --bins`: PASS.
- `git diff --check`: PASS.

Các lệnh build vẫn phát warning tồn tại trước đó trong CLI/MCP; không có compile hoặc test
failure trong các kiểm thử nêu trên. Chưa có live provider evidence, Remote CI evidence hoặc
process-kill/restart matrix; các giới hạn này vẫn giữ nguyên, nên hạng mục usage/timing là
**IMPLEMENTED / LOCALLY VERIFIED**, chưa phải production acceptance hoàn chỉnh.
