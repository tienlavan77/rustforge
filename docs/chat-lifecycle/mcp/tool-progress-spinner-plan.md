# Kế hoạch hiển thị trạng thái tool đang chạy

Ngày: 2026-12-19. Trạng thái: **PLAN — chưa code**.

## 1. Mục tiêu

Trong lúc agent đang thực hiện tool, CLI hiển thị một dòng trạng thái có spinner giống trạng thái “agent đang làm việc”. Khi tool trả kết quả hoặc lỗi, spinner được thay bằng dòng kết quả tương ứng. Spinner chỉ là presentation runtime; không ghi vào transcript, timeline hoặc database.

Ví dụ:

```text
⠋ Đang gọi code_search
  tìm: "ChatSessionService"
```

Sau khi hoàn tất:

```text
✓ code_search · 4 kết quả · 0.42s
```

Nếu lỗi:

```text
✗ code_search · CONFLICT · 0.42s
```

## 2. Hiện trạng đã kiểm tra

- `live_wait.rs::progress_loop` đang poll progress và phát `LiveEvent::Output`.
- `event_text` đã format `ToolCall` thành “Đang gọi <tool>” và `ToolResult` thành `✓/✗ <summary>`.
- CLI renderer hiện nhận output text nhưng chưa có trạng thái riêng cho tool đang active và chưa có timer/frame spinner.
- Timeline vẫn là nguồn sự thật; spinner không được persist và không được replay khi mở lại session.
- Polling hiện tại vẫn được giữ; SSE không phải dependency của spinner.

## 3. Thiết kế

### 3.1 Runtime state

Thêm state presentation trong renderer:

- `active_tool`: tool name, path/query summary, start time, frame index;
- `spinner_frame`: lấy từ một mảng ký tự Unicode cố định;
- `last_rendered_line_width`: dùng để xóa sạch dòng cũ khi thay trạng thái;
- `finished_tools`: dedupe theo `event_id`.

State chỉ sống trong process CLI và bị xóa khi lượt kết thúc, lỗi, cancel hoặc disconnect.

### 3.2 Event mapping

- Nhận `ToolCall` mới: tạo/cập nhật `active_tool`, bắt đầu spinner.
- Nhận `ToolResult`: dừng spinner, tính elapsed, render `✓` hoặc `✗`, rồi xóa `active_tool`.
- Nhận `AssistantText`: dừng spinner còn sót trước khi in câu trả lời.
- Nhận `TurnStatus` completed/failed/cancelled: dừng spinner và để renderer hiện trạng thái lượt.
- Event trùng `event_id`: bỏ qua, không reset spinner hoặc render lại.

### 3.3 Terminal rendering

Sửa renderer CLI trong `live_wait.rs`/`output.rs` hoặc lớp TUI tương ứng:

- một task/tick nhẹ cập nhật frame khoảng 80–120 ms;
- dùng CR + clear-line để thay đúng dòng spinner, không làm lệch cột chat;
- spinner nằm ở vùng progress phía trên composer, không chèn vào transcript;
- không xóa nội dung user/agent đã render;
- terminal non-interactive/pipe mode không dùng animation, chỉ in một dòng `Đang gọi ...` ổn định;
- khi ESC/Ctrl+C, thay spinner bằng `Đang yêu cầu dừng lượt...`, sau đó hiển thị `CANCELLED` hoặc `UNCONFIRMED` theo kết quả thật.

### 3.4 Safety và bounds

- Chỉ hiển thị tool name và summary/path đã redacted/bounded.
- Không hiển thị raw arguments, file body, API key hoặc provider payload.
- Giới hạn summary tối đa theo output contract hiện có.
- Một thời điểm chỉ có một spinner cho tool active của lượt hiện tại; nếu event đến xen kẽ, giữ thứ tự timeline và đóng spinner cũ trước tool mới.

## 4. Trình tự triển khai

1. Thêm model presentation `ToolProgressState` và các hàm start/finish/cancel.
2. Đổi `LiveEvent` để truyền event metadata cần cho spinner mà không đưa raw payload vào renderer.
3. Nối `progress_loop` vào state machine: `ToolCall` start, `ToolResult` finish, error/cancel cleanup.
4. Thêm ticker render frame cho interactive terminal; giữ output tĩnh khi pipe.
5. Đảm bảo final answer/turn status luôn dừng spinner trước khi in.
6. Thêm dedupe và terminal-width/Unicode tests.
7. Chạy PTY test với tool delay, tool success, tool failure, nhiều tool nối tiếp, ESC/Ctrl+C và `::quit`.

