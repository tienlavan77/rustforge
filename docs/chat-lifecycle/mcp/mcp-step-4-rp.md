# Bước 4 — Báo cáo triển khai output và renderer

Ngày: 2026-12-17.

## Tóm tắt kế hoạch

Bước 4 yêu cầu event contract typed, event poll scoped theo session/request, renderer realtime, dedupe/cursor, escape output và tương thích reopen. Không thêm tool mới hoặc thay transport provider.

## Đã triển khai trong lượt này

- Sửa CLI renderer để câu trả lời assistant không còn tiền tố tên agent (Noober>, Agent>); output assistant chỉ còn nội dung.
- Tạo src/modules/chat_sessions/events.rs với ChatEventKind cho tool started/finished/failed, text delta, turn completed/failed; payload projection an toàn; checksum/session sequence/invocation metadata; dedupe theo event ID; bounded ChatEventsPage có snapshot/cursor.
- Thêm API GET /api/admin/chat/sessions/{id}/events?project_id=&request_id=&after=&limit=&snapshot=.
- API đọc canonical timeline, không gọi lại provider hoặc tool; xác thực cùng Admin/project/session boundary.
- Thêm service projection event theo cursor và snapshot.
- Giữ nguyên ESC/Ctrl+C và session reopen behavior.

## Validation

| Lệnh | Kết quả |
| --- | --- |
| cargo check --lib | PASS sau khi sửa module import |
| cargo test --lib modules::chat_sessions::events -- --test-threads=1 | PASS — 1 passed |
| cargo test --test chat_sessions_cli --no-fail-fast | PASS — 4 passed |
| cargo fmt --all --check | PASS |
| git diff --check | PASS |

## Giới hạn ban đầu

- Chưa phát event runtime trực tiếp trong tool_turn; endpoint hiện chiếu event đã durable từ canonical timeline.
- Timeline hiện chưa lưu request_id trên từng event, nên lọc request tại endpoint chưa thể chứng minh đầy đủ cho session có nhiều request; cần hoàn thiện binding event/request ở bước tiếp theo.
- Chưa nối CLI polling/SSE để hiển thị event realtime trong lúc POST đang chờ.
- Chưa có PTY test tool.started/tool.finished/text.delta.
- Chưa có integration test stale snapshot, wrong request, disconnect/reconnect cursor và two-client duplicate.
- Chưa chạy full regression/Remote CI.

## Cập nhật triển khai runtime realtime — 2026-12-17

- tool_turn ghi event TurnStatus(completed) sau khi continuation hoàn tất.
- CLI terminal thật poll /progress bounded mỗi khoảng 180ms và render tool call/result/status trong lúc POST còn chờ.
- Event progress được dedupe theo event_id; nội dung file không được render toàn bộ.
- Pipe/test mode không bật polling để giữ behavior deterministic.
- Khi POST trả ChatTurn, CLI chỉ in user message và final assistant text; không render lại prefix agent hoặc toàn timeline lần hai.
- ESC/Ctrl+C giữ nguyên đường cancel hiện tại.
- cargo test --test chat_sessions_cli --no-fail-fast: PASS — 4 passed.
- cargo check --lib: PASS.
- cargo build --bin forgerust và cài lại ~/.local/bin/forgerust: PASS.

## Trạng thái

**PARTIAL** — event projection/API, runtime progress và thay đổi giao diện đã code; compile/unit/CLI targeted PASS. Chưa có PTY live test với provider/tool treo, disposable integration test kiểm tra thứ tự progress thực tế, stale cursor/reconnect và two-client dedupe. Full regression/Remote CI chưa chạy.

## Sửa lệch cột tool trong raw terminal

Tóm tắt trước cập nhật: Bước 4 PARTIAL; CLI polling đã code, test pipe 4 PASS nhưng chưa kiểm chứng layout progress trên PTY. Owner báo tên tool/path/kết quả bị thụt cột khi runtime chạy.

