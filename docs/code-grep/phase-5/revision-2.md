# Phase 5 — Revision 2: Hiển thị compact cho tool thật trong terminal

> [Report](report.md) ghi nhận renderer và PTY demo đã có, nhưng Phase 5 vẫn **PARTIAL**. Lần thử gần nhất gọi `file_read` qua ForgeRust MCP sau reconnect đã trả `disk`, dòng 1–15, 774 byte và `next_line=16`. Điều đó xác nhận tool đọc thành công trong phiên đã thử; nó không xác nhận renderer của Codex đã được tích hợp.

## 1. P0 — Thiết kế ACP trước khi tích hợp

**Chưa được coi là đã chọn hoặc triển khai ACP adapter.** ForgeRust hiện mới có MCP server, `file_read` và renderer độc lập. Cần thiết kế và chốt contract ACP trước khi viết adapter hoặc khẳng định có thể chạy Codex/Claude qua ACP.

### 1.1. Phạm vi cần chốt

- **Transport:** ACP chạy qua stdio, socket hay HTTP nội bộ; process nào sở hữu stdin/stdout và process nào render terminal.
- **Agent lifecycle:** start, initialize, session create, prompt, tool update, permission request, cancel, exit và restart.
- **Session binding:** mỗi ACP session phải bind đúng ForgeRust project/session; không nhận `project_id`, root, workspace ID hoặc transaction ID từ prompt/tool input.
- **MCP wiring:** agent adapter dùng MCP stdio nào, cách truyền environment, cách cô lập project và cách dọn child process.
- **Event model:** text delta, tool call, tool result, permission, error, completion, cancellation và stale/generation event; mỗi event cần correlation ID và sequence để không render sai thứ tự.
- **Content policy:** renderer được nhận content nào, content nào chỉ giữ cho agent; redaction, byte/line bounds, UTF-8 và không log raw staged bytes.
- **Approval boundary:** `edit_commit` phải đi qua approval gate; `edit_diff` chỉ là review; cancel/disconnect không được tự commit.
- **Backend capability:** Codex và Claude có thể khác event, auth, resume và permission semantics; không dùng một adapter giả định hai backend giống nhau.

### 1.2. Sản phẩm thiết kế bắt buộc

Trước implementation, tạo tài liệu/diagram cho:

```text
ForgeRust terminal host
  ├─ ACP transport/session manager
  ├─ backend adapter (Codex hoặc Claude)
  ├─ event normalizer + correlation/ordering
  ├─ approval/policy gate
  ├─ CompactRenderer
  └─ MCP stdio connection → ForgeRust tools
```

Thiết kế phải nêu rõ ai sở hữu terminal raw mode, ai đọc keyboard, ai gửi prompt, ai chạy MCP tool và cách shutdown khi host/agent/MCP chết. Chọn một backend đầu tiên để prototype, nhưng chỉ gọi là **design/prototype** cho đến khi có smoke live. Không thiết kế xong mà tự claim ACP đã tích hợp.

### 1.3. Các phương án cần đánh giá

1. **ForgeRust làm ACP client + terminal host:** kiểm soát renderer và approval tốt, nhưng phải implement session/event lifecycle.
2. **Sidecar ACP adapter:** ForgeRust giao tiếp với adapter process; triển khai nhanh hơn nhưng cần quản lý process, version và event compatibility.
3. **TUI Codex/Claude gốc:** không kiểm soát renderer của host; chỉ dùng nếu client có extension/hook được xác minh.

Chọn phương án sau khi kiểm tra API/transport thực tế của adapter; không lấy repository tham khảo làm bằng chứng runtime tương thích.

## 2. P1 — Prototype transport và session lifecycle

- Chạy adapter trong fixture project an toàn, chưa bật mutation/commit.
- Chứng minh initialize → create session → prompt → event stream → cancel/exit.
- Ghi capability và event thực tế bằng metadata đã lọc; không lưu credential, raw source hay full tool payload.
- Chứng minh child process/stdin/stdout/stderr separation, timeout, crash và cleanup.
- Chưa nối `edit_commit` hoặc claim live `file_read` renderer ở bước này.

## 3. P0 — Xác minh đường đi của tool event thật

