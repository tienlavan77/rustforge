# Agent ACP — Phase 1, Revision 1: Kết nối trực tiếp và stream text

> Trạng thái: **kế hoạch, chưa triển khai**. Chi tiết hóa P0/P1 trong [kế hoạch tổng](../revision-1.md).

## 1. Mục tiêu và phạm vi

ForgeRust CLI mở một phiên ACP qua stdio với adapter Codex hoặc Claude Code, gửi một prompt, hiển thị text ngay khi nhận được và dọn tiến trình khi xong hoặc khi người dùng hủy.

```text
ForgeRust CLI ↔ ACP qua stdio ↔ adapter Codex hoặc Claude Code → dịch vụ trực tiếp của backend
```

Giao diện dự kiến: `forgerust agent run --backend codex` và `forgerust agent run --backend claude`. Đây chưa phải lệnh có sẵn. Bản đầu chỉ cần một tiến trình adapter, một phiên và một lượt prompt cho mỗi lần chạy.

**Ngoài phạm vi:** MCP tools của ForgeRust, project binding vào agent, renderer mở/thu gọn tool result, gateway bên thứ ba, resume, chỉnh sửa overlay và duyệt commit. Phase 1 chỉ stream text; không cấp cho adapter quyền thao tác project.

## 2. Bước 1 — Xác minh contract từng adapter

Đối chiếu `agentclientprotocol/rust-sdk`, `codex-acp` và `claude-agent-acp` từ bản tham khảo đã tải hoặc tài liệu upstream tương ứng. Ghi commit/version thực tế; không suy từ adapter này sang adapter kia.

Với mỗi backend, xác minh lệnh khởi động, runtime cần có, phiên bản ACP, cách authenticate trực tiếp, trình tự khởi tạo/mở phiên/gửi prompt, loại notification chứa text, tín hiệu hoàn tất, khả năng cancel và cách vô hiệu hóa tool/config kế thừa. Ghi rõ mục nào đọc từ tài liệu, mục nào đã thử. Chưa chốt tên env hoặc cờ CLI trước khi xác minh. Không tự cài adapter hay tự đăng nhập khi chạy lệnh ForgeRust.

## 3. Bước 2 — Tách transport, lifecycle và output

- **Adapter launcher:** map `codex`/`claude` sang executable và tham số do host cấu hình; spawn trực tiếp, không ghép shell command. Báo lỗi rõ khi thiếu binary, phiên bản không hỗ trợ hoặc chưa xác thực. Không nhận executable, endpoint hay credential từ prompt.
- **ACP client:** dùng Rust SDK nếu đáp ứng contract và phiên bản đã xác minh. Thực hiện handshake → tạo phiên → gửi prompt → nhận cập nhật → nhận kết quả cuối. Ghép response với đúng request, lọc cập nhật theo session, dung nạp notification không hỗ trợ mà không hiển thị raw payload. Giới hạn frame/buffer; không trộn stderr với stdout protocol.
- **Terminal output:** ghi text delta ngay khi có, không đợi gom cả câu trả lời. Dùng text thuần, lọc control sequence không tin cậy; thông báo lỗi vận hành đi stderr. Không in raw JSON, key, auth header, stderr thô hoặc transcript vào log. Chưa dùng `CompactRenderer` ở phase này.
- **Hủy và cleanup:** khi `Ctrl-C`, gửi cancel theo capability đã xác minh; nếu không hỗ trợ hoặc không dừng trong thời hạn thì kết thúc adapter và thu hồi tiến trình con mà launcher sở hữu. Áp timeout riêng cho khởi tạo/lượt chạy và bảo đảm cleanup khi handshake lỗi, EOF sớm hoặc lỗi ghi terminal. Phân biệt hoàn tất, bị hủy, timeout và lỗi; có text đã in không đồng nghĩa lượt chạy thành công. Không tự retry prompt.

## 4. Bước 3 — Chạy trong phạm vi an toàn

- Dùng working directory tạm không chứa source hay dữ liệu người dùng; không kế thừa cấu hình project, MCP server, hook hoặc tool ngoài dự kiến. Không đưa project thật vào adapter. **Đổi working directory không phải sandbox:** xác minh built-in filesystem/shell đã được vô hiệu hóa hoặc bị giới hạn bằng cơ chế cưỡng chế phù hợp. Không tự duyệt permission request. Nếu không dựng được profile an toàn, ghi backend `BLOCKED` cho live smoke test.
- Profile direct chỉ dùng cơ chế xác thực chính thức đã xác minh cho adapter; không nhận gateway tùy ý, không truyền key qua command line hay lưu trong repo. Không vô tình dùng endpoint override kế thừa. Test tự động không dùng key thật hoặc gọi dịch vụ bên ngoài.
- Live smoke test chỉ sau khi người dùng cho phép gửi prompt mẫu không nhạy cảm và chấp nhận chi phí có thể phát sinh. Không gửi source, diff hoặc secret.

## 5. Bước 4 — Kiểm thử và nghiệm thu

| Kiểm tra | Bằng chứng cần có |
|---|---|
| Fake adapter qua stdio | Handshake, tạo phiên, prompt; ít nhất một text delta hiển thị **trước** response cuối; completion hợp lệ mới báo thành công. |
| Lỗi và hủy | Thiếu adapter, lỗi handshake, frame quá giới hạn, EOF trước completion, timeout, `Ctrl-C`; có ca adapter không phản hồi cancel. Xác nhận không còn tiến trình do test tạo sau khi thoát. |
| Phạm vi và output | Không cấp MCP/project tools, không tự duyệt permission, không lộ credential trong log; stderr không phá protocol và text chứa control sequence không điều khiển terminal. |
| Codex direct và Claude Code direct | Hai smoke test riêng bằng CLI thật: ghi adapter/version, text xuất hiện khi lượt chạy còn mở, kết quả hoàn tất, cancel và cleanup. Chỉ dùng prompt mẫu đã được duyệt. |
| Regression | `cargo fmt --all --check`, `cargo check --all-targets`, test ACP và full all-target theo [kế hoạch tổng](../revision-1.md) sau source change cuối; ghi exit code, pass/fail/ignored và blocker. |

Khi triển khai, ghi kết quả vào `docs/agent-acp/phase-1/report.md`. Tách kết quả fixture và live theo backend; nếu mock pass hoặc chỉ một backend chạy được, ghi đúng phạm vi đã kiểm chứng, giữ toàn Phase 1 **PARTIAL**. Chỉ nghiệm thu Phase 1 khi hai backend đạt gate trực tiếp và regression pass. Kết quả này không thay thế nghiệm thu MCP/renderer ở Phase 2, gateway ở Phase 3 hay edit overlay ở Phase 4.
