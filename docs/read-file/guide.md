# Sử dụng `file_read` — Revision 2

`file_read` đọc file theo path/range qua FileService, kể cả file chưa index. Với symbol đã index, tiếp tục dùng `code_search → code_read`.

## Kết nối

Tại root của đúng project cần đọc (ví dụ webshop đã đăng ký), không chạy tại root ForgeRust rồi suy ra cấu hình của webshop:

```bash
forgerust mcp client status --client codex --json
forgerust mcp client doctor --client codex

# Chỉ cài nếu project chưa có cấu hình local:
forgerust mcp client install --client codex
```

Kiểm tra status trả đúng project ID, `settings=project_local` và client `enabled`. Nếu cài hoặc đổi binary, thoát và mở lại Codex từ cùng root; kiểm tra `/mcp` hoặc danh sách tool. `status`/`doctor` báo `enabled` chỉ xác nhận cấu hình, không thay thế một lần gọi tool thành công.

Mở client tại project root và kiểm tra `tools/list`. Tool chỉ xuất hiện trong project-bound MCP stdio khi registry/exposure cho phép. HTTP/global cố ý ẩn tool. Worker không cần active để đọc file; worker phục vụ watcher/index độc lập. Sau khi cập nhật binary, khởi động lại phiên MCP để dùng bản mới.

## Gọi tool

Arguments tối thiểu:

```json
{"path":"src/main.rs"}
```

Mặc định đọc dòng 1–80, `max_bytes=65536`, `include_line_numbers=true`. Nếu chỉ truyền `start_line`, điểm kết thúc mặc định là `start_line + 79` (saturating theo u32).

```json
{"path":"src/main.rs","start_line":1,"end_line":80,"include_line_numbers":true}
```

```json
{"path":"src/main.rs","start_line":20,"end_line":60,"max_bytes":16384,"include_line_numbers":false}
```

Các khoảng dòng ví dụ cần file đủ dài; dòng bắt đầu vượt cuối file không rỗng sẽ bị từ chối. Khoảng dòng là 1-based, inclusive, tối đa 500 dòng; `end_line` vượt cuối file được cắt theo nội dung thực tế. Path phải tương đối, chuẩn hóa, không có `..`, path tuyệt đối hoặc component symlink không được phép. Không truyền `project_id`, root, workspace ID, transaction ID hoặc field ngoài schema.

Nếu gửi JSON-RPC trực tiếp sau `initialize` và `notifications/initialized`:

```json
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"file_read","arguments":{"path":"src/main.rs","start_line":1,"end_line":80}}}
```

## Đọc ngắn trong project và đọc tiếp — Revision 3

Ví dụ tại root project đã đăng ký như webshop, chọn một file có thật:

```json
{"path":"src/main.rs","start_line":1,"end_line":15,"max_bytes":4096,"include_line_numbers":false}
```

Hoặc yêu cầu Codex: “Dùng ForgeRust `file_read` đọc dòng 1–15 của `<path>` với tối đa 4096 byte, không cần bản đánh số dòng. Cho biết `source`, `bytes_returned` và `next_line`.” Thay `<path>` bằng file thật trong project, chẳng hạn `src/main.rs`. Range ngắn làm payload thực tế nhỏ hơn; không bật nút mở/thu gọn trong Codex.

Khi `next_byte_offset=null` và `next_line=16`, đọc tiếp bằng `start_line=16` với `end_line` phù hợp, ví dụ 30. Khi byte limit cắt giữa dòng, xem giới hạn đọc lại dòng bên dưới thay vì tự tăng `start_line` làm mất nội dung.

Nếu cần ghép các đoạn của cùng một snapshot, đối chiếu cả `source` và `sha256` giữa các response. Nếu một trong hai thay đổi, đọc lại các đoạn cần thiết; không ghép lẫn disk/staged hoặc hai revision file. Checksum giống nhau không chứng minh index/publication đã cập nhật.

## Hiểu kết quả

