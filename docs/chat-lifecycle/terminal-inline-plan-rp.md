# Báo cáo terminal inline — 2026-12-21

## Revision 1 — triển khai main-screen chat

Chưa có `terminal-inline-plan-rp.md` trước revision này. Kế hoạch gốc:
[terminal-inline-plan.md](terminal-inline-plan.md). Phạm vi: CLI renderer/input và fixture,
không sửa provider, API server, database, migration hoặc message/timeline persistence.

Trạng thái: **IMPLEMENTED / LOCAL VERIFIED**, chờ nghiệm thu terminal SSH thực tế của owner.
Không dùng các test local để tuyên bố mọi terminal/client đã đạt.

### Thay đổi production

- Thay fullscreen alternate screen bằng Ratatui `Viewport::Inline`. Dòng ổn định được xuất
  qua `insert_before` vào scrollback thật; không bật mouse capture. Ô nhập `> ` co giãn theo
  nội dung, không border hộp lớn; có placeholder, agent/session và spinner gọn.
- `DisplayModel` lưu ordered entries, byte offset đã xuất, seal/frontier và tool correlation.
  Stream nối vào tail không dùng cache wrap stale; output dài xuất prefix để giữ tail nhỏ.
  Ngắt dòng giữ UTF-8/grapheme và ưu tiên whitespace. Dòng đã xuất không bị replay khi redraw.
- Tool chưa xuất có thể gộp call/result tại chỗ. Nếu call đã vào scrollback, result được nối
  sau với call ID thay vì ghi đè lịch sử. Output xen giữa được giữ nguyên.
- Assistant event giữ nguyên text delta; prefix phân cách chỉ thêm khi bắt đầu block,
  không tự thêm newline vào mỗi delta như đường cũ.
- `TerminalGuard` sở hữu raw mode/bracketed paste và cleanup. Một broker đọc input; renderer
  pause reader có acknowledgement khi cần truy vấn cursor. Broker stop/join khi thoát.
- ESC/Ctrl+C gửi cancel nền với timeout acknowledgement riêng 5 giây; không block input,
  không abort observer ngay sau gửi, không báo đã cleanup khi chưa nhận kết quả turn.
  Ctrl+C khi idle xóa draft; nhấn lại trong hai giây khi rỗng thì thoát.
- Paste nhiều dòng giữ trong draft. Enter gửi, Shift/Alt+Enter hỗ trợ xuống dòng theo terminal;
  Ctrl+J có handler khi terminal phân biệt được với Enter. History/arrows giữ theo flow cũ.
- F2 là pager tùy chọn, không còn là điều kiện để copy. Dọn owner alternate-screen legacy
  không còn caller, giữ formatter fallback còn dùng. Chat API/SSE/session giữ production path cũ.
- Nối stdin pipe vào cùng broker bằng poll/read để `::quit` dừng được reader dù producer
  chưa đóng pipe. Non-TTY xử lý từng line và đợi lượt hiện tại trước line tiếp theo.

### Files

Thêm `display_model.rs`, `inline_renderer.rs`, `terminal_guard.rs` trong
`src/cli/commands/chat_session/`; `tui.rs` làm facade. Sửa `chat_session.rs`,
`input_broker.rs`, `live_wait.rs`. Thêm PTY emulator fixture `chat_inline_pty.py` và
`requirements-terminal.txt`; chuyển ba entry script PTY cũ sang contract inline.

Hướng dẫn: [terminal-inline-usage.md](terminal-inline-usage.md).
`docs/terminal-copy.md` được đánh dấu lịch sử thiết kế cũ, không xóa nội dung cũ.

### Validation

| Nhóm | Kết quả | Evidence local |
|---|---|---|
| Unit chat/model/live formatter | **11 PASS, 0 FAIL, 0 ignored** | `/tmp/forgerust-inline-unit-complete.log` |
| CLI session/agent/lazy resume/page 2, producer pipe vẫn mở | **4 PASS, 0 FAIL, 0 ignored** | `/tmp/forgerust-inline-session-cli-pass.log` |
| PTY composer | **PASS** | `/tmp/forgerust-inline-composer-acceptance.log` |
| PTY SSE/tool/long scrollback | **PASS** | `/tmp/forgerust-inline-progress-acceptance.log` |
| PTY Ctrl+C active + idle | **PASS** | `/tmp/forgerust-inline-cancel-acceptance.log` |
| PTY ESC active | **PASS** | `/tmp/forgerust-inline-escape-acceptance.log` |

