# `code_grep` Phase 5 — Thu gọn nội dung tool trên terminal

> Trạng thái: **PLAN — chưa triển khai**  
> Baseline: [Báo cáo `code_grep` Phase 1–4](../report.md), [nghiệm thu Phase 4](../phase-4/report.md)

## 1. Mục tiêu và phạm vi

Khi agent đọc hoặc sửa file, terminal chỉ hiện thông tin cần để theo dõi: tool, trạng thái, path an toàn, bản xem trước ngắn và lượng nội dung bị ẩn. Áp dụng cho **mọi nội dung văn bản** (`.rs`, `.md`, `.toml`, `.sql`, `.json`, v.v.), dựa trên độ dài và chính sách hiển thị, không dựa trên đuôi file.

Đây là thay đổi **lớp hiển thị dành cho người dùng**. Không thay schema/result MCP, không thêm logic cắt nội dung trong tool, không đổi `--json` hoặc stdout JSON-RPC, không thay bytes staged hoặc content ghi khi commit. Agent vẫn nhận kết quả đầy đủ trong giới hạn hiện tại của tool. `code_read` vẫn symbol-only; `file_read` và tích hợp ACP cho Codex/Claude là workstream riêng. Phase 5 có thể làm renderer độc lập trước rồi gắn vào ACP sau.

## 2. P0 — Xác định nơi đang in dài

