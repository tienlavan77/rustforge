# Bước 4 — Kế hoạch output và renderer realtime cho chat MCP

Ngày lập kế hoạch: 2026-12-17.

## Mục tiêu

Bổ sung lớp hiển thị realtime cho chat session hiện có. Luồng provider, MCP `file_read`, FileService và canonical timeline của Bước 3 được giữ nguyên. Bước 4 chỉ thêm event delivery và renderer; không mở thêm tool mới và không thay đổi cách agent được chọn.

Luồng đích:

```text
POST /messages
→ server tạo event runtime + persist timeline
→ CLI/API nhận event theo cursor
→ render tool.started / tool.finished / text.delta / turn.completed
→ reconnect dùng event_id/cursor/checksum, không replay provider/tool
```

## Phạm vi và giới hạn

### Làm trong Bước 4

- Event runtime có thứ tự, event ID, invocation ID, turn sequence và cursor.
- Event types: `tool.started`, `tool.finished`, `tool.failed`, `text.delta`, `turn.completed`, `turn.failed`.
- Endpoint stream/poll scoped theo owner, project, session và request ID.
- CLI renderer realtime, dedupe và xử lý reconnect.
- Tool detail bounded, checksum-pinned và escape terminal/HTML.
- Giữ tương thích timeline cũ và session cũ.

### Không làm trong Bước 4

- Không thêm `code_search`, `code_read`, `code_grep`.
- Không thêm edit/write/delete/command/test tools.
- Không thay provider transport hoặc gateway policy.
- Không tự replay provider/tool khi client reconnect.
- Không đưa file body hoặc credential vào event stream.
- Không đóng Bước 3 bằng cách suy diễn từ renderer mới.

## Thiết kế event contract

Tạo kiểu nội bộ dùng chung, không trả raw JSON-RPC:

```rust
ChatEvent {
    schema_version: 1,
    event_id: String,
    session_id: String,
    project_id: u64,
    request_id: String,
    invocation_id: String,
    turn_sequence: u64,
    sequence: u64,
    kind: ChatEventKind,
    created_at: String,
    payload: ChatEventPayload,
}
```

Payload chỉ chứa dữ liệu an toàn:

- `ToolStarted { name, path, start_line, end_line, max_bytes }`
- `ToolFinished { name, summary, bytes_returned, truncated, sha256 }`
- `ToolFailed { name, code, summary }`
- `TextDelta { content, final_segment }`
- `TurnCompleted { status }`
- `TurnFailed { status, error_code }`

Không đưa `content` file đầy đủ, Authorization header, API key, secret reference, raw provider response hoặc absolute path vào event.

Cursor sử dụng `sequence` trong một session; client gửi `after` và `snapshot`. Server từ chối cursor sai session, checksum đã đổi hoặc sequence lùi.

## Bước 1 — Chốt boundary và event store

### File/module sửa

- `src/modules/chat_sessions/timeline.rs`
- `src/modules/chat_sessions/service/live.rs`
- Tạo `src/modules/chat_sessions/events.rs`
- Tạo test module cạnh `events.rs`

### Cách code

1. Định nghĩa `ChatEventKind`, payload typed và giới hạn kích thước.
2. Tạo encoder/decoder strict, deny unknown fields, kiểm tra session/request/invocation ID.
3. Dùng cùng sequence monotonic của canonical timeline; không tạo sequence riêng có thể lệch.
4. Runtime event được giữ trong registry bounded theo session/request.
5. Event đã durable mới được phát ra; event chưa commit chỉ có trạng thái pending nội bộ và không được báo finished.
6. Dedupe theo `event_id` và `call_id`; không thêm event trùng khi retry đọc cursor.

### Kiểm tra

- Roundtrip strict event.
- Reject sequence gap, session mismatch, payload vượt giới hạn.
- Reject ANSI/control trong field hiển thị.
- Dedupe event lặp và cursor tiếp tục đúng.

## Bước 2 — Phát event từ tool continuation

### File/module sửa