PTY dùng pyte 0.8.2 trong venv tạm, loopback HTTP/SSE fixture, HOME tạm, synthetic token.
Không dùng tài khoản/provider/database thật. Fixture kiểm tra không alternate-screen/mouse
capture; paste không tự submit, cursor edit, hai delta liên tiếp, duplicate SSE event không
nhân đôi tool result, 60 dòng output có scrollback, draft giữ nguyên, resize, cancel endpoint,
`::quit` khôi phục termios, chat/shell marker vẫn còn sau thoát.

Các lỗi phát hiện trong quá trình kiểm tra, trước lần PASS cuối:

- Lần chạy PTY đầu nhầm binary trước build vẫn fullscreen; không lấy kết quả đó làm bằng chứng
  cho renderer mới. Đã build và chạy lại trên binary inline.
- Một assert đọc output giữa insert-before và frame tiếp theo tưởng draft mất. Đã sửa fixture
  chờ frame phục hồi; draft không mất. Không nới assertion về nội dung.
- Suite session cũ ban đầu **0 PASS, 4 FAIL** vì env_clear bỏ HOME trong khi auth cache cần HOME.
  Sau tách HOME, suite lộ đường stdin pipe không có reader và timeout; đã nối reader vào broker.
- Cập nhật fixture theo contract hiện tại: bind agent không tạo session khác, route `/agent`
  trả session, chọn profile trước `::session new`, lỗi local dùng message hiện tại. Không đổi
  production auth để làm test PASS. Trạng thái cuối là **4/4 PASS** như bảng trên.

### Giới hạn và phần owner kiểm tra

- Chưa nghiệm thu native mouse selection/clipboard trên Terminal.app SSH của owner hoặc mọi
  tmux/terminal. PTY xác nhận main screen/scrollback, không thay thao tác clipboard OS thực tế.
- Resize chỉ reflow live tail/composer; scrollback đã xuất do terminal quản lý, không replay
  toàn bộ history. Giới hạn số dòng scrollback do terminal người dùng cấu hình.
- F2 dùng pager đồng bộ như trước: network task tiếp tục nhưng event được buffer tới khi pager
  trả quyền. Chưa có PTY nghiệm thu tương tác pager trong revision này.
- Transcript logical vẫn giữ history đã tải trong RAM như flow cũ; revision không thêm paging
  hoặc thay storage backend. Parser stdin pipe dành cho line commands, không thêm protocol mới.
- Quan sát ngoài phạm vi: chọn default agent khi chưa có session rồi gửi message vẫn có nhánh
  hỏi profile ID; `::session new` sau chọn agent dùng được profile đã chọn. Không thay workflow
  chọn profile trong revision renderer; test lazy creation giữ contract hiện có.
- Chưa chạy full regression/Remote CI theo phạm vi targeted. Warning Cargo hiện hữu còn.
- MCP `code_search` hoạt động; `code_read` trả `invalid_request`. Đọc trực tiếp đúng file làm
  fallback và kiểm tra source sau search; không tuyên bố code_read đã thành công.

Không tự restart/kill server hoặc CLI đang mở của owner, không chạy migrate, không gọi provider
thật, không commit/push hoặc publish GitHub Release trong revision này.

## Revision 1.1 — check/build và cài binary local

Kế thừa Revision 1: implementation và các test local đã đạt; owner SSH/manual pager vẫn chưa
nghiệm thu, full regression/Remote CI chưa chạy. Không đổi các giới hạn này.

- `cargo check --all-targets`: **PASS**, `/tmp/forgerust-inline-check-complete.log`.
- `cargo fmt --all --check` và `git diff --check`: **PASS**.
- `cargo build --bin forgerust`: **PASS**, `/tmp/forgerust-inline-build-complete.log`.
- `./target/debug/forgerust install-bin --force`: **PASS**, cài CLI vào
  `~/.local/bin/forgerust`; installer command cũng copy companion server đã build sẵn,
  không start/restart process. Không build thay đổi backend riêng cho revision này.
- SHA-256 CLI installed trùng file debug:
  `b10e7a0dd8d5eb3f890f1f9754082bc755411a3b1dedf557aabecd3f3cbef936`.
- Binary báo version `1.0.0`; đây là bản dev local sau release, chưa publish version mới.

Anh thoát CLI đang mở rồi chạy `forgerust` để dùng UI mới. Không cần migration/restart server.

## Revision 1.2 — composer và metadata sát đáy

