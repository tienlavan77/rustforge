# CLI server và xem log

Chạy tại thư mục root dùng để khởi động server:

```bash
forgerust start
# tương đương: forgerust server start
```

CLI khởi động server nền rồi theo dõi 50 dòng log gần nhất và các dòng mới từ
`.forgerust/log/forgerust-server.log`. Nếu server đã được CLI quản lý, `start`
mở phần xem log của server đó. Theo dõi theo tên file nên vẫn tiếp tục khi
server restart, file bị truncate hoặc xoay log.

Từ terminal thứ hai, tại cùng root và cùng cấu hình PID:

```bash
forgerust restart
forgerust server status
forgerust stop
```

`restart` gửi signal dừng, chờ server cũ kết thúc rồi khởi động server mới và
trả terminal thứ hai về shell. Terminal thứ nhất tiếp tục xem log. Nếu server
cũ chưa dừng sau 35 giây, giữ PID và báo lỗi; không khởi động thêm server.

`Ctrl+C` tại terminal xem log chỉ thoát trình xem; muốn dừng server dùng
`forgerust stop`. Khi server đã dừng, trình xem vẫn chờ log mới, cho phép
start server lại từ terminal khác.

PID mặc định nằm tại `.forgerust/tmp/server.pid`, kèm thời điểm process bắt đầu
để phát hiện PID bị tái sử dụng. Nếu file mất hoặc PID đã chết, CLI tìm lại
server theo binary, thư mục chạy và socket listen trên port cấu hình. Chỉ
nhận quản lý khi có đúng một process khớp. PID còn sống nhưng sai identity
hoặc generation bị từ chối; không gửi signal tới process đó.

Các lệnh lifecycle dùng khóa riêng để tránh hai terminal cùng start/restart.
Nếu port do process không khớp giữ, CLI báo lỗi thay vì spawn thêm server.
Chỉ báo start thành công khi chính PID mới sở hữu listener và kết nối được.
Có thể cấu hình `FORGERUST_SERVER_BIN`, `FORGERUST_SERVER_PID_FILE` và
`FORGERUST_SERVER_URL` (địa chỉ dùng để kiểm tra readiness, mặc định
`http://127.0.0.1:3300`). Server vẫn đọc cấu hình bind/port của chính nó.

Phần xem log hiện dùng GNU `tail` và chạy trên Linux; server nền dùng `setsid`.
