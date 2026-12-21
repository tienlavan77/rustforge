# Kế hoạch chuyển chat terminal sang inline

Ngày điều tra: 2026-12-21. Trạng thái: **PLAN — chưa sửa source**.
Yêu cầu: trải nghiệm terminal tự nhiên tương tự Codex CLI. Thiết kế dưới đây là đề xuất cho
ForgeRust, không khẳng định mô phỏng kiến trúc nội bộ của Codex.

## 1. Kết quả đọc code

| Vị trí | Hiện trạng | Tác động |
|---|---|---|
| `chat_session/tui.rs`: `ChatTui::enter`, `restore_terminal` | Raw mode, alternate screen toàn màn hình, mouse capture | Không dùng scrollback/selection terminal thông thường; thoát trả màn hình cũ |
| `tui.rs`: `TranscriptViewport::visible_rows`, `draw_frame` | Lưu history trong RAM, tự wrap/cuộn, redraw transcript và composer | Transcript nằm trong viewport ứng dụng, không trở thành lịch sử terminal thật |
| `tui.rs`: `append_last` | Sửa entry cuối nhưng không invalidate cache wrapped rows | Sau delta tiếp theo, số entry không tăng nên cache có thể không hiển thị text mới cho tới khi reflow/invalidate khác |
| `tui.rs`: `update_tool` | Thay block theo tool call ID, invalidate toàn bộ wrapped cache | Giữ correlation đúng, nhưng không chuyển nguyên cách ghi đè sang scrollback bất biến được |
| `chat_session.rs`: nhánh keyboard Ctrl+C | Nhánh hiện không làm gì; comment nhắc native copy | Trong interactive raw mode, không thực hiện cancel như người dùng thường mong đợi |
| `chat_session.rs`: Esc | Gửi cancel và abort local task, bỏ qua kết quả cancel HTTP | Cần phân biệt đã gửi yêu cầu với server xác nhận dừng; không đổi semantics backend khi sửa renderer |
| `chat_session.rs`: `open_transcript_pager` | Pause broker, rời alternate screen rồi spawn less/more đồng bộ | Copy phải qua chế độ riêng; event loop chính không drain output khi đang chờ pager |
| `chat_session/input_broker.rs` | Một reader phân phối key/paste/resize/mouse | Nền tốt để giữ lại; không thêm reader stdin thứ hai |
| `InputBroker::start` và lifecycle | Thread reader không có stop/join rõ; pause bằng atomic flag | Cần guard cleanup rõ và handshake khi nhường terminal cho pager |
| `chat_session.rs`: legacy `TerminalUi`, `redraw_input` | Còn đường quản lý alternate screen/input cũ | Kiểm kê caller trước khi loại bỏ; tránh hai owner terminal |

`InputEvent::Paste` đã có nhưng chưa thấy bật bracketed paste tại đường chat được đọc.
Cần bật/tắt bằng terminal guard và test để paste nhiều dòng không bị hiểu như Enter gửi ngay.

Giới hạn điều tra: MCP code_search trả kết quả; code_read lỗi `invalid_request`.
Đã đọc trực tiếp đúng file làm fallback. Đây là source review, chưa có PTY/live evidence
cho giao diện mới, chưa chạy build/test vì chưa sửa code. Không thay đổi server đang chạy.

## 2. Thiết kế được đề xuất

- Dùng **main screen**, không fullscreen alternate screen trong chế độ chat bình thường.
- Output ổn định được ghi vào scrollback thật theo thứ tự; chuột cuộn/chọn/copy do terminal
  xử lý, không bật mouse capture mặc định.
- Composer nằm ngay dưới output, tiến xuống theo hội thoại; không ghim một khung full-screen
  vào đáy cửa sổ từ lúc mở ứng dụng. Vùng nhập cao linh hoạt, tối thiểu một dòng, giới hạn
  vùng hiển thị khi nội dung dài; sửa text/cursor multiline vẫn hoạt động.
- Composer giản dị với `> `, placeholder khi rỗng, một hàng trạng thái gọn cho agent/session/
  tiến trình. Bỏ border hộp lớn và chuỗi hướng dẫn dài lặp trên màn hình.
- Raw mode chỉ dùng để edit/cancel; không đồng nghĩa với chiếm màn hình hay chuột.
- Một renderer duy nhất sở hữu stdout/cursor. Network task chỉ phát event, không println
  xen với vùng đang redraw. Non-TTY dùng output tuần tự plain text.
