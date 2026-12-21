# Kế hoạch Native Copy View cho Chat TUI

> Lịch sử thiết kế alternate-screen. Chat inline hiện thay hướng này: dùng scrollback/selection
> native mặc định; F2 chỉ còn là pager transcript tùy chọn. Xem
> [terminal-inline-plan.md](chat-lifecycle/terminal-inline-plan.md) và
> [hướng dẫn inline](chat-lifecycle/terminal-inline-usage.md). Các mục bên dưới giữ làm lịch sử,
> không phải contract của renderer inline mới.

## Mục tiêu

Cho phép người dùng dùng native selection của Terminal.app trên macOS để quét chuột và copy toàn bộ transcript, kể cả nội dung nằm ngoài viewport TUI, mà không cần OSC 52 hay cài clipboard utility trên Ubuntu Server.

Giữ nguyên:

- composer multiline và cursor;
- agent chạy nền;
- session/timeline lifecycle;
- history loading và scroll hiện tại;
- `InputBroker` là terminal event reader duy nhất;
- ratatui renderer trong chế độ làm việc bình thường.

Không rewrite toàn bộ TUI. Chỉ thêm một modal terminal view tạm thời.

## Vấn đề hiện tại

TUI đang render trong alternate screen. Transcript cũ chỉ nằm trong state của ứng dụng và viewport hiện tại; Terminal.app không nhìn thấy phần đó trong native scrollback. Khi mouse capture bật, Terminal.app cũng không nhận drag để chọn text.

Copy nội bộ qua OSC 52 không phù hợp với môi trường Terminal.app/SSH hiện tại. Vì vậy giải pháp được chọn là tạm rời TUI, in snapshot transcript vào terminal scrollback thật, rồi để Terminal.app tự xử lý mouse selection và clipboard.

## State machine

Thêm trạng thái cấp TUI:

```rust
enum ChatViewMode {
    Interactive,
    NativeCopy,
}
```

### Interactive

- alternate screen bật;
- raw mode bật;
- mouse capture bật;
- ratatui render bình thường;
- composer hoạt động;
- `InputBroker` chuyển keyboard/mouse cho TUI.

### NativeCopy

- alternate screen đã tạm rời;
- mouse capture tắt;
- toàn bộ snapshot transcript đã được in vào terminal scrollback thật;
- không render ratatui;
- không gọi `ui.mouse(...)`;
- mouse drag và chuột phải do Terminal.app xử lý;
- agent vẫn chạy nền, nhưng output mới không được append vào copy view;
- `Esc` hoặc `Ctrl+F2` quay lại TUI.

Điểm quan trọng: khi NativeCopy đang mở, event loop không được redraw TUI, vì redraw có thể xóa hoặc phá native selection của Terminal.app.

## Keymap

### Chuyển vào Native Copy View

Ưu tiên hỗ trợ:

```text
Ctrl+F2
```

Có thể hỗ trợ thêm `F2` khi terminal gửi được function key:

```rust
KeyCode::F(2) if modifiers.is_empty()
    || modifiers == KeyModifiers::CONTROL
```

Khi đang `Interactive`:

```text
Ctrl+F2/F2 → suspend TUI → in snapshot → NativeCopy
```

### Trong NativeCopy

```text
chuột trái kéo      → Terminal.app native selection
chuột phải          → menu native Copy/Paste
Cmd+C trên Mac      → copy native
Esc                 → quay lại TUI
Ctrl+F2             → quay lại TUI
```

Không dùng `Ctrl+C` để copy nội bộ và cũng không dùng `Ctrl+C` để hủy agent trong NativeCopy. Trên Unix, `Ctrl+C` có thể là interrupt; copy native trên Mac dùng `Cmd+C` hoặc menu chuột phải.

### Ngoài NativeCopy

`Esc` giữ semantics hiện tại của ứng dụng: nếu agent đang chạy thì hủy request; nếu không thì không làm gì. `Ctrl+C` không được dùng để hủy agent nếu keymap mới đã chuyển cancel sang `Esc`.

## Terminal lifecycle

Không dùng `restore_terminal()` cho cả suspend và shutdown. Tách rõ:

```rust
fn suspend_tui_terminal(...) -> io::Result<()>
fn resume_tui_terminal(...) -> io::Result<()>
fn restore_terminal(...) -> io::Result<()>
```

### Suspend

