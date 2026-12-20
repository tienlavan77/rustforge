# Báo cáo triển khai tool test Node.js

Ngày: 2026-12-20. Kế hoạch: [node-test-tools-plan.md](node-test-tools-plan.md).

## Trạng thái ban đầu

Chưa có báo cáo riêng cho workstream này. Trước thay đổi, execution catalog chỉ có cargo/git; runner chạy ở root project và chưa có Node/npm hoặc tùy chọn cwd. Kế hoạch là PLANNED, chưa có bằng chứng Node/npm qua MCP. Các failure Remote CI của commit trước vẫn là tồn đọng riêng, không được coi là đã xử lý trong patch này.

## Thay đổi mới

- Thêm tool `node` action=test, tham số cwd/files/name_pattern/concurrency; thêm `npm` action=test/run với script test/test:* và args chuyển nguyên vẹn sau `--`.
- Kiểm tra kiểu/field/giới hạn argument, chặn traversal, option injection qua tên file, glob và watch-enable argument; không có install/publish/npx hoặc shell command field.
- Resolve cwd/test file qua FileService, kiểm tra package.json ngay tại cwd và đọc bounded qua FileService; giữ project active guard và execution admission server-side.
- Đăng ký handler/schema/default Execution policy trong registry/server/persistence. Thêm vào EXECUTION_TOOLS; timeline validator sử dụng cùng catalog, không thêm một danh sách tên độc lập dễ lệch.
- MCP outer timeout 31 phút, runner Node/npm 30 phút mỗi invocation; không đặt tổng thời gian work hoặc số round.
- Dùng chung runner capture bounded 64 KiB mỗi stream; spawn argv không shell, env allowlist. Process group riêng trên Unix, kill group khi timeout/drop; timeout giữ output đã capture và chờ reap direct child trong cleanup deadline riêng 5 giây.
- Kết quả có argv/display command/cwd/project/exit code/stdout/stderr/thời gian/truncation/cleanup evidence. Test nonzero trả tool result để agent phân tích, không bị đổi thành lỗi upstream HTTP.
- CLI thêm nhãn Node/npm và hiển thị cwd/script/files/args trong compact tool call theo giới hạn renderer hiện hành. Thêm usage `src/modules/tools/tool-usage/node.md` và `npm.md`; validation error trả usage_ref và hướng dẫn đọc trước retry.
- Cập nhật expected builtin catalog trong test để phản ánh cargo/git/edit_review đã có và hai tool mới; vẫn kiểm tra chính xác số tool/capability/policy và bootstrap idempotence, không xóa assertion.

## Kiểm chứng local

Môi trường: Node v26.12.1, npm 12.2.1. Không gọi provider thật. Fixture HTTP bind loopback và dùng schema MariaDB disposable; file fixture tạo/đổi/xóa qua FileService.

| Lệnh | Kết quả |
|---|---|
| `cargo test --lib execution:: -- --test-threads=1` | 5 PASS, 0 FAIL, 0 ignored |
| `cargo test --lib chat_tools_roundtrip_preserves_guards -- --test-threads=1` | 1 PASS, 0 FAIL, 0 ignored; bao gồm node/npm |
| `cargo test --lib cli::commands::chat_session::live_wait::tests -- --test-threads=1` | 5 PASS, 0 FAIL, 0 ignored |
| `cargo test --test node_execution -- --test-threads=1` | 1 PASS, 0 FAIL, 0 ignored |
| `cargo test --test mcp_cli_tools_local_mutation fresh_registry_code_search_is_default_project_tool -- --test-threads=1` | 1 PASS, 0 FAIL, 0 ignored |
| `cargo fmt --all --check` | PASS |
| `cargo check --all-targets` | PASS; còn warning nền |
| `cargo build --bins` | PASS; build CLI và server debug |
| `git diff --check` | PASS |

Evidence lifecycle: test runner thật timeout và abort outer future, parent Node spawn descendant rồi truyền PID qua TCP loopback; kiểm tra /proc xác nhận cả parent/descendant dừng hoặc trở thành zombie chờ init reap. Test output bounded vẫn drain pipe. Không dùng test này để tuyên bố kill được daemon chủ động thoát process group.

Evidence MCP HTTP: tools/list có node/npm trong project và không có ở global; Node PASS/FAIL thật; npm test và run test:unit thật, args được chuyển tới runner, pretest/posttest chạy; cwd=ui giữ đúng project; path traversal, project override, missing script/package và malformed package JSON bị từ chối. Bootstrap/load persisted handlers chạy lại không nhân đôi tool.

Lần chạy fixture ban đầu phát hiện checksum precondition khi test ghi đè file mà thiếu expected checksum. Đã sửa fixture lấy checksum qua FileService, thêm catch-unwind để dọn root/schema trước khi truyền lại panic; lần chạy lại PASS. Schema/root của lần thất bại trước cũng đã được dọn theo đúng root fixture của task, không dọn schema/project của người dùng.

## Giới hạn và cách dùng

- Implementation và targeted local/MariaDB-MCP evidence đã PASS. Chưa chạy live provider/PTY end-to-end riêng cho Node/npm, full regression hoặc Remote CI mới; không nâng trạng thái CI cũ thành PASS.
- `cleanup=group_signalled_child_reaped` chỉ xác nhận signal group và reap direct child. Không báo mọi descendant đã được ForgeRust reap. Non-Unix runner hiện trả process_tree_cleanup_unsupported; chưa có evidence Windows.
- npm chạy script/lifecycle của project với quyền OS server, có thể đọc/ghi/network; root guard của tool không phải OS sandbox cho arbitrary test code. Dependencies phải có sẵn. stdout/stderr được trả khi invocation kết thúc; chưa thêm streaming từng dòng output process.
- Chưa bổ sung matrix riêng cho symlink race, profile change giữa request, detached daemon hoặc live client disconnect trong invocation npm dài. Các guard project/path/policy hiện hữu vẫn áp dụng.
- Không có migration schema mới: bootstrap persistent registry sẽ seed hai manifest khi server mới initialize. Không tự restart server đang phục vụ, không cài đè executable/config trong ~/.local/bin; binary mới nằm trong target/debug.
- Owner restart server bằng binary mới, mở lại terminal bằng CLI mới để dùng tool. Nếu chạy bản đã cài trong PATH thì cần install binary mới trước. Prompt thử: “Đọc package.json, xác định script test phù hợp rồi dùng tool npm chạy test một lần; báo command, exit code và lỗi nếu có. Không cài dependencies.”