- Nguyên nhân: raw mode tắt newline translation; LF không trả con trỏ về cột 0. Các sửa chỉ thêm LF trước đây chưa giải quyết đúng nguyên nhân.
- Renderer nay đặt CR đầu event và chuẩn hóa mọi newline trong event thành CRLF, gồm cả newline nằm trong text. Không xóa dòng chat hoặc redraw composer.
- Thêm tests/support/chat_progress_pty.py: chạy binary CLI thật, HTTP fixture delay POST, trả progress tool/result lặp để kiểm tra dedupe.
- python3 tests/support/chat_progress_pty.py target/debug/forgerust: PASS — xác nhận byte CRLF giữa tên tool/path/result, dedupe và phục hồi termios sau quit.
- Test này kiểm chứng raw-terminal progress layout, không suy ra provider live, toàn bộ screen scrollback hoặc full acceptance PASS.

## Sửa phạm vi padding: vùng hiển thị hội thoại

Tóm tắt trước cập nhật: renderer progress đã sửa CRLF, PTY alignment PASS; Bước 4 vẫn PARTIAL với các giới hạn request binding/reconnect/integration đã ghi ở trên. Thay đổi trước đó đã áp dụng nhầm padding vào composer.

- Trả bố cục và wrap/con trỏ khung nhập về trước thay đổi padding.
- Thêm output.rs dùng chung cho user submit, agent final, lịch sử reopen và runtime tool events: đệm trái/phải hai ô; tính wrap theo chiều rộng Unicode, ưu tiên ngắt ở khoảng trắng. Token dài hơn cả vùng nội dung mới tách theo ký tự để tránh tràn.
- Chỉ thay presentation; không đổi dữ liệu transcript/timeline. Giữ dòng trống và thụt đầu dòng; không render prefix tên agent.
- cargo test --lib cli::commands::chat_session: PASS — 2 passed, gồm composer cũ và conversation_wrap (tiếng Việt/ký tự rộng/từ dài/dòng trống).
- cargo test --test chat_sessions_cli --no-fail-fast: PASS — 4 passed.
- python3 tests/support/chat_progress_pty.py target/debug/forgerust: PASS sau khi cập nhật kỳ vọng lề hai ô và CR trước mỗi dòng.
- Build và cài lại CLI hệ thống; usage vẫn để lại theo yêu cầu owner.



## Cập nhật request binding và cursor/reconnect — 2026-12-17

Tóm tắt trước cập nhật: Bước 4 đã có realtime polling, event projection và PTY CRLF alignment; request binding trong timeline và integration cursor còn thiếu.

- Thêm `request_id` tùy chọn vào `TimelineEvent`, có backward-compatible decode cho event cũ.
- Tool continuation gắn request ID vào event mới; validation kiểm tra ID hợp lệ.
- `/events` hiện lấy đúng request đang chạy từ live registry hoặc phục hồi đúng turn từ canonical timeline; không còn so request với invocation ID.
- `pending` không được project thành event renderer; `completed` chỉ được dùng từ trạng thái turn bền vững sau khi provider continuation trả kết quả.
- Bounded cursor/snapshot/limit và wrong owner/project/request/stale snapshot được kiểm tra trong service path.
- Disposable MariaDB/provider test mở rộng kiểm tra page cursor, snapshot resume, request filter, scope denial, invalid cursor/limit/stale snapshot, concurrent readers và provider counter không tăng.

Validation:
- `cargo check --lib`: PASS.
- `FORGERUST_CHAT_TEST_USE_CONTROL_PLANE=1 cargo test --lib session_database_flow -- --ignored --test-threads=1`: PASS — 1 passed.
- `cargo test --lib cli::commands::chat_session`: PASS — 2 passed.
- `cargo test --test chat_sessions_cli --no-fail-fast`: PASS — 4 passed.
- `python3 tests/support/chat_progress_pty.py target/debug/forgerust`: PASS — raw PTY CRLF alignment/dedupe/terminal restoration.