- Tái hiện bằng file Rust và Markdown fixture, ghi rõ **client nào** in, và phần bị in là **input** (`content`, replacement, patch), **result** (`code_read`, `edit_diff`), hay **stream update**. Chỉ giữ output thử nghiệm đã loại nội dung nhạy cảm.
- Nếu output đến từ client bên ngoài, ForgeRust MCP server không điều khiển renderer đó. Dùng config/renderer của client nếu hỗ trợ; nếu không, ghi rõ giới hạn. Không rút payload MCP để sửa giao diện bên ngoài.
- Nếu là ForgeRust CLI, chọn chỗ nhận event/result trước khi format text. Ví dụ [`execute_search`](../../../src/cli/commands/project.rs#L77) đã tách nhánh text và JSON; đây là tham chiếu phân lớp, không phải kết luận nó là nguồn in `write_file`.

## 3. P0 — Quy tắc hiển thị mặc định

| Tool/event | Terminal ở chế độ compact |
| --- | --- |
| `write_file` | Tên tool, path tương đối đã xử lý an toàn, trạng thái `staged`, tổng số dòng nếu biết. Xem trước tối đa 3 dòng nếu nội dung được phép hiển thị. |
| `edit_file`, `apply_patch`, `delete_file` | Path hoặc số file bị ảnh hưởng và trạng thái. Không echo replacement, raw patch hay nội dung file bị xóa. |
| `code_read` | Path/symbol, khoảng dòng và vài dòng đầu nếu được phép; giữ nguyên response dành cho agent. Áp dụng tương tự cho `file_read` khi có tool đó. |
| `code_grep` | Tổng match nếu tool cung cấp và số match đang hiển thị; phân biệt match bị ẩn tại terminal với kết quả đã bị tool giới hạn. |
| `edit_diff` | Số file, số dòng thêm/xóa nếu metadata hoặc format diff cho phép tính chính xác; mặc định không in toàn patch. Có thao tác riêng để xem phần diff được cấp quyền trước khi duyệt commit; nếu tool đã cắt diff, báo rõ chưa xem được toàn bộ. |
| `edit_status`, `edit_commit`, `edit_discard` | Trạng thái và số path khi có; phân biệt staged, đã commit xuống disk, và đang chờ post-processing nếu tool báo. Không in lại nội dung. |
| Stream tool input | Hiện một dòng tiến độ như `Đang chuẩn bị nội dung…`; không in fragment JSON hay raw body. Chỉ dựng preview từ event hoàn chỉnh và được phép hiển thị. |
| Tool lạ, payload lỗi, event thiếu metadata | Hiện tên tool và trạng thái an toàn; không fallback sang dump raw JSON, không đoán số đếm. |

Giới hạn đề xuất cho preview: **3 dòng**, **120 cột hiển thị mỗi dòng**, và **512 byte UTF-8 sau xử lý** cho phần preview. Cắt ở ranh giới UTF-8 hợp lệ và đánh dấu dòng bị cắt. Đếm theo dòng logic (LF/CRLF, không tính newline cuối thành một dòng rỗng); dòng dài bị cắt ngang không làm tăng số dòng bị ẩn. Khi response chỉ là trích đoạn, nếu biết thì ghi `… còn N dòng trong kết quả này chưa hiển thị`, không suy ra số dòng của cả file. Khi thiếu tổng, ghi `… còn nội dung chưa hiển thị`.

Ví dụ cho file Rust 128 dòng, có quyền hiển thị preview:

```text
✓ write_file  src/agent/client.rs — staged, chưa ghi xuống disk
  use serde::Deserialize;
  use tokio::process::Command;
  use std::path::Path;
  … còn 125 dòng chưa hiển thị
```

## 4. P1 — Thiết kế và triển khai

1. Tạo projector từ event/result có kiểu sang view model chỉ chứa metadata an toàn, các dòng preview đã giới hạn và lý do bị ẩn. Không sửa object gốc; renderer không gọi FileService, đọc cache hoặc điều khiển commit.
2. Mặc định **chỉ metadata** khi chính sách không cho phép hiển thị nội dung, không phân loại được độ nhạy hoặc không có metadata tin cậy. Không dựa riêng vào extension hay regex để kết luận không có bí mật. Event không tin cậy có thể chứa ANSI/OSC, CR, ký tự điều khiển hoặc path gây giả mạo; escape/loại trước khi in, và áp giới hạn cả sau khi escape. Không in absolute root, credential, token, raw args hay response body trong log, tracing, thông báo lỗi hoặc artifact.
3. Nối chế độ compact vào output text của client do ForgeRust kiểm soát. Với terminal tương tác có thể cập nhật một dòng tiến độ; với output redirect/non-TTY, dùng text tĩnh không ANSI khi ở chế độ người đọc. Giữ nguyên stdout cho `--json` và MCP stdio; không chèn tiến độ vào kênh machine-readable.
4. Triển khai toggle **ngay trong terminal tương tác**, không yêu cầu mở UI/web riêng. Renderer cần nhận biết TTY và quản lý một vùng output riêng cho từng tool event:
   - trạng thái mặc định là `Collapsed`, chỉ hiện summary và preview tối đa 3 dòng;
   - nhấn `Enter` hoặc `v` chuyển sang `Expanded`, hiển thị toàn bộ payload đã được giới hạn an toàn và cho phép cuộn bằng `↑/↓`, `PageUp/PageDown`;
   - nhấn `v` hoặc `Esc` lần nữa chuyển về `Collapsed`;
   - nhấn `d` mở/đóng diff bounded, `c` chỉ mở flow xác nhận commit, không tự commit;
   - nhấn `q` đóng vùng xem chi tiết và trở về prompt/stream chính;
   - hiển thị thanh trạng thái như `[v] mở rộng [↑↓] cuộn [Esc] thu gọn [d] diff [q] đóng`, nhưng không chèn các phím này vào stdout machine-readable;
   - khi agent đang stream, không cho toggle trên fragment chưa hoàn chỉnh; hiển thị `Đang nhận nội dung…`, rồi tạo preview sau tool event hoàn tất;
   - khi generation/workspace thay đổi trong lúc đang mở, xóa nội dung cũ khỏi vùng render, báo `stale — cần tải lại`, và không coi phần đã xem là bằng chứng review mới;
   - resize terminal phải reflow preview/full view mà không làm thay đổi payload;
   - nếu stdin/stdout không phải TTY, tự động dùng output compact tĩnh và không phát ANSI/control sequence.

   Việc mở rộng chỉ là render lại payload đã giữ trong phiên hoặc yêu cầu một lần load bounded có kiểm soát; không gọi lại mutation tool, không thay đổi overlay, checksum, generation hay trạng thái commit. Không auto-log nội dung full view.
5. Viết hướng dẫn compact/chi tiết và giới hạn với client bên ngoài. Chỉ đánh dấu phần ACP hoàn tất khi có adapter thật chạy qua renderer, không suy diễn từ event giả lập.

## 5. P0 — Kiểm thử và nghiệm thu

- **Renderer:** fixture `.rs` và `.md` cùng 128 dòng đều hiện 3 dòng và báo 125 dòng còn lại; kiểm tra chính xác ở 0/1/3/4 dòng, LF/CRLF, newline cuối, một dòng cực dài, Unicode rộng và nhiều byte. Test phân biệt ellipsis trên một dòng dài với số dòng bị ẩn.
- **An toàn output:** input chứa escape terminal, path bất thường, token giả và fragment JSON; capture stdout/stderr/log để xác nhận không in raw fragment, không cho escape thực thi và preview bị ẩn khi policy không cho phép. Test tool lạ hoặc event lỗi không dump payload.
- **Không đổi dữ liệu:** dùng tool fixture qua production path, so nội dung/checksum staged và disk sau commit với dữ liệu gốc; so payload tool result trước/sau khi render. Kiểm tra terminal gọn hơn nhưng `--json` và MCP JSON-RPC không mất field, dòng hay bytes nội dung. `edit_discard` vẫn không ghi disk.
- **Điểm tích hợp thật:** chạy terminal TTY thật hoặc harness pseudo-terminal để kiểm tra key sequence `v`/`Enter` mở rộng, `↑/↓` và `PageUp/PageDown` cuộn, `Esc`/`v` thu gọn, `d` mở diff và `q` đóng vùng xem; kiểm tra resize/reflow, stream đang nhận, generation stale và chế độ non-TTY/machine-readable. Capture output chỉ sau redaction; không ghi raw content nhạy cảm vào log. Nếu chỉ test projector hoặc chưa thể sửa client ngoài, ghi rõ phạm vi chưa được verify.
- **Kiểm tra cuối:** `cargo fmt --all --check`, `cargo check --all-targets`, `git diff --check`, targeted tests của renderer/CLI và MCP stdio regression. Nếu thay đổi luồng CLI/MCP production, chạy thêm serial all-target theo gate repo và ghi kết quả theo exact SHA; tách passed/failed/ignored và local/remote. Không ghi Phase 5 accepted chỉ từ unit test.

**Definition of Done:** terminal của client trong phạm vi hiển thị gọn cho cả code và văn bản; báo đúng phần bị ẩn, không lộ raw payload trong stream/log, có cách xem diff được phép, và có kiểm thử tích hợp chứng minh preview không đổi bytes, wire contract hay quyền commit. Ghi evidence và giới hạn còn lại trong `docs/code-grep/phase-5/report.md` sau triển khai; không sửa trạng thái nghiệm thu Phase 4.