## 5. File dự kiến thay đổi

- `src/cli/commands/chat_session/live_wait.rs`: event mapping, state và ticker.
- `src/cli/commands/chat_session/output.rs` hoặc `tui.rs`: clear-line, width, spinner frame và layout progress.
- `tests/support/chat_progress_pty.py`: fixture delay và assertion spinner.
- `tests/chat_sessions_cli.rs` hoặc test module CLI: state/dedupe/cancel.
- `docs/chat-lifecycle/mcp/mcp-step-4-rp.md`: evidence sau khi code.

Không thay đổi database schema, timeline schema, provider transport, MCP tool catalog hoặc SSE contract trong nhiệm vụ spinner này.

## 6. Kiểm thử dự kiến

```bash
cargo fmt --all --check
cargo test --lib cli::commands::chat_session -- --test-threads=1
cargo test --test chat_sessions_cli -- --test-threads=1
python3 tests/support/chat_progress_pty.py target/debug/forgerust
```

Acceptance chỉ đạt khi spinner xuất hiện trong lúc tool đang chạy, biến mất khi tool kết thúc, không duplicate, không làm mất tin nhắn user/agent, không lệch layout, và cleanup đúng khi ESC/Ctrl+C/quit.

## 7. Quy tắc hiển thị rút gọn

Progress chỉ mô tả tool đang làm gì và kết quả tổng quát; không dùng progress để
hiển thị toàn bộ output của tool.

| Tool | Khi đang chạy | Khi hoàn tất |
| --- | --- | --- |
| `file_read` | `Đang đọc README.md` | `✓ README.md · lines 1–12 · 333 bytes` |
| `code_read` | `Đang đọc symbol ChatSessionService` | `✓ code_read · src/.../service.rs · lines 26–38` |
| `code_search` | `Đang tìm ChatSessionService` | `✓ code_search · 4 kết quả` |
| `code_grep` | `Đang grep pattern trong src/...` | `✓ code_grep · 12 matches · 3 files` |
| `skills_discover` | `Đang tìm skill Rust` | `✓ skills_discover · 3 skills` |
| `skills_load` | `Đang nạp skill rust-best-practices` | `✓ skills_load · loaded · revision rN` |
| `write_file`/`edit_file` | `Đang stage thay đổi README.md` | `✓ staged · README.md · generation 2` |
| `edit_diff` | `Đang tạo diff` | `✓ diff · 2 files · 18 lines` |
| `edit_commit` | `Đang commit workspace` | `✓ committed · 2 files · receipt recorded` |

Quy tắc chung:

- Không hiển thị toàn bộ file body, diff, search matches, tool arguments hoặc
  provider payload trong progress.
- Path dài được rút gọn ở giữa, giữ phần đầu thư mục hữu ích và basename; giới
  hạn chiều rộng theo terminal.
- Summary bị giới hạn số ký tự và số dòng; phần đầy đủ chỉ xem qua timeline,
  `file_read`, `tool_detail` hoặc result reference theo quyền hiện có.
- Secret, credential, token, `.env` content và raw error body luôn bị redacted.
- Spinner chỉ thay đổi frame ở cùng một dòng; khi hoàn tất, dòng spinner được
  thay bằng summary một dòng rồi mới render câu trả lời agent.

## 8. Hiển thị hoạt động cụ thể của tool

Dòng trạng thái phải cho biết **hành động** và **đối tượng đang xử lý**, không chỉ
in tên tool. Format chuẩn:

```text
<spinner> <động từ> <mục tiêu rút gọn> [· tiến độ bounded]
```

Ví dụ:

```text
⠋ Đang tìm code · "ChatSessionService" · trong src/modules/
⠋ Đang đọc file · src/modules/chat_sessions/service.rs · lines 26–38
⠋ Đang grep · "edit_review" · 5 files
⠋ Đang tìm skill · Rust backend · project + global
⠋ Đang nạp skill · rust-best-practices · revision r3
⠋ Đang mở workspace chỉnh sửa
⠋ Đang stage file · README.md
⠋ Đang tạo diff · 2 files
⠋ Đang kiểm tra fingerprint · workspace hiện tại
⠋ Đang commit workspace · 2 files
```