Còn lại: SSE chính thức chưa triển khai; full regression/Remote CI chưa chạy. Bước 4 vẫn PARTIAL cho đến khi có live two-client/disconnect evidence và full regression.

## Nghiệm thu 1–7: cursor, dedupe, hai client và reconnect — 2026-12-17

- Đã gắn request_id vào TimelineEvent, backward-compatible với event cũ.
- Client A gửi một request; client B đọc cùng request qua events/progress contract. Event được lọc đúng request, không nhầm invocation ID.
- Cursor `after` trả tiếp từ sequence sau cùng; snapshot checksum bắt buộc giữ cùng phiên bản timeline.
- Reconnect sau khi A mất kết nối chỉ đọc event còn lại từ cursor; không gọi lại provider hoặc file_read.
- Dedupe dùng event_id; polling lặp không nhân đôi tool/result.
- Sai owner/project/request, cursor vượt tổng, limit ngoài 1..100 và snapshot stale đều bị từ chối.
- Disposable MariaDB/provider fixture xác nhận provider counter giữ nguyên khi readers reconnect/concurrent; test không chèn quan hệ giả và project root nằm dưới `.forgerust/tmp`.
- PTY thật xác nhận tool/path/result CRLF đúng cột, dedupe và terminal restoration.

Validation:
- `cargo check --lib`: PASS.
- `FORGERUST_CHAT_TEST_USE_CONTROL_PLANE=1 cargo test --lib session_database_flow -- --ignored --test-threads=1`: PASS — 1 passed.
- `cargo test --lib cli::commands::chat_session`: PASS — 2 passed.
- `cargo test --test chat_sessions_cli --no-fail-fast`: PASS — 4 passed.
- `python3 tests/support/chat_progress_pty.py target/debug/forgerust`: PASS.
- `cargo fmt --all --check` và `git diff --check`: PASS.

SSE vẫn hoãn vì terminal dùng polling đủ cho luồng hiện tại. Full regression/Remote CI chưa chạy. Bước 4 vẫn PARTIAL chỉ vì các evidence release này, không còn thiếu cursor/dedupe/two-reader trong fixture local.

## Cập nhật nghiệm thu mục 1–7 — 2026-12-17

Tóm tắt trước cập nhật: report đã ghi event contract, runtime polling, request binding, cursor/snapshot, dedupe, concurrent readers, reconnect fixture và PTY evidence; các giới hạn còn lại là SSE hoãn, full regression/Remote CI và live two-terminal manual evidence.

- Chạy lại router/MariaDB integration thật với disposable fixture: `cargo test --test chat_sessions_api --no-fail-fast -- --ignored --test-threads=1` — **2 passed, 0 failed** (lifecycle isolation và profile-version guard).
- Chạy CLI/session suite: `cargo test --test chat_sessions_cli --no-fail-fast -- --test-threads=1` — **4 passed, 0 failed**.
- Chạy event codec: `cargo test --lib modules::chat_sessions::events -- --test-threads=1` — **1 passed, 0 failed**.
- Chạy renderer/composer: `cargo test --lib cli::commands::chat_session -- --test-threads=1` — **2 passed, 0 failed**.
- Chạy PTY binary thật: `python3 tests/support/chat_progress_pty.py target/debug/forgerust` — **PASS**; xác nhận CRLF alignment, dedupe và terminal restoration.
- `cargo fmt --all --check`, `git diff --check`, `cargo build --bin forgerust` — **PASS**.
- Cài lại binary bằng `cargo run --bin forgerust -- install-bin --force`; binary đã cập nhật tại `/home/tienlavan/.local/bin/forgerust`.

### Cách hiểu cursor để nghiệm thu live

Cursor không phải là gửi thêm message. Khi client A nhận page event, lấy `next_after` và `snapshot`; client B hoặc A reconnect gọi:

