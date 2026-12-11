# ForgeRust Agent ACP — Revision 1: Tích hợp theo từng phần

> Trạng thái: kế hoạch, chưa triển khai. Tách riêng khỏi `file_read`, `rust_check` và nghiệm thu renderer Phase 5. Không cài adapter, cấu hình credential hay gửi dữ liệu ra ngoài trong revision tài liệu này.

## 1. Kiến trúc mục tiêu

```text
Người dùng ↔ ForgeRust CLI (Rust) ↔ ACP stdio ↔ adapter Codex hoặc Claude Code
                                                ├─ MCP stdio → ForgeRust tools
                                                └─ HTTPS → endpoint trực tiếp hoặc gateway đã duyệt
```

- **ACP** điều khiển phiên agent và nhận cập nhật. **MCP** để agent gọi tool ForgeRust. **Gateway** nằm trên đường gọi API model, không thay thế ACP hay MCP.
- Codex và Claude Code là hai backend riêng. Mỗi backend có profile endpoint, auth và capability riêng. Không giả định custom gateway tương thích với cả hai.
- ForgeRust sở hữu terminal của lệnh mới. Không thay đổi giao diện Codex CLI hay Claude Code khi chạy trực tiếp.

## 2. P0 — Khảo sát và chốt contract

Đối chiếu ACP Rust SDK, `codex-acp` và `claude-agent-acp` từ các bản tham khảo đã tải hoặc tài liệu upstream đúng phiên bản. Ghi repo, revision và tách khả năng **đọc từ tài liệu** khỏi khả năng **đã chạy thử**.

Lập ma trận riêng cho từng adapter: lệnh khởi động; protocol version; mở phiên, prompt, stream, cancel; truyền MCP stdio; loại sự kiện tool; khả năng kiểm soát tool mặc định; hỗ trợ endpoint custom; nguồn credential và cơ chế auth. **Không chốt tên biến môi trường, cờ CLI hoặc định dạng auth trước khi xác minh.** Lệnh ForgeRust dự kiến: `forgerust agent run --backend codex|claude`; chưa phải lệnh có sẵn.

**Gate:** có phương án rõ ràng để chạy profile direct cho từng adapter. Gateway nào chưa xác minh thì ghi `UNVERIFIED`, không cản trở phát triển direct.

## 3. P1 — ACP client và vòng đời adapter

- Thêm module ACP cho ForgeRust CLI, bắt đầu với stdio. Host chọn executable/version đã biết, không nhận lệnh shell, đường dẫn binary hay biến môi trường tùy ý từ prompt hoặc tool input.
- Xử lý initialize, mở phiên, prompt, text updates, completion, cancel, timeout, adapter exit và cleanup. Giới hạn frame, buffer, và stderr đã lọc; tách stdout protocol khỏi log. Bản đầu không cần resume hay nhiều phiên đồng thời.
- Xử lý riêng hoàn tất lượt prompt, mất transport và người dùng hủy; không báo thành công chỉ vì có text. Không tự chạy lại prompt đã phát sinh tool call.

**Gate:** fake adapter test lỗi giao thức, stream từng phần, cancel và cleanup; smoke test riêng cho Codex và Claude với prompt vô hại, không truyền source, sau khi được đồng ý cho chạy thử có thể phát sinh phí.

## 4. P2 — MCP thật, chỉ đọc

- ForgeRust xác minh project từ ngữ cảnh host rồi cấu hình MCP stdio tương ứng. Không lấy project ID, root hay workspace ID từ prompt. Giữ kết nối theo phiên để sau này có thể duy trì overlay.
- Chỉ cấp `file_read`, `code_read`, `code_search`, `code_grep` cho profile thử nghiệm. Chặn tại lớp admission thực thi; ẩn khỏi `tools/list` không thay thế cho từ chối `tools/call`.
- Nếu tuyên bố **chỉ đọc**, cũng phải tắt đường ghi/thi hành riêng của adapter (shell, filesystem, tool ngoài allowlist) hoặc chạy adapter trong môi trường cưỡng chế giới hạn tương ứng. Nếu không làm được với một backend, không bật profile đó trên project thật.

**Gate:** hai backend được kiểm chứng riêng trên fixture, `file_read` trả nội dung đúng project, cross-project và mutation bị từ chối; không có ghi disk ngoài phạm vi cho phép.

## 5. P3 — Gateway bên thứ ba và credential

