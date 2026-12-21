# Chat terminal inline

Chạy `forgerust` hoặc `forgerust chat` để vào chat. Hội thoại được in trên màn hình chính
và đi vào scrollback của terminal; thoát ứng dụng vẫn còn phần đã hiển thị.

- Chuột cuộn/chọn/copy bằng chức năng của terminal. Không cần bật F2 để copy.
- `Enter`: gửi tin. `Shift+Enter` hoặc `Alt+Enter`: xuống dòng nếu terminal gửi được tổ hợp;
  `Ctrl+J` cũng được xử lý khi terminal phân biệt được phím này với Enter.
- Paste nhiều dòng giữ thành một draft, không tự gửi; nhấn Enter để gửi.
- Mũi tên trái/phải, Home/End sửa draft. Lên/xuống chọn prompt trước khi draft một dòng;
  khi draft nhiều dòng thì di chuyển giữa các dòng.
- Khi agent chạy vẫn gõ được draft kế tiếp. ESC hoặc Ctrl+C gửi yêu cầu dừng lượt hiện tại;
  CLI tiếp tục theo dõi tới khi server trả kết quả, không coi việc nhấn phím là đã cleanup xong.
- Ctrl+C khi rảnh xóa draft. Nhấn lại trong hai giây khi draft rỗng để thoát.
- `::quit`: thoát CLI, giữ session và token theo contract hiện có.
- `::help`: xem lệnh; `::agent` và `::session` hoạt động độc lập như trước.
- F2/Ctrl+F2: mở transcript đã tải bằng less/more, tùy chọn để xem toàn bộ nội dung logical.
  Đóng pager theo phím của pager để trở lại; không phải bật chế độ này mới copy được chat.

Tool có tên/arguments rút gọn khi chạy, kết quả summary khi hoàn tất. Các dòng đã vào
scrollback không bị ghi đè. Nếu tool hoàn tất sau output xen giữa, summary được nối phía sau
có tool call ID để nhận diện. Spinner/trạng thái chỉ nằm trong vùng live cạnh prompt.
Lịch sử terminal chịu giới hạn scrollback do terminal người dùng cấu hình; dữ liệu session
vẫn nằm trong file message/timeline của server như trước.

## Kiểm tra offline cho developer

Python và pyte chỉ dùng cho bộ test, không phải dependency của CLI/installer:

```bash
python3 -m venv /tmp/forgerust-terminal-tests
/tmp/forgerust-terminal-tests/bin/pip install -r tests/support/requirements-terminal.txt
cargo build --bin forgerust
/tmp/forgerust-terminal-tests/bin/python tests/support/chat_composer_pty.py ./target/debug/forgerust
/tmp/forgerust-terminal-tests/bin/python tests/support/chat_progress_pty.py ./target/debug/forgerust
/tmp/forgerust-terminal-tests/bin/python tests/support/chat_code_pty.py ./target/debug/forgerust
/tmp/forgerust-terminal-tests/bin/python tests/support/chat_inline_pty.py ./target/debug/forgerust escape
```

Fixture chạy loopback HTTP/SSE và HOME tạm; không dùng JWT/API key, provider hoặc database thật.
EOF/pipe và lệnh session có bộ `cargo test --test chat_sessions_cli -- --test-threads=1`.

Nghiệm thu bằng terminal SSH thực tế: gửi tin dài, vừa gõ draft vừa chờ tool, resize, kéo chọn/copy
nội dung cũ, ESC/Ctrl+C, `::quit`, vào lại session và kiểm tra timeline. Không cần restart server
cho thay đổi chỉ thuộc CLI.
