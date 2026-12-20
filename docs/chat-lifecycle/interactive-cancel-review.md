# Interactive cancellation review — agent đang chạy

Ngày review: 2026-12-17

## Kết luận

Luồng hiện tại chưa đáp ứng yêu cầu:

- đang chạy agent phải hủy được bằng `Ctrl+C`;
- `ESC` phải hủy được nếu đã quảng bá tính năng này;
- text người dùng gõ trong lúc agent chạy không được bị nuốt;
- lệnh `::...` không được gửi nhầm cho agent và phải còn nguyên để xử lý ở prompt kế tiếp.

Trạng thái review: **BLOCKED — chưa có bằng chứng end-to-end cho input/cancel**.

## Bằng chứng source

`src/cli/commands/chat_session/live_wait.rs` hiện có:

```rust
let interactive = io::stdin().is_terminal() && io::stdout().is_terminal();
let _keyboard = Keyboard(false);
```

`Keyboard(false)` không bật hoặc khôi phục raw mode. `stop(_interactive)` cũng bỏ qua tham số và chỉ chờ:

```rust
tokio::signal::ctrl_c().await?;
```

Không có nhánh `KeyCode::Esc`, không có `crossterm::event::poll/read` trong `live_wait`, và không có input broker chuyển phím từ một reader duy nhất đến composer/waiter.

Do đó:

1. `Ctrl+C` có đường tín hiệu OS, nhưng chưa chứng minh request cancel và terminal cleanup trong CLI thật.
2. `ESC` hiện không thể hủy lượt đang chạy.
3. Không được thêm một task gọi `event::read()` cạnh `prompt_raw`; task đó sẽ tranh quyền đọc stdin và có thể nuốt ký tự thường, paste, hoặc dòng bắt đầu bằng `::`.
4. Chỉ bật raw mode trong `live_wait` rồi đọc từng phím cũng không đủ: nếu không có một bộ đệm/parser duy nhất, text người dùng gõ sẽ bị waiter tiêu thụ.

## Yêu cầu sửa

### 1. Chọn một kiến trúc input duy nhất

Có hai phương án hợp lệ; coder phải chọn một và ghi rõ trong report.

#### Phương án A — input broker duy nhất (khuyến nghị)

Tạo một reader duy nhất sở hữu terminal input trong suốt phiên interactive. Reader phân loại:

- `Cancel` cho `Ctrl+C` và `ESC` khi agent đang chạy;
- `Line` cho Enter và nội dung composer;
- `Command` là line bắt đầu bằng `::`, được giữ lại cho vòng prompt tiếp theo;
- `Paste`, `Resize`, và các phím composer khác.

`prompt_raw` và `live_wait` không được tự đọc stdin riêng. Chúng nhận event từ broker qua channel. Khi agent đang chạy:

- `ESC`/`Ctrl+C` gửi cancel signal;
- ký tự thường được đưa vào buffer composer hoặc pending line;
- `::...` không được gửi upstream;
- sau khi request kết thúc hoặc bị hủy, pending input được đưa lại cho prompt xử lý đúng whitelist.

Broker phải có owner/lifecycle rõ ràng và dừng sạch khi `TerminalUi` drop.

#### Phương án B — chỉ hỗ trợ Ctrl+C trong canonical mode

Nếu chưa triển khai input broker, phải bỏ claim ESC. Giữ canonical mode để terminal tự buffer text/lệnh; chỉ dùng `tokio::signal::ctrl_c()` cho hủy. UI phải nói rõ:

```text
Ctrl+C hủy lượt hiện tại. ESC chưa được hỗ trợ trong phiên bản này.
```

Không được giả vờ hỗ trợ ESC bằng cách đọc stdin cạnh tranh.

### 2. Hủy phải là cancel request, không chỉ đổi UI

Khi nhận `Ctrl+C` hoặc `ESC`:

1. dừng render/progress polling;
2. gửi đúng endpoint cancel với `project_id`, `session_id`, và `request_id` của lượt hiện tại;
3. chờ bounded acknowledgement;
4. nếu chưa xác nhận, giữ trạng thái `pending/unknown` và không cho retry mù;
5. chờ hoặc reconcile response gốc theo policy hiện có;
6. khôi phục terminal và trả quyền nhập cho composer.

Cancel phải idempotent. Không hủy session/project khác. Không gửi token hoặc raw payload ra output.

### 3. Bảo toàn input

Phải chứng minh các case sau:

- đang chạy agent, gõ `hello` rồi `Ctrl+C`: `hello` còn nguyên ở prompt kế tiếp;
- đang chạy agent, gõ `::session list` rồi `Ctrl+C`: command được xử lý local sau khi lượt kết thúc, không gửi agent;
- đang chạy agent, nhấn `ESC`: request bị cancel; text đã buffer không mất;
- paste nhiều dòng không tạo request ngoài ý muốn;
- `Ctrl+C` ở composer trước khi gửi chỉ hủy chỉnh sửa dòng, không cancel request không tồn tại;
- EOF/terminal resize không làm kẹt waiter hoặc để raw mode bật.

