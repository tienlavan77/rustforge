# `file_read` — Revision 3: Dùng trong project và kiểm tra hiển thị

> Tài liệu sử dụng dựa trên [báo cáo Revision 1–2](report.md) và [hướng dẫn contract](guide.md). `file_read` đã được kiểm chứng cục bộ qua MCP stdio thật; chưa có Remote CI cho workstream này. Không thay đổi runtime hoặc nghiệm thu thêm UI trong revision tài liệu này.

## 1. Kết nối từ Codex

Tại root của project đã đăng ký trong ForgeRust, ví dụ `webshop`, kiểm tra cấu hình:

```bash
forgerust mcp client status --client codex --json
forgerust mcp client doctor --client codex
```

Nếu chưa có cấu hình project-local, chạy `forgerust mcp client install --client codex` tại root đó. Sau khi cài cấu hình hoặc cập nhật binary ForgeRust, mở lại Codex từ cùng root và kiểm tra `/mcp` hoặc danh sách tool MCP. `file_read` chỉ xuất hiện trong **MCP stdio đã bind project** khi registry/policy cho phép; HTTP và global cố ý ẩn tool. Không cần worker active hay code index để đọc file. Không truyền `project_id`, root, workspace ID hoặc transaction ID trong arguments.

## 2. Đọc một đoạn ngắn trước

Gọi tool `file_read` với path tương đối của một file có thật trong project. Ví dụ:

```json
{"path":"src/main.rs","start_line":1,"end_line":15,"max_bytes":4096,"include_line_numbers":false}
```

Hoặc yêu cầu Codex: “Dùng ForgeRust `file_read` đọc dòng 1–15 của `src/main.rs`, không kèm bản đánh số dòng; chỉ tóm tắt đoạn đó.” Việc đặt range ngắn làm **payload thực tế nhỏ hơn**, không bật nút mở rộng hay thu gọn trong Codex.

- Chỉ truyền `path`: mặc định dòng **1–80**, `max_bytes=65536` và `include_line_numbers=true`. Nếu chỉ truyền `start_line`, mặc định đọc tối đa 80 dòng tính từ đó.
- Range **1-based, inclusive**, tối đa **500 dòng/request**. `max_bytes` từ **1 đến 65.536**, chỉ giới hạn `content`, không phải toàn bộ JSON hay `numbered_content`. `include_line_numbers=false` vẫn giữ `content`, chỉ bỏ bản trình bày đánh số (`numbered_content=null`).
- `source=disk` hoặc `staged` cho biết nguồn. `sha256` thuộc toàn snapshot, không phải đoạn trả về và không chứng minh đã index. `bytes_returned` là số byte UTF-8 của `content`. File rỗng trả range 0/0.

## 3. Đọc tiếp hoặc đọc bản staged

- Khi `truncated=true` vì đã tới cuối range, dùng `next_line` làm `start_line` cho lần gọi sau. Nếu byte limit cắt giữa dòng, `next_line` có thể lặp dòng đang đọc; đọc lại dòng đó với `max_bytes` cao hơn trong giới hạn. `next_byte_offset` chỉ là metadata output, **không gửi lại vào request**. Một dòng dài hơn 64 KiB chưa có cách đọc hết bằng byte pagination hiện tại.
- Nếu cần nối nhiều đoạn của **cùng một bản file**, đối chiếu `source` và `sha256` giữa các lần đọc. Nếu khác, đọc lại các đoạn cần thiết thay vì ghép hai revision.
- Trong cùng phiên MCP: `edit_begin` → stage bằng `write_file`, `edit_file` hoặc `apply_patch` → `file_read` đọc bản mới. Modified/Created trả `staged` mà không cần commit. Deleted trả `file_not_found`, không đọc lại bản disk. Không có overlay entry thì đọc disk qua FileService.
- `file_too_large`: source vượt **2 MiB**; giảm range không giải quyết được. `invalid_range`: kiểm tra thứ tự dòng, span, dòng bắt đầu và `max_bytes`. Với `protected_path`, `workspace_busy` hoặc `recovery_required`, không dùng đường đọc khác để bỏ qua FileService; xem [bảng lỗi](guide.md#lỗi-theo-implementation-hiện-tại).

## 4. Vì sao terminal Codex chưa hiện nút mở/thu gọn?

**ForgeRust MCP trả kết quả cho client; Codex/Claude Code sở hữu giao diện terminal của họ.** Cài lại hoặc reconnect MCP giúp client dùng đúng phiên/binary, nhưng không cài renderer ForgeRust vào client. Nếu đã gọi được `file_read` mà terminal vẫn hiển thị dài, đó không phải lỗi kết nối tool. Dùng range nhỏ và `include_line_numbers=false` khi chỉ cần đọc ngắn.

Để xem compact/expand **ngay trong terminal**, chạy demo riêng tại root ForgeRust:

```bash
cargo run --example tool_preview
```

Demo dùng dữ liệu mẫu: mặc định 3 dòng, `v`/`Enter` mở hoặc thu gọn, phím mũi tên để cuộn, `Esc` thu gọn và `q` thoát. Demo không đọc file thật hoặc đổi payload MCP. Muốn hành vi này trên kết quả `file_read` thật, host phải nối tool event và bàn phím vào renderer; việc đó chưa được nghiệm thu cho Codex/Claude. Tham khảo [Phase 5](../code-grep/phase-5/report.md).

## 5. Phạm vi đã kiểm chứng

[Report](report.md) ghi nhận Revision 2 gọi MCP stdio thật sau handshake với ba mẫu: chỉ có path, range 1–80 kèm số dòng, và range 20–60 giới hạn byte không kèm số dòng. Các suite `file_read`, `mcp_stdio`, `edit_workspace`, `code_grep`, `tool_display` đã pass trong lượt targeted Revision 2. Full all-target exit 0 là bằng chứng của Revision 1 (một test ignored, không tính là pass), không phải lần chạy mới; chưa có bằng chứng UI external hoặc Remote CI.
