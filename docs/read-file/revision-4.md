# `file_read` — Revision 4: Kiểm tra và sử dụng trong Codex

> Dựa trên [báo cáo Revision 1–3](report.md). Hướng dẫn này dùng runtime hiện có; không bổ sung API, không thay quyền truy cập, không xác nhận thêm Remote CI hay UI tích hợp. Xem [guide.md](guide.md) để biết toàn bộ contract và mã lỗi.

## 1. Kiểm tra đúng project trước khi gọi tool

Chạy tại thư mục gốc của project cần đọc, ví dụ `webshop`, **không chạy tại root ForgeRust rồi suy ra cấu hình của webshop**:

```bash
forgerust mcp client status --client codex --json
forgerust mcp client doctor --client codex
```

Kiểm tra project được nhận diện đúng, cấu hình là project-local và client được bật. Nếu project đã đăng ký nhưng chưa có cấu hình Codex, chạy `forgerust mcp client install --client codex` từ root đó. Sau khi cài hoặc đổi binary, thoát Codex và mở lại từ cùng root; dùng `/mcp` để kiểm tra tool có xuất hiện.

`file_read` chỉ có trong phiên MCP **stdio đã gắn project** khi registry/policy cho phép. HTTP và global cố ý ẩn tool. Không cần worker đang active hay file đã index. `status`/`doctor` báo `enabled` là bằng chứng về cấu hình, không thay cho một lần gọi tool thành công.

## 2. Gọi thử một đoạn ngắn

Trong Codex, yêu cầu: “Dùng ForgeRust `file_read` đọc dòng 1–15 của `<path>` với tối đa 4096 byte, không cần bản đánh số dòng. Cho biết `source`, `bytes_returned` và `next_line`.” Thay `<path>` bằng file thật trong project, ví dụ:

```json
{"path":"src/main.rs","start_line":1,"end_line":15,"max_bytes":4096,"include_line_numbers":false}
```

- `path` phải tương đối với root đã bind; không gửi `project_id`, root, workspace ID hay transaction ID trong arguments.
- Mặc định đọc dòng **1–80** nếu chỉ truyền `path`. Range là 1-based, inclusive, tối đa **500 dòng**. Giới hạn **64 KiB** áp dụng cho `content`, không phải toàn bộ JSON; `include_line_numbers=false` bỏ bản trình bày lặp (`numbered_content=null`), không đổi `content`.
- Nếu muốn đọc symbol đã index, dùng `code_search → code_read`. `file_read` đọc nội dung theo path/range, không chứng minh index đã cập nhật.

## 3. Đọc tiếp hoặc kiểm tra bản đang sửa

| Tình huống | Cách làm |
| --- | --- |
| Đã đọc hết range, file còn dòng | Lấy `next_line` làm `start_line` cho lần đọc sau. Đối chiếu `source` và `sha256` nếu cần ghép các đoạn của cùng một snapshot. |
| Byte limit cắt giữa một dòng | `next_line` có thể trùng dòng đang đọc. Tăng `max_bytes` trong giới hạn rồi đọc lại dòng đó. `next_byte_offset` chỉ là metadata trả về, không phải tham số request. Một dòng vượt 64 KiB chưa thể đọc hết bằng byte pagination. |
| File vừa sửa hoặc tạo trong workspace | Gọi `file_read` trong **cùng phiên MCP**. Modified/Created trả `source=staged` trước commit; không có entry overlay thì đọc `disk`. |
| File staged Deleted | `file_not_found` là kết quả đúng. Tool không fallback về bản disk. |
| `file_too_large` | Source vượt **2 MiB**. Giảm range hay `max_bytes` không giải quyết lỗi giới hạn source. |

## 4. Kiểm tra đúng vấn đề hiển thị

Nếu `file_read` trả kết quả đúng nhưng terminal Codex vẫn in nhiều nội dung, **MCP đang hoạt động; phần hiển thị do Codex quyết định**. Range ngắn làm payload nhỏ hơn, không bật tính năng bấm mở/thu gọn. Reconnect hoặc cài lại ForgeRust MCP cũng không thay renderer của Codex.

Muốn xem thao tác mở/thu gọn ngay trong terminal, chạy demo riêng tại root ForgeRust:

```bash
cargo run --example tool_preview
```

Trong TTY, dùng `v`/`Enter` để mở hoặc thu gọn, phím mũi tên để cuộn, `Esc` để thu gọn và `q` để thoát. Demo dùng fixture **128 dòng**, hiện **3 dòng và báo còn 125**; không gọi `file_read` thật. Non-TTY chỉ in tóm tắt tĩnh. Xem [báo cáo Phase 5](../code-grep/phase-5/report.md) về giới hạn tích hợp.

## 5. Bằng chứng hiện có

Revision 3 chạy `status`/`doctor` và MCP stdio thật trên **ForgeRust project 10**, không phải `webshop`. Hai lần đọc dòng 1–15 và 16–30 cùng trả `disk`, cùng checksum, lần lượt có `next_line=16` và `31`, không có lỗi MCP. Demo non-TTY cũng chạy thành công; lượt đó không kiểm tra TTY mới hay luồng `file_read → renderer` thật trong Codex/Claude. Full all-target exit 0 là bằng chứng của Revision 1, với một test ignored không tính là pass. Revision 4 chỉ ghi hướng dẫn, không chạy lại các kiểm tra đó.
