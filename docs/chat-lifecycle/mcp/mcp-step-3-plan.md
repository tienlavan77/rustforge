# Bước 3 — Kế hoạch code tích hợp file_read trong cùng luồng chat

Ngày lập kế hoạch: 2026-12-17.

## Mục tiêu

Agent có thể gọi `file_read` trong chính chat session hiện tại; ForgeRust validate scope, đọc qua FileService, lưu call/result vào canonical timeline, gửi tool result lại provider và tiếp tục câu trả lời.

```text
user message
→ provider tool_call(file_read)
→ ForgeRust admission + FileService
→ durable tool.call/tool.result timeline
→ provider tool_result
→ assistant final text
```

Chat text không gọi tool vẫn giữ nguyên behavior. Không có work mode riêng.

## Không làm trong Bước 3

- Chưa bật `code_search`, `code_read`, `code_grep`.
- Chưa bật edit/overlay/commit/delete/write.
- Chưa chạy command/test tool.
- Không thay ChatTransport bằng nguyên InvokeRuntime/TurnRunner native.
- Không dùng public MCP HTTP hoặc token provider ở terminal.
- Không tự retry provider/tool mutation; `file_read` chỉ đọc.

## Bước 1 — Chốt provider/tool contract

- Đọc/đối chiếu Anthropic Messages và OpenAI Responses adapter hiện tại.
- Thiết kế typed internal `ToolCall`, `ToolResult`, `ToolContinuation`; không nhét JSON-RPC raw vào transcript.
- Anthropic: map `tool_use`/`tool_result` đúng `tool_use_id` và block order.
- OpenAI Responses: map function/tool call và output/tool result đúng call ID; không giả sử wire format Anthropic.
- Text-only response là terminal success; tool call thiếu/không hợp lệ là protocol error.
- Catalog chỉ chứa `file_read`, schema strict, arguments bounded và deny unknown fields.
- Chốt tối đa vòng continuation, tool calls/turn, arguments/result bytes, context/history bytes và absolute tool lease.

## Bước 2 — Binding và admission

- Nạp session row theo actor/project/session lock.
- Kiểm tra project active, profile enabled, `profile_version` khớp và session open.
- Server cấp invocation/turn/tool call identity; model không chọn project, profile, gateway, model hoặc capability.
- Chỉ nhận tên `file_read`; từ chối tool khác bằng capability error.
- Validate arguments: relative path bắt buộc, line/range hợp lệ, không absolute path, `..`, root override, command, token/header.
- Kiểm tra request idempotency và duplicate tool call; không chạy lại call đã có result durable.
- Chỉ dispatch qua FileService đúng `project_id`; không direct filesystem.

## Bước 3 — Tool execution và timeline

- Persist `tool.call` trước khi đọc file, gồm call ID, safe arguments, invocation/turn/session sequence.
- Phát event `tool.started` cho server event stream/UI.
- Gọi FileService `file_read` với bounded range/bytes và checksum/index evidence nếu contract trả.
- Persist `tool.result` sau khi đọc thành công/lỗi; large result lưu reference riêng có checksum/bytes/truncated.
- Không lưu JWT, API key, auth header, secret_ref hoặc raw provider payload.
- Gửi tool result cho đúng provider call ID, tiếp tục provider loop.
- Persist assistant final text sau continuation; tất cả event dùng canonical session sequence.
- Nếu provider/tool lỗi: lưu error result/status an toàn, không đánh dấu thành công và không fallback invoke cũ.

## Bước 4 — Output và renderer

- Server event có `tool.started`, `tool.finished`, `tool.failed`, `text.delta`, `turn.completed`.
- CLI hiển thị tên tool, path/range an toàn, trạng thái và summary; không đổ toàn bộ file vào khung chat.
- Detail result chỉ đọc qua API owner/project/session scoped, bounded và checksum pinned.
- Reconnect/reopen đọc canonical timeline, không gọi provider hoặc file_read lại.
- Dedupe event theo event_id/call_id; escape ANSI/HTML.

## Bước 5 — Cancellation và cleanup

- Ctrl+C/Stop chỉ cancel invocation hiện tại, không đóng chat session.
- Revoke trước tool dispatch nếu session/project/profile bị invalid trong lúc chờ.
- Tool đang đọc phải có lease bounded; kết quả chưa xác nhận là `unconfirmed`, không giả thành completed.
- Client disconnect không tự replay hoặc tạo call mới khi reconnect.
- Cleanup lỗi phải lưu trạng thái riêng và giữ timeline.

## Bước 6 — Tương thích session cũ

- Session cũ không có tool event vẫn đọc được.
- Projection cũ chỉ có user/assistant/status; không bịa `file_read` call/result.
- Session mới có tool event dùng canonical timeline; ChatTurn API cũ trả projection text/turn tương thích.
- `::quit`/reopen giữ toàn bộ text + tool summary đúng thứ tự.

## Bước 7 — Test bắt buộc

Unit:
- Anthropic tool_use/tool_result mapping.
- OpenAI function call/result mapping.
- Strict `file_read` argument validation.
- Scope override/absolute path/traversal denial.
- Duplicate call idempotency và unknown tool.
- bounded arguments/result/redaction.

Integration/FileService:
- disposable project đọc file thật qua FileService.
- wrong owner/project/inactive project/profile version bị chặn.
- missing file, invalid range, checksum/stale file và large result.
- timeline call-before-read/result-after-read ordering.
- crash trước read, sau read trước result durable, corrupt reference.

Provider fixture:
- text → tool_call → tool_result → final text.
- nhiều lượt continuation trong cùng session.
- provider tool protocol lỗi không retry.
- output >32 chunk không backpressure deadlock.

CLI/API:
- hiển thị tool started/finished/failed.
- `::quit` rồi mở lại giữ đúng thứ tự.
- restore tạo 0 provider request và 0 file_read execution.
- detail result auth/cursor/checksum.
- two client/reconnect không duplicate execution.

## Lệnh validation

```bash
cargo fmt --all --check
cargo check --all-targets
cargo test --lib modules::agent_profiles::chat_transport
cargo test --lib modules::chat_sessions::timeline
cargo test --test chat_sessions_cli --no-fail-fast
cargo test --test chat_sessions_api --no-fail-fast -- --ignored --test-threads=1
git diff --check
```

MariaDB/provider fixture dùng `.forgerust/tmp` và disposable schema; không dùng database nghiệp vụ, không gửi secret.

## Acceptance gate Bước 3

Chỉ đóng Bước 3 khi có evidence text-only regression + provider fixture tool continuation + FileService scope + timeline order + quit/reopen zero replay + cleanup/cancel. `file_read` PASS không suy ra code_search/code_read hoặc N6 live PASS.

Trạng thái: PLANNED — chưa code.