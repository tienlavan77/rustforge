# Kế hoạch triển khai SSE cho chat lifecycle — Bước 4

Ngày: 2026-12-19. Trạng thái: **PLAN — chưa code**.

## 1. Mục tiêu

Thêm stream SSE cho renderer chat trên cùng event contract đang dùng bởi
`GET /api/admin/chat/sessions/{id}/events`. SSE chỉ là adapter vận chuyển event;
không tạo timeline riêng, không gọi lại provider/tool, không thay polling và
không thay tool catalog.

Invariant: owner/project/session/request phải được xác thực; `after` và
`snapshot` dùng cursor/checksum canonical; event giữ thứ tự và dedupe theo
`event_id`; disconnect không cancel invocation; reconnect không replay
provider/tool; payload không chứa credential, raw provider body hoặc toàn bộ file.

## 2. Contract endpoint

```text
GET /api/admin/chat/sessions/{id}/events/stream
  ?project_id=<id>&request_id=<request-id>&after=<sequence>&snapshot=<sha256>
```

Response dùng `text/event-stream`, `Cache-Control: no-cache, no-transform` và
`X-Accel-Buffering: no`. Mỗi event có SSE `id=event_id`, `event=<kind>` và
`data=<ChatEvent JSON>`. Gửi `ready` chứa snapshot và cursor trước dữ liệu.
Heartbeat là comment SSE (`: keep-alive`) và không tăng cursor.

## 3. Production path

### 3.1 Shared stream reader

Tạo `src/modules/chat_sessions/service/sse.rs` hoặc module tương đương. Reader
phải dùng chung validation/page logic với JSON polling, đọc live event theo batch
bounded, giữ `last_sequence`/`seen event_id`, và đọc bù canonical timeline khi
receiver bị lag. Snapshot thay đổi phải fail closed bằng `stale_snapshot`.

Disconnect dừng reader task qua cancellation token nhưng không gọi `cancel`.
Không giữ MariaDB connection suốt đời stream.

### 3.2 HTTP handler

Sửa `src/modules/chat_sessions/handler.rs`, thêm route `/events/stream` cạnh
`/events`, tái sử dụng `EventsQuery`, auth và project/session scope hiện có.
Trả `axum::response::sse::Sse<impl Stream>`. Lỗi scope/cursor trả HTTP trước khi
stream bắt đầu; lỗi sau đó gửi SSE `error` bounded rồi đóng. Giới hạn batch,
heartbeat và subscriber count.

### 3.3 Live publication

Sửa `src/modules/chat_sessions/service/live.rs`: thêm bounded notification
(`broadcast` hoặc channel) bên cạnh vector durable. Publish sau khi event được
persist/accepted. Receiver lag dùng cursor recovery; receiver drop không đổi
trạng thái turn. Không để subscriber làm mất bằng chứng canonical.

### 3.4 CLI renderer

Sửa `src/cli/commands/chat_session.rs` và output/live modules để opt-in SSE khi
server capability xác nhận, fallback polling nếu không hỗ trợ, reconnect bằng
`last event id`/`next_after` + snapshot, và dedupe trước render. ESC/Ctrl+C gọi
cancel riêng; `::quit` chỉ đóng stream và giữ session.

## 4. Trình tự triển khai

1. Contract tests cho event → SSE mapping, cursor/snapshot, heartbeat và bounds.
2. Tách shared page/scope reader dùng chung polling và SSE.
3. Thêm live notification bounded và cursor recovery.
4. Thêm HTTP SSE route với auth/error mapping.
5. Nối CLI SSE opt-in và polling fallback.
6. Kiểm tra cancel/disconnect/reconnect/dedupe.
7. Chạy live hai terminal cùng đọc request, ngắt một terminal rồi reconnect.

## 5. File dự kiến

- `src/modules/chat_sessions/handler.rs`: route và SSE response.
- `src/modules/chat_sessions/service/sse.rs`: reader/cursor/recovery.
- `src/modules/chat_sessions/service/live.rs`: notification bounded.
- `src/modules/chat_sessions/service/timeline_store.rs`: shared page helper nếu cần.
- `src/cli/commands/chat_session.rs`, `output.rs`: renderer/reconnect/fallback.
- `tests/chat_sessions_sse.rs`: disposable HTTP/SSE integration.
- `tests/support/chat_sse_pty.py`: PTY two-client/disconnect test.
- `docs/chat-lifecycle/mcp/mcp-step-4-rp.md`: evidence sau khi code.

## 6. Kiểm thử

- Unit mapping SSE (`id/event/data`), heartbeat, bounds và dedupe.
- API scope: wrong owner/project/request, invalid cursor, stale snapshot.
- Live event ordering: tool started/result/text/completed.
- Disconnect không cancel và không tăng provider/tool counter.
- Reconnect chỉ nhận event còn thiếu, không duplicate/replay.
- Hai client đọc độc lập; client lag không ảnh hưởng client kia.
- Cancel đúng request và cleanup; termination chưa xác nhận ghi `UNCONFIRMED`.
- PTY giữ composer, ESC/Ctrl+C, `::quit` và render một lần.

Lệnh mục tiêu sau khi code:

```bash
cargo fmt --all --check
cargo check --all-targets
cargo test --lib modules::chat_sessions::events -- --test-threads=1
cargo test --test chat_sessions_sse -- --test-threads=1
python3 tests/support/chat_sse_pty.py target/debug/forgerust
```

Local, disposable integration, live two-terminal và Remote CI phải báo cáo
riêng; polling JSON vẫn là fallback chính thức.

## 7. Acceptance

SSE chỉ hoàn tất khi có bằng chứng stream đúng contract/cursor/snapshot,
reconnect/dedupe không replay, disconnect không cancel ngoài ý muốn, cancel có
cleanup, hai client độc lập và PTY/API integration pass. Lượt này chỉ tạo kế
hoạch, chưa sửa code runtime.
