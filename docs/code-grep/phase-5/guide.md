# Phase 5 — Terminal tool viewer

## Phạm vi hiện tại

Đã có renderer độc lập tại `src/cli/tool_display.rs` và client fixture tương tác `examples/tool_preview.rs`. Chưa có ACP adapter cho Codex/Claude và chưa gắn renderer vào các phiên agent bên ngoài. Chạy `forgerust mcp-server` vẫn giữ nguyên JSON-RPC, không thay cách Codex/Claude in input hoặc result.

Renderer không đọc/ghi file, không dùng CodeCache, không gọi mutation tool hoặc database. Adapter phải chuyển event hoàn chỉnh thành `ToolEvent`; không chuyển fragment JSON thô.

## Chạy thử

Tại root ForgeRust:

```bash
cargo run --example tool_preview
```

Đây là 128 dòng fixture công khai, không đọc source hay sửa project. Mặc định hiển thị ba dòng và báo còn 125 dòng chưa hiện.

Phím trên terminal TTY:

- `v` hoặc Enter: mở rộng/thu gọn.
- ↑/↓ và PageUp/PageDown: cuộn.
- Esc: thu gọn.
- `d`: mở/đóng diff fixture.
- `c`: gửi intent xác nhận; ví dụ không thực hiện commit.
- `s`: giả lập generation đổi để kiểm tra xóa nội dung cũ và trạng thái stale.
- `q`: thoát viewer; terminal raw mode/alternate screen được khôi phục.

Resize terminal để kiểm tra reflow. Dùng `--receiving` để giả lập event đang nhận; không cho mở rộng fragment. Đây là fixture tổng hợp, không phải live agent stream.

```bash
cargo run --example tool_preview -- --receiving
cargo run --example tool_preview -- --machine
```

Non-TTY tự dùng compact text tĩnh không ANSI; `--machine` không xuất display bytes. Đây không phải chế độ JSON mới và không thay `--json` của CLI hiện hành.

## Hợp đồng adapter

`Visibility::MetadataOnly` là mặc định. Chỉ adapter có policy tin cậy được chọn `ApprovedContent`; không deserialize quyền này từ tool args/result. Extension không quyết định nội dung có được phép xem.

Preview tối đa ba dòng logic, 120 cột mỗi dòng, 512 byte UTF-8 sau xử lý. Nội dung mở rộng/diff giữ tối đa 32 KiB và 1.024 dòng mỗi phần; có thông báo giới hạn. Số dòng ẩn là của excerpt/result được cấp, không suy ra số dòng toàn file. Dòng dài bị cắt ngang không tăng số dòng bị ẩn.

Path tuyệt đối, traversal, control hoặc metadata không an toàn bị ẩn. Control terminal và bidi formatting trong content được thay thế trước hiển thị. Tool lạ, failed event, metadata-only và receiving event không giữ body.

Adapter phải gọi `invalidate` khi workspace/generation đổi, rồi nạp event mới qua viewer mới. `Confirm` chỉ trả intent; adapter có trách nhiệm chạy flow review/approval riêng. Không coi việc xem preview hoặc nhấn phím là quyền commit.

Không log nội dung mở rộng. Renderer chỉ giữ text đã sanitize, không sửa `ToolEvent` gốc hoặc result gửi agent.

## Kiểm tra

```bash
cargo test --test tool_display -- --test-threads=1
cargo build --example tool_preview
python3 scripts/test-tool-preview.py
```

Test production staging/commit dùng FileService và disposable MariaDB fixture; cần test database account cấu hình đúng quyền. PTY harness dùng fixture công khai, không tạo file trong system tmp và luôn thu hồi process con.

Giới hạn còn lại: chưa có live ACP/client adapter nối tool-result thật vào terminal viewer. PTY fixture và test staging riêng không thay thế evidence live client đó.