- Giữ transport SSE, tool catalog, auth, message_file/timeline và request/session binding.
  Không cần migration hoặc sửa provider protocol cho thay đổi giao diện.

### Output ổn định và output đang chạy

Chia hiển thị thành stable history và live tail. Có thể dùng Ratatui `Viewport::Inline`/
`insert_before` nếu API version hiện tại đáp ứng đúng scrolling; làm prototype PTY trước.
Không mặc định xóa toàn bộ Ratatui rồi tự viết ANSI fullscreen khác.

Một tool call có ID riêng: bắt đầu hiển thị tên/arguments rút gọn cùng spinner trong live tail;
kết thúc giữ call + result summary thành cùng một cụm. Output dài giữ vài dòng và số dòng ẩn;
transcript view riêng cho nội dung đầy đủ, không đổ raw JSON/file body ra mặc định.

Không ghi đè các dòng đã vào scrollback. Chỉ flush prefix đã ổn định theo đúng thứ tự:
assistant delta -> tool call -> result -> assistant tiếp. Tool pending nằm trước output xen giữa
phải được quản lý bằng ordered entries. Nếu prefix quá dài vượt live viewport, flush bản call
đã bắt đầu rồi append result có correlation khi xong; không mất text để giữ spinner đẹp.
Text streaming flush theo dòng hoàn chỉnh, giữ dòng cuối còn thay đổi trong live tail.

Một event chỉ được in một lần dựa trên cursor/event ID và tool_call_id, không dựa vào so sánh
chuỗi. Khi reopen session: replay lịch sử đã tải một lần trong lần mở đó, sau đó follow cursor;
reconnect trong cùng process không replay tất cả hoặc nhân đôi tool. Chọn session khác in dấu
phân cách rõ; không clear scrollback hay sửa nội dung session trước đã in.

## 3. Kế hoạch triển khai theo thứ tự

### Bước 1 — chốt contract và prototype inline

- Đọc thêm caller của legacy terminal, enum event và PTY fixture hiện có.
- Định nghĩa contract append/stream/tool/status/composer/resize/restore, keymap và session switch.
- Prototype Ratatui inline bằng fixture offline: output vượt chiều cao, resize, đang gõ có output.
- Gate: scrollback thật, input không nhảy/mất, không `EnterAlternateScreen`/mouse capture mặc định.

### Bước 2 — tách model hiển thị khỏi stdout

- Thêm `chat_session/display_model.rs`: ordered entries có kiểu user/assistant/tool/status,
  logical ID, trạng thái pending/completed, stable-prefix cursor và dirty entries.
- Sửa `tui.rs` và adapter `chat_session.rs`: không dùng `Vec<String>`/`append_last` làm
  identity duy nhất; assistant delta append đúng block, tool update đúng ID.
- Dùng chung formatter tool trong `live_wait.rs` cho live và replay.
- Test streaming cùng một entry, interleaving, duplicate events, terminal-control sanitization.

### Bước 3 — terminal guard và renderer inline

- Thêm `chat_session/terminal_guard.rs`: sở hữu raw mode, bracketed paste, cursor/restore;
  init lỗi/quit/pager/error phải khôi phục đúng các mode đã bật, không clear màn hình chính.
- Thêm `chat_session/inline_renderer.rs`: render live tail/composer và append stable prefix.
- Sửa `tui.rs` thành facade trong lúc chuyển call sites; sau khi toàn bộ caller chuyển mới
  xóa viewport fullscreen, mouse scroll và legacy path không còn dùng.
- Resize không in lặp history; không clear scrollback, không cắt Unicode giữa grapheme.
- Gate: shell text trước khi chạy và chat sau khi thoát vẫn đọc/copy được.

### Bước 4 — input tự nhiên và cancel

- Sửa `input_broker.rs`: một owner stdin, stop/join và pause acknowledgement cho pager.
- Sửa keyboard dispatch trong `chat_session.rs`: Enter gửi, Shift+Enter xuống dòng nếu terminal
  hỗ trợ; thêm Ctrl+J/Alt+Enter làm fallback được test thực tế; arrows/Home/End/history giữ nguyên.
