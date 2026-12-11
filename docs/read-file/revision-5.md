# `file_read` — Revision 5: Hướng dẫn vận hành sau khi tích hợp

> Dựa trên [File Read Report](report.md) đến Revision 4 và mục Git delivery mới nhất. Đây là hướng dẫn sử dụng runtime hiện có; không mở rộng API, không thay đổi quyền MCP và không coi push Git là bằng chứng Remote CI.

## 1. Kiểm tra đúng project và đúng binary

`file_read` được bind theo project-local MCP stdio. Luôn chạy tại root của project cần đọc, ví dụ `webshop`, không dùng kết quả cấu hình của root ForgeRust để suy ra project khác:

```bash
cd /duong/dan/webshop
forgerust mcp client status --client codex --json
forgerust mcp client doctor --client codex
```

Cần kiểm tra:

- project ID là project cần đọc;
- settings là `project_local`;
- client đang `enabled`;
- command/binary trỏ tới bản ForgeRust muốn dùng.

Nếu chưa cài project-local MCP:

```bash
forgerust mcp client install --client codex
```

Sau khi cài hoặc thay binary, thoát và mở lại Codex từ cùng root:

```bash
cd /duong/dan/webshop
codex
```

Sau đó dùng `/mcp` hoặc danh sách tool của Codex để xác nhận `file_read` xuất hiện. `status`/`doctor` chỉ chứng minh cấu hình; phải gọi tool thật để chứng minh runtime.

## 2. Gọi `file_read` an toàn

Yêu cầu Codex dùng path tương đối và range nhỏ trước:

```json
{
  "path": "src/main.rs",
  "start_line": 1,
  "end_line": 15,
  "max_bytes": 4096,
  "include_line_numbers": false
}
```

Hoặc arguments tối thiểu:

```json
{"path":"src/main.rs"}
```

Giá trị mặc định:

- dòng 1–80;
- `max_bytes=65536` cho `content`;
- `include_line_numbers=true`.

Range là 1-based và inclusive, tối đa 500 dòng. Không gửi các field `project_id`, root, workspace ID, transaction ID hoặc field ngoài schema. Path phải relative, không traversal, absolute path, NUL, symlink escape hoặc protected path.

## 3. Đọc tiếp kết quả bị giới hạn

Nếu response có:

```json
{
  "truncated": true,
  "next_line": 16,
  "next_byte_offset": null
}
```

thì đọc tiếp bằng:

```json
{
  "path": "src/main.rs",
  "start_line": 16,
  "end_line": 30,
  "max_bytes": 4096,
  "include_line_numbers": false
}
```

Nếu `max_bytes` cắt giữa một dòng, `next_line` có thể lặp lại dòng đó. `next_byte_offset` chỉ là metadata output, chưa phải input pagination; không gửi lại field này trong request. Đối chiếu `source` và `sha256` giữa các lần đọc trước khi ghép các đoạn. Nếu checksum thay đổi, file đã đổi revision và cần đọc lại.

`file_too_large` nghĩa là snapshot vượt giới hạn source 2 MiB; giảm range không giải quyết lỗi này. `max_bytes` chỉ giảm giới hạn, không thể tăng server limit 64 KiB.

## 4. Đọc file trong EditWorkspace

Để xem bản sửa trước khi commit:

```text
edit_begin
  → write_file / edit_file / apply_patch
  → file_read
  → edit_diff
  → approval
  → edit_commit
```

Kết quả đúng:

| Trạng thái | Kết quả |
| --- | --- |
| File `Modified` | `source=staged`, đọc bytes mới trong RAM |
| File `Created` | `source=staged`, đọc file mới dù disk chưa có |
| File `Deleted` | `file_not_found`, không fallback về disk |
| Không có entry overlay | `source=disk`, đọc qua FileService |

`file_read` không cần commit để đọc staged content. Chỉ `edit_commit` mới ghi xuống disk. `edit_discard` bỏ overlay; sau đó đọc lại để xác nhận trạng thái disk. Khi generation/workspace thay đổi, không dùng response cũ làm căn cứ sửa tiếp; gọi lại `file_read`.

## 5. Nếu terminal in quá nhiều nội dung

Cần phân biệt payload với renderer:

```text
ForgeRust MCP trả bounded JSON result
  → Codex quyết định cách in ra terminal
```

ForgeRust hiện có renderer compact trong demo riêng, nhưng renderer đó chưa được nối vào UI Codex/Claude thật. Vì vậy:

- dùng range nhỏ để giảm payload thực tế;
- đặt `include_line_numbers=false` nếu không cần số dòng;
- không mong `v`/`Enter` xuất hiện trong Codex chỉ vì MCP đã reconnect;
- không sửa `file_read` để cắt payload, vì agent sẽ mất nội dung cần đọc.

Để thử viewer ForgeRust độc lập:

```bash
cargo run --example tool_preview
```

Viewer demo hỗ trợ `v`/`Enter`, cuộn, `Esc`, diff và `q`, nhưng dùng fixture giả lập; nó không đọc `file_read` thật và không điều khiển terminal Codex.

## 6. Xử lý lỗi theo tình huống

- `invalid_path`: dùng path relative đã normalize.
- `invalid_range`: kiểm tra `start_line <= end_line`, span tối đa 500 và `max_bytes` hợp lệ.
- `protected_path`: không cố đọc `.git`, `.env`, `.forgerust`, private key hoặc journal/recovery artifact.
- `project_not_found` / `project_root_missing`: chạy lại từ đúng project root và kiểm tra registration.
- `file_not_found`: file không tồn tại hoặc đang staged Deleted.
- `workspace_context_mismatch`: dùng cùng MCP session đã gọi `edit_begin`; không truyền workspace ID thủ công.
- `workspace_busy` / `recovery_required`: chờ hoặc xử lý recovery bằng production flow; không dùng direct filesystem.
- `unsupported_source`: file không phải text UTF-8 được hỗ trợ hoặc chứa NUL.

Không đưa secret, token, absolute root hoặc raw response body vào log khi chẩn đoán.

## 7. Kiểm tra implementation tại local

```bash
cargo test --lib file_read -- --test-threads=1
cargo test --test file_read --test mcp_stdio --test edit_workspace --test code_grep --test tool_display -- --test-threads=1
```

Kiểm tra binary/renderer:

```bash
cargo build --example tool_preview
cargo run --example tool_preview -- --receiving
cargo run --example tool_preview -- --machine
python3 scripts/test-tool-preview.py
```

Kết quả trong report cho các suite này đã pass ở các revision trước. Nếu chạy lại, báo riêng passed/failed/ignored; test `#[ignore]` không tính là pass.

## 8. Giới hạn nghiệm thu hiện tại

- Revision 1–4 đã có local implementation, MCP stdio smoke và hướng dẫn sử dụng.
- Commit đã push tại SHA `271f1598c58f64b8221877853f5277c8d761fcfb`, nhưng report không ghi GitHub Actions success cho SHA đó.
- Chưa có Remote CI evidence mới cho workstream `file_read`.
- HTTP/global exposure cố ý ẩn `file_read`.
- Live `file_read → compact renderer` trong Codex/Claude chưa được nghiệm thu; chỉ renderer demo/PTY và MCP stdio payload đã được kiểm tra.
- `file_read` không chứng minh code index, relation, publication hay compile/test validity.