- `src/modules/chat_sessions/service/tool_turn.rs`
- `src/modules/chat_sessions/service/live.rs`
- `src/modules/chat_sessions/service.rs`

### Cách code

1. Khi journal `ToolCall` thành công, phát `tool.started`.
2. Khi FileService/MCP trả kết quả và đã journal `ToolResult`, phát `tool.finished` hoặc `tool.failed`.
3. Khi provider trả text, chia thành delta bounded; không phát raw provider block.
4. Khi persist assistant/status hoàn tất, phát `turn.completed` hoặc `turn.failed`.
5. Mọi event gắn cùng request ID, invocation ID, turn sequence và project ID server cấp.
6. Nếu cancel hoặc outcome không xác nhận, chỉ phát `turn.failed` với code an toàn; không phát completed.
7. Nếu client không kết nối, event vẫn được timeline/recovery giữ; reconnect chỉ đọc event đã lưu.

### Kiểm tra

- Thứ tự bắt buộc: user → tool.started → tool.finished/failed → text.delta → turn.completed/failed.
- Tool lỗi không phát finished.
- Cancel không phát completed.
- Hai listener không làm tool chạy hai lần.

## Bước 3 — API stream/poll và detail

### File/module sửa

- `src/modules/chat_sessions/handler.rs`
- `src/modules/chat_sessions/service/live.rs`
- `src/modules/chat_sessions/service/timeline_store.rs`
- Có thể thêm `src/modules/chat_sessions/events_handler.rs` nếu handler hiện tại quá lớn.

### API dự kiến

```text
GET /api/admin/chat/sessions/{id}/events
  ?project_id=<id>
  &request_id=<12-hex>
  &after=<sequence>
  &snapshot=<sha256>
  &limit=<1..100>

GET /api/admin/chat/sessions/{id}/tools/{call}
  ?project_id=<id>
  &snapshot=<sha256>
  &max_bytes=<bounded>
```

### Cách code

1. Xác thực JWT/Admin như các route chat hiện có.
2. Kiểm tra owner/project/session/request đúng scope.
3. Trả page bounded gồm events, `next_after`, snapshot checksum và `has_more`.
4. Nếu snapshot thay đổi, trả conflict để client tải lại canonical timeline; không tự replay.
5. Detail chỉ trả summary/reference đã lưu, không trả file body vượt giới hạn.
6. Nếu triển khai SSE, dùng cùng page contract và event ID; disconnect chỉ kết thúc stream, không cancel session.
7. Không tạo event giả khi endpoint events được gọi sau khi lượt đã hoàn tất; đọc từ canonical timeline.

### Kiểm tra

- Wrong owner/project/request bị 403/404.
- Cursor sai hoặc snapshot stale bị 409.
- Limit/bytes bị giới hạn.
- SSE disconnect không tạo provider/tool request mới.
- Detail checksum mismatch bị từ chối.

## Bước 4 — CLI renderer realtime

### File/module sửa

- `src/cli/commands/chat_session.rs`
- Tạo `src/cli/commands/chat_session/event_renderer.rs`
- Tạo hoặc mở rộng `tests/support/chat_events_pty.py`
- `tests/chat_sessions_cli.rs`

### Cách code

1. Tách rendering event khỏi hàm `display_timeline`; renderer nhận event typed và giữ `BTreeSet<event_id>`.
2. Trong lúc POST message chờ server, poll events bounded hoặc đọc SSE.
3. Render:
   - `tool.started`: tên tool + path/range an toàn;
   - `tool.finished`: tick + summary;
   - `tool.failed`: dấu lỗi + safe code;
   - `text.delta`: nối text, không lặp assistant final;
   - `turn.completed/failed`: kết thúc lượt.
4. Dedupe event khi poll lại hoặc reconnect.
5. ESC/Ctrl+C vẫn gọi cancel hiện có; renderer không tự gửi message mới.
6. Khi POST trả final `ChatTurn`, chỉ render phần chưa xuất hiện; không render toàn bộ timeline lần hai.
7. Reopen/quit dùng canonical timeline renderer offline, không gọi events endpoint để thực thi effect.
8. Escape ANSI/control và giới hạn kích thước output terminal.