### Mapping mục tiêu

- `code_search`: lấy `query`, `path`, `language`, `kind`; hiển thị query đã
  truncate và root tương đối.
- `code_grep`: lấy pattern đã redacted, path/glob và trạng thái multiline nếu có;
  không hiển thị payload regex quá dài.
- `code_read`/`file_read`: lấy path, symbol hoặc line range; không hiển thị file
  body.
- `skills_discover`: lấy query, language/task và scope `project + global`.
- `skills_load`: lấy skill name/id và revision/checksum rút gọn.
- `edit_file`/`write_file`/`delete_file`: lấy path và động từ `stage`, không nói
  “đã ghi disk”.
- `apply_patch`: hiển thị số file/dòng dự kiến nếu server trả summary; không đổ
  patch text.
- `edit_diff`/`edit_review`: hiển thị số file/dòng và generation; fingerprint chỉ
  hiển thị dạng rút gọn.
- `edit_commit`: hiển thị số file và receipt state; phân biệt `committed` với
  `post-processing pending`.

### Bounds và fallback

- Mục tiêu tối đa một dòng, giới hạn theo chiều rộng terminal; path dài rút gọn ở
  giữa, query/pattern dài rút gọn ở cuối.
- Không hiển thị raw arguments, file content, full diff, token, credential hoặc
  provider payload.
- Nếu thiếu metadata, dùng fallback như `Đang xử lý code_search` thay vì in JSON.
- Khi tool xong, thay spinner bằng summary cùng mục tiêu để người dùng thấy tool
  đã làm gì và kết quả tổng quát.

## 9. Layout chi tiết hai dòng cho từng tool

Mỗi tool đang chạy hiển thị thành một block hai dòng, có khoảng cách rõ với
block trước và sau:

```text
⠋ Đang tìm code
  code_search · "ChatSessionService" · trong src/modules/
```

Khi tool hoàn tất, giữ nguyên dòng hoạt động và thay spinner bằng trạng thái:

```text
✓ Đã tìm thấy code
  code_search · "ChatSessionService" · 4 kết quả · 3 files · 0.42s
```

Khi tool lỗi:

```text
✗ Tìm code thất bại
  code_search · "ChatSessionService" · CONFLICT · 0.42s
```

### Mẫu theo nhóm tool

```text
⠋ Đang đọc file
  file_read · README.md · lines 1–12

⠋ Đang tìm symbol
  code_read · ChatSessionService · src/modules/chat_sessions/service.rs

⠋ Đang grep trong source
  code_grep · "edit_review" · src/ · multiline=false

⠋ Đang tìm skill phù hợp
  skills_discover · Rust backend · project + global

⠋ Đang nạp skill
  skills_load · rust-best-practices · revision r3

⠋ Đang mở workspace chỉnh sửa
  edit_begin · project 10 · workspace mới

⠋ Đang stage thay đổi
  write_file · README.md · generation 1

⠋ Đang tạo bản diff
  edit_diff · workspace hiện tại · 2 files

⠋ Đang kiểm tra review
  edit_review · generation 2 · fingerprint đang xác minh

⠋ Đang commit thay đổi
  edit_commit · 2 files · chờ receipt
```

### Quy tắc layout

- Dòng 1 là trạng thái con người đọc được: `Đang ...`, `Đã ...`, hoặc `... thất
  bại`.
- Dòng 2 bắt đầu bằng tên tool thật, sau đó là mục tiêu và metadata bounded.
- Dòng 2 thụt vào hai khoảng trắng để phân biệt với dòng trạng thái.
- Spinner chỉ chạy ở dòng 1; dòng 2 không nhấp nháy.
- Khi xong, block được giữ trong timeline; chỉ thay spinner/trạng thái, không
  tạo thêm block trùng.
- Nội dung dài được rút gọn theo chiều rộng terminal, nhưng giữ tên tool và
  basename/path hoặc query quan trọng.
- Không hiển thị toàn bộ file body, full diff, raw JSON, secret hoặc provider
  payload.
