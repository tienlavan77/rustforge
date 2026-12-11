# `file_read` — Revision 2: Hướng dẫn sử dụng

> Theo [report.md](report.md), `file_read` Revision 1 đã **COMPLETED locally** với production implementation và local regression pass. Remote CI chưa được claim; HTTP/global projection cố ý ẩn tool.

## 1. Mục đích

Dùng `file_read` khi cần đọc nội dung file theo path và khoảng dòng, đặc biệt khi file chưa được code index hoặc không có symbol phù hợp.

```text
code_read  = đọc symbol đã index
file_read  = đọc nội dung file theo path/range
```

`file_read` không ghi file, không tạo symbol/index/relation/publication evidence và không thay thế `code_read`.

## 2. Cách gọi qua ForgeRust MCP

Tool chỉ có trong **trusted project-bound MCP stdio session**. Không truyền `project_id`, project root, workspace ID hoặc transaction ID từ caller.

Request tối thiểu:

```json
{
  "path": "src/main.rs"
}
```

Request đọc khoảng dòng và đánh số dòng:

```json
{
  "path": "src/main.rs",
  "start_line": 1,
  "end_line": 80,
  "include_line_numbers": true
}
```

Có thể giảm giới hạn byte cho một request:

```json
{
  "path": "src/main.rs",
  "start_line": 20,
  "end_line": 60,
  "max_bytes": 16384,
  "include_line_numbers": false
}
```

`max_bytes` chỉ được giảm server limit, không thể dùng để vượt giới hạn an toàn.

## 3. Giới hạn mặc định

- Range là **1-based, inclusive**.
- Tối đa **500 dòng** mỗi request.
- Tối đa **64 KiB** output.
- Tối đa **2 MiB** source được đọc/kiểm tra.
- UTF-8 phải hợp lệ và truncation không cắt giữa code point.
- LF/CRLF, Unicode, file rỗng và newline cuối được xử lý bounded.
- Range đảo, overflow, path quá dài, request thêm field lạ hoặc giới hạn vượt server policy bị từ chối.

Response thành công có thể gồm:

```json
{
  "path": "src/main.rs",
  "start_line": 1,
  "end_line": 80,
  "content": "...",
  "sha256": "sha256:...",
  "source": "disk",
  "truncated": false,
  "total_lines": 128,
  "bytes_returned": 4096
}
```

`source` là `disk` hoặc `staged`. `sha256`, range thực tế, `truncated` và `bytes_returned` phải được dùng để biết chính xác phần agent đã đọc; không suy ra rằng đã đọc toàn bộ file khi `truncated=true`.

## 4. Đọc file đang sửa trong EditWorkspace

Khi có workspace hợp lệ được bind cùng project:

```text
edit_begin
  → write_file / edit_file / apply_patch
  → file_read
```

Kết quả ưu tiên:

| Trạng thái | `file_read` đọc gì |
| --- | --- |
| `Modified` | Bytes staged trong RAM, không phải bytes cũ trên disk |
| `Created` | File mới đang staged dù disk chưa có |
| `Deleted` | `file_not_found`, không fallback về disk |
| Không có overlay entry | Bytes disk qua FileService |

`file_read` không cần `edit_commit` để đọc staged content. `edit_commit` mới ghi xuống disk. `edit_discard` bỏ staged content; lần đọc sau sẽ theo disk nếu file vẫn tồn tại.

Khi workspace generation thay đổi trong lúc đang đọc, kết quả cũ không được dùng làm bằng chứng cho generation mới. Hãy gọi lại `file_read` với range cần thiết.

## 5. Các lỗi thường gặp

- `invalid_path` / `invalid_range`: path không hợp lệ hoặc range không đúng.
- `protected_path`: `.git`, `.env`, private key, journal/recovery artifact hoặc hard-denylist khác.
- `project_not_found` / `project_root_missing`: session/project/root không tồn tại hoặc không được phép.
- `file_not_found`: file không tồn tại hoặc đang staged Deleted.
- `recovery_required` / `workspace_busy`: FileService đang ở trạng thái không an toàn để đọc; không bypass bằng direct filesystem.
- `output_too_large` / `source_too_large`: giảm range hoặc `max_bytes`; không cố tăng giới hạn qua caller.
- `unsupported_source`: nguồn không thuộc disk/staged contract.

Lỗi không được dùng để suy ra absolute root hoặc chi tiết filesystem nhạy cảm.

## 6. Hiển thị trong terminal

Wire payload gửi cho agent vẫn bounded đầy đủ theo contract. Renderer terminal của ForgeRust mặc định có thể hiển thị compact:

```text
file_read src/main.rs — disk — lines 1-80 — 4 KiB
  1  use ...
  2  ...
  3  ...
  … còn nội dung chưa hiển thị
[v/Enter] mở rộng  [↑↓] cuộn  [Esc] thu gọn  [q] đóng
```

- `v` hoặc `Enter`: mở rộng/thu gọn trong TTY interactive.
- `↑/↓`, `PageUp/PageDown`: cuộn nội dung đã được giữ bounded.
- `Esc`: thu gọn.
- Non-TTY và machine-readable: không ANSI, không phím tương tác.
- Compact/expanded chỉ là presentation; không gọi lại `file_read`, không đổi bytes, checksum, overlay hoặc quyền commit.
- HTTP/global MCP projection hiện ẩn `file_read` theo policy; không kết luận tool hỏng nếu gọi từ projection đó.

Không log raw content, token, secret path, absolute root hoặc full response body.

## 7. Quy trình dùng chung với code tools

Đọc symbol đã biết:

```text
code_search → code_read
```

Đọc đoạn file theo path/range:

```text
file_read
```

Đọc và sửa an toàn:

```text
file_read
  → edit_begin
  → edit_file / write_file / apply_patch
  → file_read lại staged range
  → edit_diff
  → edit_validate (khi workstream được triển khai)
  → approval
  → edit_commit
```

`file_read` không thay cho validation compile/test và không chứng minh publication/index visibility.

## 8. Kiểm tra implementation

Tại root ForgeRust:

```bash
cargo test --lib file_read -- --test-threads=1
cargo test --test file_read -- --test-threads=1
cargo test --test mcp_stdio --test edit_workspace --test code_grep -- --test-threads=1
```

Nếu cần kiểm tra toàn bộ local gate:

```bash
cargo fmt --all --check
cargo check --all-targets
git diff --check
cargo clippy --lib --tests
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Theo report Revision 1, các lệnh và targeted suites đã pass; full all-target exit 0, với test graph reconciliation `#[ignore]` do cần `R6_ISOLATED_DATABASE_URL`. Test ignored không tính là pass. Remote CI cho workstream này chưa có evidence.

## 9. Lưu ý bảo mật

- Chạy từ đúng project-bound MCP session.
- Không truyền scope filesystem từ caller.
- Không đọc denylist, symlink escape hoặc journal artifact.
- Không dùng `file_read` để bypass `workspace_read_guard`, conflict/recovery state hoặc approval flow.
- Không coi staged content là committed content.
- Không dùng `sha256` của `file_read` để claim code đã được index/publication.