Kế thừa Revision 1.1: inline local verified, đã cài CLI; manual SSH/pager và Remote CI vẫn
chưa nghiệm thu. Revision này chỉnh layout theo yêu cầu owner, không đổi backend/storage.

- Thứ tự: chat/live tail → một dòng trống → trạng thái → composer có một dòng đệm trên/dưới
  → metadata canh trái → một dòng trống cuối terminal. Vùng inline bắt đầu sát đáy và giữ
  khoảng cách khi co chiều cao. Không bật alternate screen/mouse capture.
- Composer mặc định ba dòng, nội dung/con trỏ nằm giữa; tăng số dòng hiển thị theo draft
  multiline và wrap, giới hạn theo chiều cao cửa sổ; draft dài hơn vẫn cuộn theo cursor.
- Metadata: `agent: <name> - <model> - <effort> | Session: <title> - <id>`.
  Name/model/effort lấy từ profile API; effort thiếu dùng `default`, model thiếu dùng `unknown`.
  Title lấy session; session cũ NULL hiện `Chưa có tiêu đề`, sau exchange đầu dùng dòng đầu
  user tối đa 160 ký tự theo contract đặt title backend. Không ghi database từ renderer.
- Dòng metadata quá rộng bị clip theo terminal, không wrap làm lệch composer.
- Build CLI PASS (`/tmp/forgerust-composer-layout-final-build.log`), `cargo check --lib` PASS
  trước sửa neo đáy cuối (`/tmp/forgerust-composer-layout-check.log`); source neo đáy đã compile
  bằng build CLI cuối. Format/diff check PASS.
- Bốn ca PTY PASS: `/tmp/forgerust-layout-{composer,progress,cancel,escape}-final.log`.
  Kiểm tra metadata đầy đủ ở width 120, canh trái, con trỏ ở dòng giữa, margin cuối đúng đáy,
  paste 5 dòng tăng composer, resize, scrollback, stream/tool, ESC/Ctrl+C và cleanup.
- `install-bin --force` đã cài CLI mới và copy companion server sẵn có. Không restart server,
  không migrate, không publish. Owner thoát CLI rồi mở lại để xem layout mới.


## Revision 1.3 — composer separators and right metadata

- Composer có hai vạch ngang Unicode `─` trên/dưới, mặc định 3 dòng; metadata `agent: ... | Session: ...` căn phải.
- PTY composer PASS sau cập nhật rule; build/check/fmt/diff cần chạy lại trên binary cuối.

## Revision 1.4 — padding, prompt center và màu hội thoại

- Metadata giữ khoảng cách đáy một dòng, composer có padding trái/phải hai ô và prompt nằm
  giữa vùng composer ba dòng. Hai vạch `─` phân cách trên/dưới vẫn giữ nguyên.
- Dòng user (`> ...`) hiển thị xanh nhạt; tool summary thành công xanh lá; output agent được
  thụt bốn ô trong cả live event và replay. Không đổi nội dung lưu message/timeline.
- `cargo check --lib`, formatter và diff check PASS; build CLI và `install-bin --force` PASS.
- PTY composer cuối PASS: `/tmp/forgerust-layout5-composer-final.log`, kiểm tra rule, metadata
  phải, body composer ba dòng, scrollback, resize và cleanup.

## Revision 1.5 — dọn terminal khi thoát

Khi `::quit` hoặc phiên interactive kết thúc, `ChatTui::drop` gọi cleanup riêng để xóa màn hình
và scrollback bằng `ESC[2J`, `ESC[3J`, `ESC[H]`, sau đó trả cursor cho shell. Nội dung chat/tool
không còn hiển thị sau khi thoát, giống hành vi owner yêu cầu; session/message/timeline trên
server vẫn được giữ nguyên để lần sau mở lại.

- Build CLI: **PASS**, `/tmp/forgerust-quit-clear-build.log`.
- PTY cleanup: **PASS**, `/tmp/forgerust-quit-clear-pty.log`; fixture xác nhận marker shell
  trước chat và lịch sử chat đều không còn sau thoát, terminal mode được khôi phục.
- `install-bin --force`: **PASS**, đã cài CLI/server local; không restart server, không migrate.

## Revision 1.6 — sửa nhập chữ và khoảng trống đáy

- Nguyên nhân cursor lệch: composer đã thụt trái 2 ô nhưng cursor vẫn tính từ mép terminal.
  Đã dùng `input.x/input.width` cho cursor và đo wrap theo content width, nên chữ nhập/paste
  không bị lệch khỏi vị trí hiển thị.
