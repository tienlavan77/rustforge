# `file_read` — Revision 6: Sử dụng trong Codex và phân biệt lỗi theo từng lớp

> Dựa trên [report.md](report.md) đến phần bổ sung Revision 5. Runtime đọc file đã được kiểm chứng qua MCP stdio trên ForgeRust project 10. Chưa xác minh gọi `file_read` trực tiếp từ Codex host trong lượt đó, chưa xác minh UI mở/thu gọn và không suy ra kết quả cho `webshop`.

## 1. Kiểm tra đúng project trong Codex

Tại thư mục gốc của **project cần đọc** (ví dụ `webshop`):

```bash
forgerust mcp client status --client codex --json
forgerust mcp client doctor --client codex
```

Kiểm tra đúng project, cấu hình `project_local`, trạng thái `enabled` và binary dự kiến. Nếu project đã đăng ký nhưng thiếu cấu hình Codex, chạy `forgerust mcp client install --client codex` tại chính root đó. Sau khi cài hoặc đổi binary, mở lại Codex từ cùng root và xem `/mcp` để kiểm tra server/tool được host nạp. `file_read` chỉ có ở MCP **stdio gắn project**; HTTP/global cố ý ẩn. Không cần worker active hoặc code index để đọc file.

| Quan sát | Kết luận và bước tiếp theo |
| --- | --- |
| `status`/`doctor` báo `enabled` | Xác nhận cấu hình; chưa chứng minh server trả tool hay host gọi được. |
| `tools/list` qua stdio có `file_read`, nhưng Codex không đưa tool vào phiên | Catalog của tiến trình đã thử có tool. Kiểm tra Codex đang đọc đúng project-local config, dùng cùng binary và đúng project; mở lại rồi xem danh sách/lỗi của chính phiên đó. Không kết luận server lỗi chỉ vì host không expose tool. |
| Codex có tool | Gọi thử một đoạn ngắn và kiểm tra metadata; danh sách tool không thay thế lần gọi thành công. |
| Kết quả đúng nhưng terminal vẫn in dài | Đây là phần hiển thị của host. Giảm range nếu chỉ cần đọc ít; reconnect/cài MCP không bật nút mở/thu gọn. |

## 2. Gọi thử và đọc tiếp

Yêu cầu Codex: “Dùng ForgeRust `file_read` đọc dòng 1–15 của `<path>` với tối đa 4096 byte, không cần bản đánh số dòng. Báo `source`, `bytes_returned` và `next_line`.” Thay `<path>` bằng một path tương đối có thật trong project. Ví dụ:

```json
{"path":"src/main.rs","start_line":1,"end_line":15,"max_bytes":4096,"include_line_numbers":false}
```

- Chỉ truyền `path` thì mặc định đọc dòng 1–80, tối đa 64 KiB `content` và có `numbered_content`. Tắt bản đánh số không đổi nội dung `content`. Range tính từ 1, gồm cả hai đầu, tối đa 500 dòng/request; giới hạn source là 2 MiB. Không gửi `project_id`, root, workspace ID hoặc transaction ID trong arguments.
- Khi còn dữ liệu và `next_byte_offset` là `null`, dùng `next_line` làm `start_line` cho đoạn kế. Nếu bị cắt giữa dòng, đọc lại dòng đó với byte limit lớn hơn trong giới hạn; `next_byte_offset` chỉ là output, không truyền ngược vào request. Đối chiếu `source` và `sha256` trước khi ghép đoạn để tránh trộn hai snapshot.
- Đọc bản đang sửa trong **cùng phiên MCP**: Modified/Created trả `source=staged`; Deleted trả `file_not_found` ngay, không đọc bản disk. Không cần `edit_commit` chỉ để đọc. Xem [guide.md](guide.md) cho contract và mã lỗi đầy đủ.

## 3. Xem giao diện compact riêng

Tại root ForgeRust, chạy `cargo run --example tool_preview`. Trong terminal tương tác: `v`/`Enter` mở hoặc thu gọn, phím mũi tên cuộn, `Esc` thu gọn và `q` thoát. Demo dùng dữ liệu mẫu, không gọi `file_read` thật và không thay renderer Codex/Claude. Range ngắn trong MCP làm giảm **payload thực tế**; đó không phải tính năng preview có thể bung lại. Xem [báo cáo Phase 5](../code-grep/phase-5/report.md) nếu cần theo dõi tích hợp renderer.

## 4. Đọc đúng bằng chứng Remote CI

Theo report, cả hai run dưới đây thuộc SHA `271f1598c58f64b8221877853f5277c8d761fcfb`:

| Workflow | Kết quả báo cáo |
| --- | --- |
| [Phase 4 Edit Workspace and Publication Gate](https://github.com/tienlavan77/rustforge/actions/runs/48732704145) | **PASS** cho workflow này. |
| [Phase 3 Search Validation](https://github.com/tienlavan77/rustforge/actions/runs/48732704153) | **FAIL**, exit 101: `mcp_disaster_recovery` và `skill_search` fail. Chưa có bằng chứng quy lỗi cho `file_read`. |

**Không gọi toàn bộ Remote CI là PASS** và không dùng CI hay `tools/list` làm bằng chứng UI. Khi ghi nhận lần thử mới, tách kết quả cấu hình project, catalog stdio, lần gọi thật từ host và thao tác UI. Chỉ ghi PASS cho bước thực sự đã chạy; dùng metadata đã lọc thay vì log raw file content hoặc credential.