Không dùng test chỉ gọi helper nội bộ để thay thế test PTY thật.

## Test bắt buộc

Ưu tiên một test PTY thật cho binary CLI, với server loopback disposable:

1. start server fake có endpoint message/progress/cancel;
2. start `forgerust chat` trong PTY;
3. gửi message làm request giữ lâu;
4. gửi `Ctrl+C`, kiểm tra cancel request đúng `request_id`;
5. kiểm tra terminal trở lại usable và process không còn raw mode;
6. nhập một `::command` sau đó, kiểm tra command chạy local;
7. lặp lại với `ESC` nếu chọn phương án A;
8. kiểm tra không còn child/task do test khởi động.

Nếu môi trường CI không có PTY, phải có test contract bổ sung và đánh dấu PTY acceptance là **UNCONFIRMED**, không báo PASS.

## Nghiệm thu live chat và timeline

Sau khi input/cancel đã được kiểm tra offline, phải chạy nghiệm thu thật bằng CLI:

```text
forgerust chat --project-id 10
```

Gửi một yêu cầu chắc chắn cần `file_read`. Kiểm tra trên màn hình:

- user message xuất hiện ngay sau khi gửi;
- event assistant/text không bị lặp;
- `tool_use`/tên tool, path và `tool_result` nằm đúng cột hoặc đúng loại event;
- path thuộc project đã bind, không đọc ngoài project;
- cùng một event không xuất hiện hai lần khi progress và timeline cùng cập nhật;
- request kết thúc với trạng thái terminal rõ ràng.

Sau đó nhập:

```text
::quit
```

Kiểm tra `::quit` là command local, không tạo message mới, không tạo provider request mới, và không thêm event giả vào timeline. Mở lại chat/session để xác nhận timeline vẫn canonical, không lặp event tool/result.

### Kiểm tra cursor events bằng HTTP

Cursor chỉ đọc tiếp event, không phải gửi message mới. Dùng route:

```text
GET /api/admin/chat/sessions/<session_id>/events?project_id=<project_id>&request_id=<request_id>&after=<next_after>&snapshot=<snapshot>
```

Các invariant bắt buộc:

1. `project_id`, `session_id`, và `request_id` phải cùng thuộc actor/project được authorize.
2. `after` chỉ làm bộ lọc tiếp tục (`session_sequence > after`); không được khởi động agent, provider request, tool, hoặc mutation message.
3. `snapshot` phải được kiểm tra theo contract hiện có; snapshot sai hoặc hết hạn phải fail closed, không fallback sang project/session khác.
4. Các event trả về phải giữ canonical order và không trùng `event_id`.
5. Gọi lại cùng cursor phải idempotent; không phát sinh message/request/event mới.
6. Cursor tiếp theo phải tăng đơn điệu và không được bỏ qua `tool_use` hoặc `tool_result`.
7. Response không được chứa token, raw prompt, secret, raw tool arguments, hoặc private project data ngoài phạm vi actor được phép.

Trong server code hiện tại, `events` truyền `project_id`, `request_id`, `after`, `snapshot` vào `events_page`; projection lọc theo `session_sequence > after` và deduplicate theo `event_id`. Coder phải giữ các invariant này khi sửa input/cancel.

### Live acceptance matrix

```text
CLI starts with project selector: PASS / FAIL
user message appears immediately: PASS / FAIL
file_read tool/path/result rendered once: PASS / FAIL
no duplicate timeline events: PASS / FAIL
cursor reads only after=<next_after>: PASS / FAIL
cursor creates no message/provider request: PASS / FAIL
::quit is local and creates no message: PASS / FAIL
reopen preserves canonical timeline: PASS / FAIL
project isolation: PASS / FAIL
```

## Không được làm

- Không thêm reader nền thứ hai gọi `stdin.read`, `crossterm::event::read`, hoặc `poll` cạnh `prompt_raw`.
- Không bật raw mode trong khi chờ agent nếu chưa chuyển toàn bộ input sang broker.
- Không đọc/nuốt phím thường để chỉ bắt ESC.
- Không tự gửi mọi dòng bắt đầu bằng `::` cho agent.
- Không dừng process không do CLI/test khởi động.
- Không thay đổi transport provider hoặc session/project authorization để sửa lỗi terminal.

## Validation report phải ghi

```text
Ctrl+C cancel: PASS / FAIL / UNCONFIRMED
ESC cancel: PASS / FAIL / UNCONFIRMED / NOT SUPPORTED
ordinary text preservation: PASS / FAIL / UNCONFIRMED
::command preservation: PASS / FAIL / UNCONFIRMED
terminal restoration: PASS / FAIL / UNCONFIRMED
PTY acceptance: PASS / FAIL / UNCONFIRMED
```

Nếu chọn phương án B, trạng thái đúng là:

```text
Ctrl+C cancel: UNCONFIRMED cho tới khi có PTY evidence
ESC cancel: NOT SUPPORTED
input preservation: PASS chỉ khi có test canonical-mode tương ứng
```