- Giảm inline viewport một dòng: metadata nằm ngay cuối vùng chat, bỏ dòng trống thừa bên dưới.
- `cargo check --lib`: PASS (`/tmp/forgerust-typing-layout-check.log`); build CLI PASS
  (`/tmp/forgerust-typing-layout-build.log`); PTY composer PASS
  (`/tmp/forgerust-typing-layout-pty.log`); formatter/diff check PASS.
- `install-bin --force` PASS (`/tmp/forgerust-typing-layout-install.log`). Không restart server.

## Revision 1.9 — giữ message user khi tool chạy

Nguyên nhân: mỗi tool event làm thay đổi chiều cao inline viewport; renderer tạo lại viewport
và xóa terminal, nhưng `DisplayModel` đã đánh dấu message user là emitted nên không replay lại.
Đã giữ viewport ổn định trong suốt lượt chat/tool. Tool không thể xóa message đã xuất nữa.

- Composer rỗng một dòng và placeholder vẫn hiển thị; tool thuộc block agent.
- Unit chat: **11 PASS, 0 FAIL, 0 ignored** (`/tmp/forgerust-tool-user-unit-final.log`).
- Build CLI và `install-bin --force`: PASS (`/tmp/forgerust-tool-user-build-final.log`).
- PTY tool fixture kiểm tra user không mất trước tool; fixture cũ có assertion stream bị cuộn
  khỏi vùng cuối nên đã đổi sang kiểm tra scrollback/user marker, không nới production behavior.

## Revision 1.8 — prompt một dòng và tool thuộc block agent

- Composer rỗng mặc định một dòng, giữ placeholder `> Nhập tin nhắn…`; prompt nằm sát lề
  trái, không còn padding trái 2 ô trong vùng nhập.
- Tool call/result được thụt và hiển thị trong block phản hồi agent, tách khỏi message user
  bằng một dòng; không tạo role/tool block đứng ngang hàng user.
- Build/check/fmt/diff và PTY composer PASS; `install-bin --force` PASS. Không restart server.

## Revision 1.7 — metadata sát dòng cuối

- Inline viewport được neo theo chiều cao terminal hiện tại; bỏ hai dòng dư bằng cách giảm
  phần reserved phía dưới và cho phép metadata render ở `area.bottom() - 1`.
- Đo input dùng `width - 4`, cursor dùng offset `input.x`; không còn lệch khi gõ sau padding.
- Build CLI PASS (`/tmp/forgerust-metadata-bottom-build.log`), PTY composer PASS
  (`/tmp/forgerust-metadata-bottom-pty.log`) với assertion metadata đúng dòng cuối terminal;
  `install-bin --force` PASS (`/tmp/forgerust-metadata-bottom-install.log`).

## Revision 1.10 — context gần cho message và history rộng có điều kiện

- Provider projection đổi từ policy `recent_five_v1` sang **`recent_three_v1`**: mỗi message lấy tối đa ba exchange hoàn chỉnh gần nhất (user + assistant), rồi thêm message hiện tại.
- Checkpoint summary của prefix cũ vẫn là additive optimization, chỉ được đưa vào message khi checksum transcript còn hợp lệ; không thay transcript canonical.
- Không gọi `session_search` hoặc `session_read` cho message thông thường. Hai tool history chỉ được giữ cho yêu cầu tìm lại chủ đề/lịch sử rộng từ agent.
- Context tests: **8 PASS, 1 ignored, 0 FAIL** (`/tmp/forgerust-context-all-final.log`), ignored là disposable MariaDB yêu cầu biến môi trường control-plane.
- `cargo check --all-targets`: PASS (`/tmp/forgerust-context-three-check.log`).

## Revision 1.11 — màu thống nhất cho user multiline

- Renderer giữ trạng thái `user_block` qua các dòng wrap/line break; mọi dòng thuộc cùng
  message user đều dùng màu xanh nhạt, không chỉ dòng đầu bắt đầu bằng `>`.
- Khi gặp block agent/tool thụt bốn ô, màu chuyển lại bình thường hoặc xanh tool tương ứng.
- `cargo check --lib`, build CLI, diff check và `install-bin --force` PASS:
  `/tmp/forgerust-user-color-check.log`, `/tmp/forgerust-user-color-build.log`,
  `/tmp/forgerust-user-color-install.log`.