Thứ tự đề xuất:

```text
flush ratatui/stdout
→ disable mouse capture
→ leave alternate screen
→ disable raw mode nếu không cần đọc phím
→ in native copy view
→ flush stdout
```

Không drop `ChatTui`, không tạo TUI mới và không reset composer/session state.

### Resume

```text
kết thúc native copy input
→ clear/reset vùng terminal nếu cần
→ enter alternate screen
→ enable raw mode
→ enable mouse capture
→ tạo lại/khôi phục ratatui Terminal backend
→ render frame mới nhất
→ chuyển về Interactive
```

Các transition cần idempotent, tránh disable/enable hoặc leave/enter hai lần. Có thể theo dõi trạng thái bằng:

```rust
struct TerminalState {
    alternate_screen: bool,
    raw_mode: bool,
    mouse_capture: bool,
}
```

## Native transcript snapshot

Tạo hàm riêng, không lấy text từ frame ratatui:

```rust
impl ChatTui {
    fn native_copy_text(&self) -> String
}
```

Hàm này phải dựng plain text từ toàn bộ history đã load:

- user message;
- assistant message;
- tool call/result;
- status/footer;
- blank-line separation;
- multiline message;
- Unicode tiếng Việt, emoji và code.

Không dùng `draw_frame()` để tạo snapshot, vì `Frame` chỉ render vào viewport hiện tại và không đưa toàn bộ history vào scrollback.

Khi in ra terminal thật:

```rust
write!(stdout, "{snapshot}")?;
stdout.flush()?;
```

Mỗi dòng cần có newline rõ ràng; có thể dùng `\r\n` để tương thích terminal. Không gửi OSC 52.

### History pagination

`native_copy_text()` chỉ có thể in dữ liệu đang nằm trong memory. Cần chọn policy rõ ràng:

1. Tốt nhất: trước khi suspend, load hết các page history cũ rồi mới in.
2. Nếu chưa load hết được: in phần đã load và hiển thị cảnh báo rõ ràng:

```text
Copy view contains loaded history only.
Return to TUI and load older history before copying again.
```

Không được tuyên bố “full transcript” nếu timeline pagination chưa hoàn tất.

## Agent đang chạy

Agent vẫn tiếp tục chạy nền khi NativeCopy mở:

- request/task không bị cancel;
- timeline mới vẫn cập nhật vào state/backend;
- không render output mới vào terminal native copy view;
- không append text làm phá selection của người dùng;
- khi resume, TUI render trạng thái mới nhất.

Có thể in hướng dẫn tĩnh trước snapshot:

```text
[NATIVE COPY VIEW]
Drag to select text, then use the terminal's Copy action.
Press Esc or Ctrl+F2 to return to chat.
```

Không in thêm live output sau khi view đã mở.

## InputBroker

`InputBroker` vẫn là terminal event reader duy nhất. Không tạo reader thứ hai.

Trong `Interactive`, broker chuyển event bình thường cho event loop/TUI.

Trong `NativeCopy`, broker chỉ cần chuyển các key dùng để resume (`Esc`, `Ctrl+F2`) hoặc event loop có thể dùng một routing mode riêng:

```rust
enum InputRouting {
    Tui,
    NativeCopy,
}
```

Trong NativeCopy:

- không gọi `ui.mouse(event)`;
- không phản hồi mouse drag bằng ratatui;
- không redraw khi nhận mouse event;
- chỉ xử lý phím resume.

Cần xác nhận crossterm/terminal behavior thực tế: mouse capture phải tắt để Terminal.app nhận drag. Việc broker đọc mouse event không được làm mất native selection.

## State cần bảo toàn

Không khởi tạo lại `ChatTui` khi resume. State hiện tại phải giữ nguyên:

```text
composer text
composer cursor byte offset
composer scroll offset
transcript viewport position
follow-bottom flag
agent/session metadata
loaded history
active request/task state
```

Có thể lưu snapshot nhỏ trước suspend nếu cần:

```rust
struct SuspendedTuiState {
    composer_cursor: usize,
    composer_scroll: usize,
    viewport_top: usize,
    follow_bottom: bool,
}
```

Nhưng state chính vẫn nằm trong cùng `ChatTui` instance.

## Loại bỏ hướng OSC 52/internal selection

Sau khi Native Copy View hoạt động, loại bỏ hoặc vô hiệu hóa các phần không còn dùng:

