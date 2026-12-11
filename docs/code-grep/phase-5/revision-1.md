# Phase 5 — Revision 1: Hướng dẫn sử dụng terminal tool viewer

> Theo [báo cáo Phase 5](report.md): **PARTIAL**. Có renderer và demo terminal; chưa nối với agent Codex/Claude qua ACP. Hướng dẫn adapter chi tiết: [guide.md](guide.md).

## 1. Chạy thử ngay trong terminal

Tại thư mục gốc ForgeRust, chạy:

```bash
cargo run --example tool_preview
```

Demo dùng nội dung mẫu 128 dòng: mặc định hiện tối đa **3 dòng đầu** và báo **còn 125 dòng chưa hiện**. Demo không đọc source thật, không stage và không sửa file project. Cách thu gọn dựa trên nội dung, không phân biệt file Rust, Markdown hay loại văn bản khác.

| Phím | Tác dụng |
| --- | --- |
| `v` hoặc `Enter` | Mở rộng nội dung ngay trong terminal; nhấn lại để thu gọn. |
| `↑` / `↓`, `PageUp` / `PageDown` | Cuộn khi đang xem nội dung dài. |
| `Esc` | Quay về bản xem trước. |
| `d` | Mở hoặc đóng diff mẫu. |
| `s` | Giả lập workspace đổi generation: viewer xóa nội dung cũ và báo stale. |
| `c` | Gửi tín hiệu yêu cầu xác nhận; **không commit**. |
| `q` | Thoát viewer và trả terminal về trạng thái bình thường. |

Có thể thay đổi kích thước cửa sổ trong lúc mở viewer để kiểm tra hiển thị tự căn lại.

## 2. Kiểm tra các chế độ khác

```bash
# Giả lập sự kiện đang nhận dở: không mở được nội dung chưa hoàn chỉnh.
cargo run --example tool_preview -- --receiving

# Không xuất nội dung hiển thị; đây không phải chế độ JSON mới.
cargo run --example tool_preview -- --machine

# Chạy non-TTY: xuất bản tóm tắt tĩnh, không có ANSI hay phím tương tác.
cargo run --example tool_preview | cat
```

## 3. Hiểu đúng nội dung hiển thị

- Preview tối đa **3 dòng logic**, **120 cột mỗi dòng** và **512 byte UTF-8** sau xử lý. Phần mở rộng hoặc diff có giới hạn **32 KiB và 1.024 dòng mỗi phần**. “Mở rộng” không có nghĩa là đọc thêm file hoặc lấy lại phần mà upstream đã cắt.
- Số dòng chưa hiện tính trên nội dung viewer nhận được, không nhất thiết là số dòng còn lại trong file thật. Việc mở hoặc đóng viewer không gọi lại tool, không thay payload MCP, overlay, checksum hay trạng thái commit.
- Mặc định chỉ hiện metadata nếu nội dung chưa được phép hiển thị. Không dùng phần xem trước hoặc phím `c` như bằng chứng đã duyệt toàn bộ diff.
- Tính năng hiện dùng được trong **demo terminal do ForgeRust kiểm soát**. Kết nối ForgeRust bằng MCP không tự làm terminal Codex/Claude thu gọn output; muốn vậy cần nối sự kiện tool thật vào renderer hoặc dùng tùy chọn riêng của client đó.

## 4. Kiểm tra lại khi cần

```bash
cargo test --test tool_display -- --test-threads=1
cargo build --example tool_preview
python3 scripts/test-tool-preview.py
```

Test staging/commit qua FileService cần tài khoản MariaDB test với quyền phù hợp. Theo báo cáo, renderer **8/8**, `mcp_stdio` **6/6** và PTY harness đã pass. Full all-target từng fail tại `code_read_daemon_process`; target này pass khi chạy lại riêng, nhưng kết quả đó không thay cho full aggregate pass. Chưa có bằng chứng luồng ACP thật qua viewer, nên Phase 5 vẫn **PARTIAL**.