- `content`: bytes UTF-8 của đoạn trả về, giữ newline LF/CRLF; tối đa 64 KiB. `max_bytes` phải từ 1 đến 65536. Đây là giới hạn riêng của content, không phải toàn bộ JSON sau serialize hoặc `numbered_content`.
- `numbered_content`: bản hiển thị có số dòng, hoặc `null` nếu không yêu cầu; không thay đổi `content`.
- `sha256`: checksum toàn bộ snapshot file đã đọc, không phải chỉ đoạn excerpt và không phải bằng chứng index/publication.
- `source`: `disk` hoặc `staged`.
- `start_line`, `end_line`: khoảng dòng thực tế. File rỗng trả 0/0, content rỗng và `total_lines=0`.
- `bytes_returned`: độ dài byte của `content`; `total_lines`: số dòng của snapshot. Newline cuối không tạo thêm một dòng rỗng.
- `truncated`: còn nội dung file sau đoạn trả về, kể cả khi chỉ giới hạn bởi `end_line`.
- `next_line`: dòng tiếp theo cần đọc; khi cắt giữa dòng có thể trùng dòng đang đọc. `next_byte_offset` cho biết số byte đã trả của dòng bị cắt.

Không gửi `next_byte_offset` vào request: schema hiện không nhận byte-offset. Nếu bị cắt giữa dòng do đặt `max_bytes` thấp, đọc lại dòng đó với giới hạn byte cao hơn (tối đa 64 KiB). Một dòng dài hơn giới hạn không thể đọc hết bằng byte-pagination hiện tại. Truncation không cắt giữa code point UTF-8. Source tối đa 2 MiB; byte không phải UTF-8 hoặc chứa NUL bị từ chối.

## Đọc nội dung staged

```text
edit_begin → write_file / edit_file / apply_patch → file_read → edit_diff
```

Modified/Created trả bytes staged. Deleted trả `file_not_found`, không fallback disk. File không có entry overlay được đọc từ disk. `edit_commit` mới ghi thay đổi xuống disk; `edit_discard` bỏ overlay. Khi workspace generation thay đổi, đọc lại nội dung trước khi dùng làm căn cứ sửa tiếp.

FileService vẫn kiểm tra khóa publication/recovery, root confinement và race; không dùng direct filesystem để lách lỗi đọc. Tool không tạo index, relation, publication hay CodeCache evidence.

## Lỗi theo implementation hiện tại

| Mã | Cách xử lý |
| --- | --- |
| `invalid_path` | Kiểm tra relative path chuẩn hóa, tối đa 1024 byte và giới hạn root/symlink. |
| `invalid_range` | Kiểm tra thứ tự dòng, span tối đa 500, dòng bắt đầu và `max_bytes`. |
| `protected_path` | Không đọc `.env`, `.git`, `.forgerust`, private keys hoặc path bị cấm. |
| `project_not_found`, `project_root_missing` | Kiểm tra project/session và root đã đăng ký. |
| `file_not_found` | File không tồn tại hoặc bị staged Deleted. |
| `workspace_context_mismatch` | Kiểm tra binding workspace/project; không tự truyền workspace ID. |
| `workspace_busy`, `recovery_required` | Chờ tác vụ publication hoặc xử lý recovery qua luồng được hỗ trợ. |
| `file_too_large` | Source vượt 2 MiB; giảm range không làm source đủ nhỏ. |
| `unsupported_source` | Source không phải text UTF-8 được hỗ trợ hoặc chứa NUL. |
| `read_unavailable` | Lỗi đọc khác được che nội bộ; kiểm tra vận hành, không suy ra dữ liệu nhạy cảm. |

Field lạ, sai type hoặc số vượt u32/usize có thể bị MCP/schema từ chối trước domain. Không dựa vào các mã `source_too_large`/`output_too_large`: implementation hiện không trả hai mã này.

## Terminal và kiểm thử