1. Dùng ACP Rust SDK và Codex ACP adapter đã tải làm tài liệu tham khảo; chốt phiên bản adapter thực sự chạy trong smoke. Kết nối một project test đã đăng ký qua project-bound MCP stdio; không mở tool qua HTTP/global.
2. Gửi prompt yêu cầu đọc một file fixture bằng đúng ForgeRust `file_read`; đối chiếu một lần MCP call thành công với tool update của ACP bằng định danh call và thứ tự sự kiện. Ghi metadata đã lọc, không lưu raw code, prompt, credential hoặc toàn bộ JSON.
3. Xác minh adapter có chuyển **nội dung kết quả đọc** cho ACP client hay chỉ có trạng thái/kết quả đã tóm tắt. Nếu thiếu nội dung cần thiết, ghi rõ giới hạn và dừng nghiệm thu đường mở rộng. Bước kế tiếp là bổ sung support vào adapter hoặc thiết kế kênh presentation riêng có xác thực, cùng session và correlation; không gọi lại `file_read` để giả lập kết quả gốc, vì snapshot có thể đã thay đổi.

## 4. P0 — Nối với `src/cli/tool_display.rs`

- Map tool event hoàn tất sang kiểu event renderer; lấy preview từ `content`, không nhân bản `numbered_content` hoặc in cả JSON. Khi đang nhận dùng trạng thái `Đang nhận nội dung`; không mở fragment chưa hoàn chỉnh. Event lỗi/không nhận diện hoặc chưa được phép hiển thị chỉ có metadata.
- Bản gọn hiện tên tool, path đã làm sạch, nguồn/range và tối đa 3 dòng, 120 cột/dòng, 512 byte. Báo số dòng ẩn **trong phần kết quả đã nhận** nếu biết chính xác. Nếu `truncated=true`, báo riêng rằng tool còn dữ liệu chưa trả; không coi `total_lines - 3` là số dòng có thể mở.
- Trong TTY: `v`/`Enter` mở hoặc thu gọn, phím mũi tên/PageUp/PageDown cuộn, `Esc` thu gọn, `q` đóng viewer. Giữ giới hạn bản mở rộng 32 KiB và 1.024 dòng/section; báo rõ nếu bị giới hạn. Khi workspace generation không còn khớp, đánh dấu stale và xóa phần nội dung giữ để xem lại. Toggle không gọi tool lại, không ghi disk và không thay đổi approval.
- Giữ nguyên payload bounded agent nhận từ MCP. Non-TTY chỉ có tóm tắt tĩnh không ANSI; machine mode không lẫn display bytes vào dữ liệu có cấu trúc. Giữ chính sách sanitization, content approval và dọn TTY/child process khi hủy hoặc lỗi. Không cấp thêm quyền shell, sửa file hoặc commit cho smoke chỉ đọc.

## 5. Nghiệm thu

| Bước | Bằng chứng cần có |
| --- | --- |
| Runtime MCP | Codex gọi `file_read` thật trên đúng project; path, source, range và byte count đúng. |
| Hiển thị thật | PTY bắt đầu từ lệnh chạy terminal ForgeRust với adapter thật: preview 3 dòng, `v` mở, cuộn, `v`/`Esc` thu lại; khớp kết quả đã nhận trong giới hạn renderer. Toggle không phát sinh call thứ hai. |
| Bảo toàn dữ liệu | Kiểm tra giới hạn renderer không làm đổi `content`, checksum, continuation hoặc JSON-RPC; thêm trường hợp UTF-8, upstream truncation, metadata-only và staged invalidation. |
| Chế độ khác | Non-TTY và machine output tách biệt; hủy/thoát trả terminal về trạng thái ban đầu. |
| Regression | Chạy `cargo fmt --all --check`, `cargo check --all-targets`, `git diff --check`, các suite `tool_display`, `file_read`, `mcp_stdio`, PTY hiện có và full `cargo test --all-targets --no-fail-fast -- --test-threads=1`. Ghi counts/exit code; nếu lỗi timing daemon tái diễn, ghi fail và điều tra, không dùng rerun riêng để thay full pass. |

Sau khi luồng Codex đạt, áp dụng cùng contract cho Claude qua adapter riêng và ghi kết quả riêng cho từng backend. Cập nhật [report.md](report.md) với phiên bản, command, test counts và các bước chưa chạy. Chỉ chuyển Phase 5 khỏi **PARTIAL** khi có ít nhất một adapter live được hỗ trợ đạt kiểm tra end-to-end và full aggregate exit 0; không suy ra hỗ trợ backend khác hay TUI gốc.