### Kiểm tra

- PTY thấy tool.started trước tool.finished.
- Text delta không bị nhân đôi với final reply.
- Event lặp chỉ hiển thị một lần.
- ESC/Ctrl+C vẫn trả prompt và ghi CANCELLED.
- Terminal raw mode được khôi phục khi stream lỗi/disconnect.
- Reopen giữ thứ tự và không có request provider/tool mới.

## Bước 5 — Tương thích và migration dữ liệu

### File/module sửa

- `src/modules/chat_sessions/timeline.rs`
- `src/modules/chat_sessions/service/timeline_store.rs`
- `src/modules/chat_sessions/model.rs`
- Chỉ tạo migration nếu cần lưu cursor/checkpoint mới; ưu tiên tái sử dụng timeline sequence hiện có.

### Cách code

- Session cũ chỉ có user/assistant/status vẫn render như trước.
- Tool event cũ không có runtime event được project thành summary an toàn, không bịa started/finished.
- Event mới có schema version để decoder cũ bỏ qua an toàn.
- Snapshot/checksum vẫn pin vào canonical timeline.
- Không thêm database column nếu event cursor có thể tính từ timeline file và runtime registry.

### Kiểm tra

- Legacy session render không lỗi.
- New session interleaving render đủ event.
- Schema version khác bị từ chối hoặc xử lý theo policy rõ ràng.
- Reopen không gọi provider/tool.

## Bước 6 — Validation và acceptance

### Unit

- Event codec, bounds, cursor, dedupe.
- Payload redaction và ANSI/HTML escape.
- Mapping timeline payload → renderer event.
- Cancel/failed không thành completed.

### Integration

- Disposable MariaDB + FileService + loopback provider.
- Xác nhận event order khi provider gọi `file_read`.
- Tool failure, missing file, invalid range, cancel và unconfirmed.
- Wrong owner/project/profile và stale snapshot.
- Hai client cùng request không duplicate execution.
- Disconnect/reconnect đọc tiếp từ cursor.

### CLI/PTY

- Chọn agent Anthropic/OpenAI.
- POST message → tool.started → tool.finished → text.delta → turn.completed.
- ESC và Ctrl+C giữa tool call.
- Reopen timeline đúng thứ tự.
- ANSI/control payload không thoát terminal.
- Large summary bị bounded.

### Lệnh dự kiến

```bash
cargo fmt --all --check
CARGO_BUILD_JOBS=1 cargo check --all-targets
cargo test --lib modules::chat_sessions::events
cargo test --lib modules::chat_sessions::timeline
cargo test --test chat_sessions_cli --no-fail-fast
cargo test --test chat_sessions_api --no-fail-fast -- --ignored --test-threads=1
python3 tests/support/chat_events_pty.py target/debug/forgerust
git diff --check
```

Fixture MariaDB và project root phải nằm dưới `.forgerust/tmp`; không dùng database nghiệp vụ và không in secret.

## Thứ tự triển khai bắt buộc

1. Event contract/codec và unit tests.
2. Runtime event emission sau durable timeline writes.
3. Scoped events API/poll trước; chỉ thêm SSE sau khi poll contract ổn định.
4. CLI renderer/poll và dedupe.
5. Legacy compatibility và reconnect cursor.
6. Disposable integration + PTY evidence.
7. Cập nhật report sau khi đọc/tóm tắt report hiện có.

## Acceptance gate Bước 4

Chỉ đánh dấu PASS khi có tất cả evidence sau:

- Event order đúng và không duplicate.
- CLI hiển thị realtime tool started/finished/failed và text delta.
- Detail API owner/project/checksum đúng.
- ESC/Ctrl+C giữ nguyên behavior.
- Reconnect cursor không replay provider/tool.
- Legacy session vẫn đọc được.
- Unit + MariaDB/FileService integration + CLI/PTY targeted tests PASS.

Remote CI/full all-target regression vẫn báo riêng; không dùng targeted PASS để claim full regression.