- `TextSelection` nội bộ;
- highlight selection trong ratatui;
- auto-scroll selection;
- `copy_selection()`;
- encoder/gửi OSC 52;
- `Ctrl+C` copy nội bộ.

Giữ code chỉ khi có giá trị cho một backend khác trong tương lai; nếu không, xóa để tránh hai cơ chế copy mâu thuẫn.

## Cleanup và lỗi

Phải xử lý an toàn khi:

- `Esc` trong NativeCopy;
- `Ctrl+F2` trong NativeCopy;
- agent hoàn tất hoặc lỗi trong NativeCopy;
- user thoát app;
- panic;
- terminal resize;
- SSH disconnect;
- resume thất bại;
- app kết thúc khi đang ở NativeCopy.

`restore_terminal()` cuối cùng phải đưa terminal về trạng thái sạch, nhưng không được giả định app hiện đang ở alternate screen/raw mode. Các thao tác cleanup cần kiểm tra state hoặc có tính idempotent.

Nếu suspend/resume lỗi, ưu tiên khôi phục terminal trước khi trả lỗi để không bỏ lại terminal ở raw mode hoặc alternate screen không mong muốn.

## Test plan

### Unit tests

- `native_copy_text()` với transcript rỗng;
- user message multiline;
- assistant message multiline;
- tool call và tool result;
- Unicode tiếng Việt/emoji/CJK;
- footer elapsed/metadata;
- trailing newline;
- history có nhiều page đã load;
- composer và cursor không bị thay đổi khi tạo snapshot.

### State tests

```text
Interactive → NativeCopy
NativeCopy → Interactive
```

Xác nhận:

- composer text giữ nguyên;
- cursor giữ nguyên;
- viewport giữ nguyên;
- active agent không bị cancel;
- output không bị duplicate;
- NativeCopy không render ratatui.

### Manual PTY acceptance

Chạy đúng binary debug qua SSH trực tiếp ngoài tmux:

```text
Ctrl+F2
→ thấy plain transcript trong terminal scrollback thật
→ kéo chuột qua nhiều màn hình
→ chuột phải → Copy
→ Cmd+V trên Mac
→ Esc
→ composer trở lại với nội dung/cursor cũ
```

Kiểm tra riêng khi agent đang chạy:

```text
Ctrl+F2 trong lúc chờ response
→ native view không bị output live phá selection
→ Esc
→ TUI hiển thị response mới nhất
```

## Trình tự triển khai

1. Tách `suspend_tui_terminal()` và `resume_tui_terminal()` khỏi cleanup cuối app.
2. Thêm `ChatViewMode` và transition state.
3. Implement `native_copy_text()` từ logical transcript.
4. Implement snapshot/history-loaded policy.
5. Implement NativeCopy terminal rendering.
6. Chặn ratatui redraw khi NativeCopy.
7. Routing `InputBroker` cho `Esc`/`Ctrl+F2` và bỏ mouse handling nội bộ trong mode này.
8. Resume alternate screen, raw mode, mouse capture và redraw.
9. Bảo toàn composer/cursor/viewport/agent state.
10. Loại bỏ hoặc vô hiệu hóa OSC 52 và internal selection cũ.
11. Đồng bộ tests/call sites.
12. Chạy `cargo fmt`, build và manual PTY acceptance.

## Acceptance criteria

Hoàn thành khi:

- `Ctrl+F2` mở được Native Copy View;
- transcript xuất hiện trong terminal scrollback thật;
- Terminal.app native selection kéo được bằng chuột;
- chuột phải hoặc `Cmd+C` copy được;
- copy được nội dung nằm ngoài viewport TUI;
- không cần OSC 52;
- không cần cài package clipboard trên Ubuntu;
- composer/state không mất khi quay lại;
- `Esc`/`Ctrl+F2` resume được TUI;
- agent đang chạy không bị hủy;
- output live không phá native selection;
- terminal được cleanup sạch khi app thoát hoặc gặp lỗi.

## Phạm vi không làm trong kế hoạch này

- Không rewrite toàn bộ chat TUI.
- Không thay đổi chat lifecycle/session history contract.
- Không thay đổi provider transport.
- Không gọi `pbcopy` từ Ubuntu.
- Không phụ thuộc OSC 52.
- Không tạo clipboard helper bắt buộc trên Mac.