- Paste nguyên block, không submit tự động. Khi agent chạy vẫn soạn/sửa prompt và xử lý
  `::...` đúng quy tắc hiện tại; không tự chạy hai turn trong một session.
- Esc/Ctrl+C khi active gửi cancel đúng request và hiển thị trạng thái chờ xác nhận.
  Ctrl+C khi idle xóa draft; khi rỗng có thể nhấn lần hai để thoát. `::quit` giữ session/token.
- Không coi HTTP cancel lỗi là đã hủy. Request đang chạy và terminal cleanup là hai lifecycle khác nhau.

### Bước 5 — nối live, transcript và reopen

- Sửa `chat_session.rs`, `live_wait.rs`: mọi Output/Finished/reconnect đi qua display model
  và renderer; spinner tick chỉ redraw vùng còn thay đổi, batch delta mỗi frame.
- F2/Ctrl+T transcript là tùy chọn xem bản đầy đủ, không phải yêu cầu để copy output thông thường.
- Thay `open_transcript_pager`: ownership broker rõ, không reset session/composer; xác định
  buffer live events trong lúc pager mở và drain đúng thứ tự khi đóng.
- Footer thời gian/usage, agent/session switch, lỗi gateway và recovery vẫn xuất hiện đúng chỗ.

### Bước 6 — targeted verification và nghiệm thu

- Sửa `tests/support/chat_composer_pty.py`, `chat_progress_pty.py`, `chat_code_pty.py` theo
  main-screen contract; bổ sung PTY fixture offline cho inline scrollback và interleaving.
- Sửa/thêm unit tests model/renderer: stream delta không mất, tool call/result không trùng,
  resize hẹp/rộng, tiếng Việt/emoji, prompt history, multiline paste, terminal cleanup.
- Chạy `cargo fmt --all --check`, `cargo check --all-targets`, các unit/CLI/PTY test liên quan,
  rồi build CLI. Không tự restart server hoặc publish version khi chưa được yêu cầu.
- Anh nghiệm thu SSH Terminal.app: cuộn/chọn/copy, đang gõ nhận response, đang tool ESC/Ctrl+C,
  resize, ::agent/::session, quit/reopen. Không dùng unit PASS thay bằng chứng terminal thật.
- Ghi kết quả vào `terminal-inline-plan-rp.md`; chỉ dọn implementation cũ khi gate đạt.

## 4. File dự kiến sửa/thêm

| File | Hành động |
|---|---|
| `src/cli/commands/chat_session.rs` | Đổi adapter renderer, input/cancel, pager, session replay; dọn legacy sau gate |
| `src/cli/commands/chat_session/tui.rs` | Facade chuyển đổi rồi bỏ fullscreen viewport |
| `src/cli/commands/chat_session/display_model.rs` | Thêm model entries/correlation/stable-prefix |
| `src/cli/commands/chat_session/terminal_guard.rs` | Thêm owner terminal modes và cleanup |
| `src/cli/commands/chat_session/inline_renderer.rs` | Thêm inline output/composer/live-tail |
| `src/cli/commands/chat_session/input_broker.rs` | Stop/join/pause handshake, giữ một reader |
| `src/cli/commands/chat_session/live_wait.rs` | Adapter event/formatting live và replay |
| `tests/chat_sessions_cli.rs`, `tests/support/chat_*_pty.py` | Regression input/stream/cancel/reopen |
| `docs/terminal-copy.md` | Đánh dấu kế hoạch alternate-screen copy cũ được thay thế sau triển khai |

## 5. Điều kiện nghiệm thu chính

1. Chat nằm trong terminal scrollback; quit không làm mất phần vừa hiển thị.
2. Kéo chọn/copy bằng chuột bình thường, không bắt buộc mở F2.
3. User text xuất hiện ngay Enter; agent stream hiện liên tục, tool giữ đúng thứ tự/cụm.
4. Output nền không phá draft/cursor và không gây lệch cột.
5. Esc/Ctrl+C, paste, resize và reconnect được chứng minh qua PTY/terminal thật.
6. Backend/session/tool behavior và file lưu message/timeline không bị thay đổi bởi renderer.

Ưu tiên triển khai: **Bước 1 trước**, xác nhận scrollback/input prototype rồi mới nối toàn bộ
production event. Không triển khai một lần toàn bộ để tránh lặp lỗi mất text/lệch cột trước đây.
