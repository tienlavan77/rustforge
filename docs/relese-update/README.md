# ForgeRust production — cài đặt và vận hành release

Installer viết bằng Rust, build độc lập trong `installer/`. Máy cài không cần Cargo/Python;
target đầu tiên là Linux x86_64 GNU, cần OpenSSL 3, MariaDB có sẵn và kết nối HTTPS tới GitHub.
Script Python trong `scripts/distribution/` chỉ dùng đóng gói trên CI.

## Cài lần đầu

Sau khi release đã được publish, tải `forgerust-installer-linux-x86_64` từ trang
GitHub Releases của dự án qua HTTPS. Ví dụ với bản production `v1.0.0`:

```bash
chmod +x ./forgerust-installer-linux-x86_64
./forgerust-installer-linux-x86_64 \
  --project-root /duong/dan/du-an \
  --version 1.0.0
```

Installer tải binary/manifest/chữ ký, xác minh trước khi thực thi và mở wizard tương tác.
Wizard hỏi đầy đủ cấu hình server và MariaDB; mặc định server là `127.0.0.1:3300`, database
là `127.0.0.1:3306`, database name là `forgerust`, database user là `forgerust`, và TLS là
`required`.

Các thông tin MariaDB được hỏi gồm:

- database host và database port;
- database name;
- database runtime username;
- database runtime password;
- TLS mode (`required`, `verify_ca`, `verify_identity` hoặc `disabled`).

Installer cũng hỏi có tạo database và database user mới hay không. Nếu chọn `yes`, wizard hỏi
thêm **database provisioning username** (thường là `root`), provisioning password và host của
tài khoản runtime. Provisioning password chỉ dùng cho kết nối tạo database/user và không được
lưu vào `.env` hay installation state.

Sau đó wizard hỏi username, email và password của Admin đầu tiên; password Admin phải nhập lại
để xác nhận và được hash Argon2id trước khi lưu. Managed setup hiện hỗ trợ
localhost, IP loopback và wildcard `0.0.0.0`/`::`; chưa hỗ trợ bind riêng một IP LAN.
Password được che bằng `*`. JWT secret tự sinh. File `.env` nằm tại root dự án, quyền `0600`.
Không ghi đè `.env` hoặc reset password Admin khi chạy lại.

`--project-root` là thư mục cài đặt của dự án. Nếu chạy installer ngay trong root dự án,
vẫn nên truyền tham số này để tránh chọn nhầm project. Installer không thu thập telemetry;
nó chỉ tải artifact release, kết nối tới MariaDB theo thông tin bạn nhập và ghi cấu hình vào
`.env` của project.

Nếu đã cài binary nhưng setup gián đoạn, chạy từ project root:

```bash
~/.local/bin/forgerust setup
```

Layout source mới (cần phát hành installer mới; installer `v1.0.3` đã publish vẫn dùng layout cũ):

```text
<installation-root>/
  .env
  install-state.json
  install.lock
  releases/<version>/forgerust
  releases/<version>/forgerust-server
  current -> releases/<version>
  forgerust -> current/forgerust
  forgerust-server -> current/forgerust-server
  .forgerust/
```

Thêm `~/.local/bin` vào PATH nếu shell chưa có. File `~/.local/bin/forgerust` chỉ là launcher;
binary production nằm trong thư mục cài đặt. Launcher chọn `.env` installation nếu không có
`FORGERUST_CONFIG_FILE` tường minh. Lệnh `project create` giữ working directory của source
project, không đăng ký nhầm thư mục cài đặt. Update/rollback dùng cùng store tại installation.
Các installation cũ vẫn đọc được store `~/.local/share/forgerust` khi root trong state khớp;
thay đổi source không tự di chuyển binary/data hoặc restart server cũ.

CLI dev chạy qua `./target/debug/forgerust`; `install-bin --force` cũng không được phép đưa
binary dev ra `~/.local/bin`. Không lưu password Admin trong release state.