- Tách profile `direct` (baseline) và profile `gateway` theo backend. Host quản lý endpoint HTTPS đã duyệt, backend, model được phép và **tham chiếu secret**. Không nhận URL, header hay key từ prompt, tool args hoặc CLI input tự do; không cho redirect chuyển credential sang origin khác.
- Ưu tiên gateway giữ upstream key; adapter chỉ nhận credential gateway giới hạn quyền/thời hạn nếu hỗ trợ. Nếu bắt buộc đưa credential vào tiến trình adapter, dùng cơ chế được adapter hỗ trợ và giới hạn môi trường truyền xuống; kiểm tra không lộ sang MCP child, prompt, log, stdout, lỗi, file cấu hình repo hoặc transcript. Không đưa key thật vào fixture.
- Xác minh riêng từng cặp adapter × gateway: API cần thiết (ví dụ Responses cho profile Codex, Messages cho profile Claude, xác nhận theo phiên bản), auth/header, model routing, streaming không bị buffer, tool use/result, lỗi `401`/`403`/`429`, stream ngắt giữa chừng và cancel. Gateway quảng cáo “compatible” hoặc trả được một câu text chưa đủ. Nếu không tương thích, giữ direct hoặc đánh dấu unsupported; không tự chuyển endpoint, provider hay retry prompt có tác dụng phụ.
- Gateway có thể thấy prompt và phần code/tool results được gửi vào model. Chỉ bật cho project đã duyệt chính sách dữ liệu: nơi xử lý, lưu giữ, log và quyền truy cập. Smoke test dùng dữ liệu mẫu không nhạy cảm; chạy live bằng key thật chỉ sau khi người dùng chấp thuận gateway, dữ liệu và chi phí.

**Gate:** test transport với gateway giả trước; sau đó ghi bằng chứng live đã lọc cho từng cặp được hỗ trợ. Có thể chạy phần này song song với renderer sau khi ACP direct ổn định; không bắt P4 chờ một gateway chưa được duyệt.

## 6. P4 — Nối renderer terminal

- Ánh xạ text và tool updates theo session/call ID; phân biệt preview đang nhận, hoàn tất và lỗi. Kiểm tra adapter có gửi **nội dung kết quả MCP** cho host hay chỉ metadata. Nếu chỉ có metadata, hiển thị trạng thái; không gọi lại tool hay dựng preview giả. Nếu cần kênh preview riêng, thiết kế và duyệt riêng về quyền, giới hạn và correlation trước khi làm.
- Tái sử dụng renderer hiện có: mặc định 3 dòng, `v`/`Enter` mở hoặc thu gọn, cuộn, `Esc`, resize. Không in fragment JSON, không thay đổi payload MCP, không để preview nhạy cảm lộ qua terminal/log, không thêm ANSI vào output machine-readable.

**Gate:** PTY với một lượt `file_read` thật cho từng backend công bố hỗ trợ preview: hiện 3 dòng → mở → cuộn → thu gọn. Nếu backend chỉ có metadata thì ghi rõ giới hạn; demo không thay thế bằng chứng live.

## 7. P5 — Edit overlay và duyệt commit

- Chỉ bật sau khi profile đọc pass. Giữ workspace RAM theo phiên MCP; cấp riêng quyền stage, xem diff và ghi disk. `edit_commit` cần người dùng duyệt đúng project, workspace và generation/diff; hủy duyệt khi trạng thái đổi. Ý định từ agent không phải phê duyệt của người dùng.
- Chặn đường ghi trực tiếp qua filesystem/shell nếu yêu cầu mọi sửa đổi đi qua overlay. Khi chưa cưỡng chế được, giữ profile chỉ đọc. Xử lý cancel/disconnect theo vòng đời workspace, không tự commit, không cam kết resume overlay RAM sau khi tiến trình chết.

**Gate:** stage → thấy diff → từ chối không đổi disk; phê duyệt cũ bị từ chối nếu generation đổi; duyệt đúng mới ghi qua FileService. Kiểm tra cleanup và không ảnh hưởng MCP standalone hiện tại.

## 8. Báo cáo và nghiệm thu

Ghi theo backend, adapter version, profile `direct`/`gateway`, quyền `read-only`/`edit`, trạng thái stream/tool/preview, kết quả test và cleanup. Tách `PASS`, `FAIL`, `BLOCKED`, `UNSUPPORTED` và evidence mock/live; không log key, raw staged content hoặc source nhạy cảm. Chạy fmt/check, targeted regression và full all-target sau thay đổi cuối; ghi lệnh, exit code và test ignored riêng. Không tuyên bố có gateway, preview hay chỉnh sửa khi mới pass luồng direct chỉ đọc. Không dùng kết quả ACP để tự động đóng Phase 5 nếu còn thiếu gate trong báo cáo Phase 5.