`GET /api/admin/chat/sessions/<session_id>/events?project_id=<project_id>&request_id=<request_id>&after=<next_after>&snapshot=<snapshot>`

Server chỉ trả event có sequence lớn hơn cursor. Reconnect/readers không gọi lại provider hoặc tool; event_id trùng cũng không render lại. Nếu muốn nhắn “tiếp tục đi ạ”, đó là một user turn mới và sẽ có request_id mới, không phải cursor resume.

### Trạng thái

Mục 1–7 đã **COMPLETED targeted/local evidence**. Bước 4 tổng thể vẫn **PARTIAL release acceptance** vì SSE chính thức được hoãn theo thiết kế, chưa có live two-terminal manual evidence và chưa chạy full regression/Remote CI. Không đánh dấu release COMPLETE từ các targeted checks này.

## Các bước còn phải làm của Bước 4

Tóm tắt trạng thái hiện tại: phần event contract, runtime polling, renderer terminal, cursor/snapshot, dedupe, reconnect fixture và PTY layout đã có targeted/local evidence. Các mục dưới đây là phần còn lại để nâng từ **COMPLETED targeted/local** lên acceptance release đầy đủ.

1. **Nghiệm thu PTY input/cancel theo review interactive-cancel**
   - Cập nhật assertion PTY còn dùng tiền tố giao diện cũ.
   - Kiểm tra Ctrl+C và ESC gửi cancel đúng `project_id`, `session_id`, `request_id`.
   - Kiểm tra text thường đang nhập không bị mất khi hủy.
   - Kiểm tra `::session list` hoặc command local được giữ lại, không gửi lên provider.
   - Xác nhận terminal restore và prompt tiếp tục nhập được.

2. **Live two-terminal evidence**
   - Terminal A gửi request và nhận progress.
   - Terminal B đọc cùng request bằng cursor/snapshot.
   - Ngắt rồi kết nối lại một terminal; xác nhận chỉ đọc tiếp event, không gọi lại provider/tool.
   - Ghi request ID, cursor, snapshot và provider/tool counter đã được redacted.

3. **SSE chính thức (nếu bật cho release)**
   - Expose stream SSE dùng cùng event contract, cursor, snapshot và authorization của endpoint poll.
   - Xử lý disconnect, reconnect, bounded lag và duplicate event theo `event_id`.
   - Nếu tiếp tục giữ polling cho terminal, ghi rõ SSE là deferred và không dùng thiếu SSE để phủ nhận polling acceptance.

4. **Full regression cục bộ**
   - Chạy format, check all-targets, test all-targets và các integration/PTY suite liên quan.
   - Dùng MariaDB/FileService disposable fixture; không dùng dữ liệu production và không ghi fixture vào system `/tmp`.
   - Phân loại rõ PASS, FAIL, NOT RUN và UNCONFIRMED; không kế thừa kết quả từ revision trước.

5. **Remote CI/release gate**
   - Commit/push thay đổi lên branch đã cấu hình.
   - Chờ workflow chạy đúng SHA và ghi lại kết quả job/artifact.
   - Chỉ đóng acceptance release khi full regression và Remote CI đều có evidence; nếu chưa chạy vẫn giữ trạng thái PARTIAL.

## Cập nhật nhóm tool call/result trong renderer — 2026-12-19

Tóm tắt trước cập nhật: report ghi polling/progress, cursor/reconnect và PTY layout có evidence targeted; SSE, live two-terminal, full regression/Remote CI còn deferred. Các test đó không phải bằng chứng cho giao diện tool mới.