Khi chuyển installation cũ sang layout mới: dùng một release mới hỗ trợ `installation-root-v1`,
dừng server/worker cũ rồi chạy installer mới với cùng thư mục cài đặt. Installer giữ `.env` và
database, tải binary vào `releases/` tại đó và cập nhật launcher. Không tự xóa store cũ.
Installer/update/rollback từ chối binary chưa hỗ trợ layout mới trước khi chuyển `current`;
không dùng installer mới để cài lại CLI cũ `v1.0.3`.

## Update và rollback

```bash
forgerust --project-root /duong/dan/du-an update --check
forgerust --project-root /duong/dan/du-an update
forgerust --project-root /duong/dan/du-an update --version 1.0.1
forgerust --project-root /duong/dan/du-an rollback
forgerust --project-root /duong/dan/du-an rollback --version 1.0.0
```

Các version trên chỉ minh họa cú pháp; cần có release tương ứng. Rollback chỉ chọn bản cũ
đã cài. Server đang chạy được restart và kiểm tra readiness/version; server đang dừng giữ
trạng thái dừng. Journal update gián đoạn được đối soát khi chạy lại update/rollback.

Policy ban đầu chỉ tự update/rollback khi hai release có migration fingerprint giống nhau.
Release thay schema cần rollout được review riêng; không tự chạy down migration. Dừng worker/MCP
của installation trước update. Nếu server dự án khác đang dùng chung store, updater từ chối.
Giữ backup database trước rollout production.

## Lệnh CLI thường dùng

```bash
forgerust version
forgerust start       # khởi động và theo dõi log qua các lần restart
forgerust restart
forgerust stop
forgerust migrate
forgerust chat
```

Nếu setup bị gián đoạn, chạy lại wizard; cấu hình đã nhập được giữ lại:

```bash
forgerust --project-root /duong/dan/du-an setup
```

Muốn tạo cấu hình nhưng chưa mở HTTP server:

```bash
forgerust --project-root /duong/dan/du-an setup --no-start
```

## Maintainer: phát hành

Thiết lập GitHub repository variable `FORGERUST_RELEASE_PUBLIC_KEY` chứa public key PEM Ed25519
và Actions secret `FORGERUST_RELEASE_SIGNING_KEY` chứa private key PEM tương ứng. Private key do
maintainer quản lý, không commit vào source hoặc artifact. Build CLI/installer nhúng cùng public
trust anchor; thiếu key thì từ chối cài/update. Chưa có cơ chế xoay trust key tự động.

Lệnh release mới tự đồng bộ version được yêu cầu vào hai manifest và hai lock file;
không cần sửa thủ công từng file hay cài binary dev vào `~/.local/bin`.
Chỉ chạy lệnh phát hành thật sau khi đã kiểm thử source. Ví dụ dùng CLI dev đã build:

```bash
./target/debug/forgerust release 1.0.4 --dry-run
./target/debug/forgerust release 1.0.4
```

Lệnh thật tự stage/commit source thuộc các thư mục đã cho phép với message `Release ForgeRust 1.0.4`,
rồi push branch hiện tại và annotated tag `v1.0.4` cùng một atomic push. `--dry-run` chỉ liệt kê
file dự kiến commit và file bị loại, không stage/commit/push. File `.env`, private key `.pem`/`.key`,
`.forgerust/` và fixture ngoài danh sách không được tự commit; nếu đã stage các file bị loại, lệnh
từ chối để người dùng unstage. Bộ lọc path không thay thế review secret vô tình viết trong source.
Nếu push thất bại, commit/tag local được giữ lại; lệnh báo hướng dẫn kiểm tra và push lại, không force.
Sau push, workflow build/test/sign rồi publish qua environment
`production-release`. Cấu hình protection/required reviewers của environment trên GitHub nếu cần
gate thủ công. Release chỉ thành công khi workflow publish thành công.

Installer đầu tiên được tải qua HTTPS từ GitHub; public key nhúng dùng xác minh các binary tải
tiếp. Người dùng phải lấy installer từ nguồn phát hành tin cậy. Không có telemetry bổ sung;
GitHub nhận request tải asset, database nhận kết nối cấu hình bởi người cài.

Trạng thái nghiệm thu và giới hạn: [plan-rp.md](plan-rp.md).