ForgeRust MCP cung cấp kết quả, còn Codex/Claude sở hữu giao diện terminal. Cài lại hoặc reconnect MCP chỉ đổi phiên/binary được dùng, không cài renderer ForgeRust vào client. Đã gọi được tool nhưng output hiển thị dài không đồng nghĩa lỗi kết nối.

Tại root ForgeRust, xem demo renderer độc lập:

```bash
cargo run --example tool_preview
```

Trong TTY thật: mặc định preview 3 dòng; `v`/`Enter` mở hoặc thu gọn, mũi tên và PageUp/PageDown cuộn, `Esc` thu gọn, `q` thoát. Nếu chạy qua pipe/non-TTY, demo in preview tĩnh rồi thoát. Demo dùng dữ liệu giả lập, không đọc file thật, không gọi `file_read` hay thay đổi payload MCP; không phải nghiệm thu UI Codex/Claude. Xem [báo cáo renderer Phase 5](../code-grep/phase-5/report.md).

Renderer ForgeRust hỗ trợ compact/expanded, cuộn và non-TTY/machine policy mà không gọi lại tool hoặc thay đổi wire payload. Chỉ dùng phím tương tác khi host đã nối renderer và input handler; chưa có nghiệm thu adapter Codex/Claude trực tiếp. Không log raw content hoặc full response.

```bash
cargo test --lib file_read -- --test-threads=1
cargo test --test file_read -- --test-threads=1
cargo test --test mcp_stdio --test edit_workspace --test code_grep --test tool_display -- --test-threads=1
```

## Vận hành sau khi tích hợp — Revision 5

Luôn chạy từ root của đúng project cần đọc:

```bash
cd /duong/dan/webshop
forgerust mcp client status --client codex --json
forgerust mcp client doctor --client codex
```

Kiểm tra `project_id`, `settings=project_local`, `status=enabled` và command trỏ đúng binary ForgeRust. `status`/`doctor` chỉ xác nhận cấu hình; gọi `file_read` thật mới xác nhận runtime. Sau khi cài hoặc thay binary, thoát rồi mở lại Codex từ cùng root và kiểm tra `/mcp`.

Request an toàn nên bắt đầu bằng range nhỏ:

```json
{"path":"src/main.rs","start_line":1,"end_line":15,"max_bytes":4096,"include_line_numbers":false}
```

Khi `truncated=true`, dùng `next_line`; nếu giới hạn byte cắt giữa dòng, đọc lại dòng đó với `max_bytes` cao hơn. Đối chiếu `source` và `sha256` trước khi ghép các đoạn. Không gửi `next_byte_offset` vào request; hiện chưa có byte-pagination input.

Workflow staged:

```text
edit_begin → write_file / edit_file / apply_patch → file_read → edit_diff → approval → edit_commit
```

Nếu terminal in dài, đó là presentation của Codex/Claude; MCP vẫn trả bounded JSON. `cargo run --example tool_preview` chỉ là viewer fixture độc lập, không nối vào UI host và không đọc `file_read` thật. Các lệnh kiểm tra viewer:

```bash
cargo build --example tool_preview
cargo run --example tool_preview -- --receiving
cargo run --example tool_preview -- --machine
python3 scripts/test-tool-preview.py
```

## Phạm vi bằng chứng — Revision 4

Các kiểm tra status/doctor và hai đoạn đọc tiếp trong Revision 3 được chạy tại ForgeRust project 10, không phải webshop. Không dùng kết quả đó để xác nhận cấu hình hay tool của project khác. Demo đã chạy non-TTY; tương tác TTY mới và luồng `file_read → renderer` thật trong Codex/Claude chưa được nghiệm thu.

Kết quả và giới hạn nghiệm thu nằm trong [report.md](report.md). Revision 4 cập nhật hướng dẫn, không chạy lại các kiểm tra, không đổi runtime hoặc bổ sung API/quyền truy cập. Bằng chứng full all-target thuộc Revision 1 (một test ignored không tính là pass); chưa có Remote CI hay UI external mới.