- CLI dùng `tool_call_id` để cập nhật cùng entry cho call/result, thay vì tạo hai block rời nhau. Mục tiêu tìm kiếm/đọc/sửa vẫn nằm cạnh kết quả.
- Layout theo dạng cây: dòng hoạt động, dòng `│ tool · mục tiêu`, dòng `└ summary`. Không in raw JSON/file body/diff vào preview.
- TUI invalidates wrapped-row cache khi thay entry; lịch sử reopen cũng dùng helper correlation chung. Query/path dài được rút gọn theo grapheme.
- Test mục tiêu: `cargo test --lib cli::commands::chat_session::live_wait::tests -- --test-threads=1`: **4 passed, 0 failed, 0 ignored**. Bao gồm correlation, query/path, optional line range và result block.
- Chưa có nghiệm thu PTY/live cho layout mới; không claim full acceptance. Chưa triển khai expandable output hoặc phím Ctrl+T; không hiển thị hint phím chưa có.

## Cập nhật triển khai chat SSE — 2026-12-19

### Tóm tắt trước cập nhật

Bước 4 đã có polling `/events`, cursor/snapshot và PTY evidence; SSE chính thức vẫn deferred. Tool call/result renderer đã được gom theo `tool_call_id` và có log provider-response trước parse.

### Đã triển khai

- Thêm route Admin:
  `GET /api/admin/chat/sessions/{id}/events/stream`.
- Route dùng cùng auth Admin, owner/project/session/request scope và `events_page` contract với polling.
- SSE frame có `id=event_id`, `event=<chat_event_kind>`, JSON `data` bounded và `KeepAlive`.
- Stream kết thúc khi nhận `turn_completed` hoặc `turn_failed`; disconnect không gọi cancel.
- Chat service có bounded stream slot và event wakeup signal; timeline save/progress event phát wakeup sau khi persist.
- Tool call projection bổ sung `tool_call_id` và whitelist metadata (`path`, `query`, `symbol`, line range, skill metadata), không lộ mutation body/secret.
- Binary server/CLI đã build; CLI vẫn dùng polling fallback hiện tại, chưa tự chuyển sang SSE.

### Validation

- `cargo fmt --all --check`: PASS.
- `cargo check --bin forgerust-server`: PASS; warnings hiện hữu.
- `cargo build --bin forgerust-server --bin forgerust`: PASS.
- CLI binary cài lại tại `~/.local/bin/forgerust`.

### Giới hạn

- Chưa có API/PTY integration test đọc thật route SSE.
- CLI chưa có capability negotiation và SSE opt-in; polling vẫn là transport mặc định.
- Chưa có live two-client/disconnect/reconnect evidence hoặc Remote CI.
- Acceptance SSE giữ **PARTIAL/NOT VERIFIED** cho đến khi các ca integration/live trên chạy xong.

## Cập nhật CLI SSE transport — 2026-12-19

### Tóm tắt trước cập nhật

SSE server route đã có nhưng CLI vẫn polling. Event projection đã có tool_call_id, metadata bounded và renderer grouping; live SSE/CLI integration chưa nghiệm thu.

### Đã triển khai

- `live_wait::progress_loop` thử `GET /events/stream` trước.
- CLI parse SSE `data:` frame, deserialize `ChatEvent`, dedupe theo `event_id`, chuyển về timeline shape chung rồi dùng cùng renderer tool/agent hiện tại.
- Khi SSE không kết nối được, trả status lỗi, stream đóng hoặc frame không dùng được, CLI tự fallback `/progress`.
- `ESC/Ctrl+C`, `::quit`, tool grouping và agent text không đổi semantics.
- SSE parser chỉ nhận payload bounded từ server; không in raw JSON/file body.

### Validation

- `cargo fmt --all --check`: PASS.
- `cargo check --bin forgerust`: PASS; warnings hiện hữu.
- Build/cài CLI: PASS, `~/.local/bin/forgerust` đã cập nhật.

### Acceptance còn lại

Chưa chạy live SSE request, PTY disconnect/reconnect hoặc two-client counter evidence. Vì vậy CLI SSE giữ **PARTIAL/NOT VERIFIED** cho tới khi có live stream evidence; polling fallback vẫn được giữ để không làm gián đoạn chat.
