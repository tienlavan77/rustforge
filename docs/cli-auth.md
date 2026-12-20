# Chat terminal và đăng nhập CLI

## Phiên chat

Khởi động ForgeRust server, sau đó trong terminal khác chạy:

```bash
forgerust
```

Đăng nhập với password hiện `*`, nhập ID agent profile đang enabled, rồi chat:

```text
Agent profile ID> 1
Bạn> Xin chào
Agent> Chào bạn!
Bạn> Bạn nhớ câu chào vừa rồi không?
Agent> ...
Bạn> ::quit
```

Server đọc gateway/model/API key/effort từ profile trong database và chọn API
theo trường `provider`: `anthropic` dùng Messages `/v1/messages`,
`openai` dùng Responses `/v1/responses`. Gateway nhập base URL sẽ được thêm route khi gọi;
endpoint đầy đủ đúng provider được giữ nguyên. Cả hai dùng `stream: false`. Chỉ gửi các message
user/assistant; không có tools, MCP, FileService hay project context.
Response hoàn chỉnh mới hiển thị. JWT và lịch sử chỉ giữ trong RAM của phiên.

Route riêng: `POST /api/admin/agents/{id}/chat`, xác thực Admin bằng JWT.
CLI, route chat và request gateway không đặt timeout chủ động.
Gateway/proxy bên ngoài vẫn có thể áp dụng giới hạn riêng.
Ctrl+C trong lúc chờ dừng chờ ở CLI; không bảo đảm upstream đã ngừng tính phí.
Lỗi trở lại prompt, không retry tự động, không ghi lượt lỗi vào lịch sử.
Lịch sử có giới hạn dung lượng; khi đầy cần mở phiên mới.
Gõ `::quit` tại prompt để thoát. Không cần `eval` cho phiên này.

## Tạo profile OpenAI để chat

Chạy lệnh và nhập từng trường:

```bash
forgerust agent profile create
```

Ví dụ:

```text
Name: OpenAI coder
Provider (anthropic/openai): openai
Gateway/base URL: https://api.openai.com
Model: <model ID được tài khoản hỗ trợ>
API key: ********
Effort (optional):
Enabled [y/N]: y
```

Gateway riêng dùng HTTPS, ví dụ `https://sv.devquote.shop`. Server chọn route
theo provider và không sửa gateway trong database. Có thể truyền
`--provider openai` khi create/update để bỏ qua prompt provider.
Migration `20261216000100_add_agent_provider` thêm cột provider; các bản ghi cũ
nhận mặc định `anthropic`, không suy đoán provider từ model. Profile OpenAI
tạo trước migration cần chọn lại provider qua thao tác cập nhật của operator.

Effort có thể để trống; khi nhập, dùng giá trị model hỗ trợ trong
`none|minimal|low|medium|high|xhigh`. Server gửi `reasoning.effort` chỉ khi có
giá trị; API key được gửi bằng Bearer auth. Profile Anthropic hiện có giữ
endpoint `/v1/messages` và dùng `x-api-key`.

Sau khi tạo, chạy `forgerust`, đăng nhập và nhập ID profile vừa tạo.
Lịch sử nhiều lượt được gửi trong `input` của Responses; `store: false`.
Đây là chat terminal qua route `/chat`; lệnh `agent invoke` dùng luồng native
riêng, chưa được mở rộng OpenAI trong thay đổi này.

## Đăng nhập để dùng các lệnh riêng

Trong Bash, chạy:

```bash
eval "$(forgerust auth login --shell bash)"
```

CLI hỏi username và password. Password gõ hoặc dán được hiển thị bằng dấu
`*`, một dấu cho mỗi ký tự Unicode. Backspace xóa ký tự; Ctrl+C hoặc Esc hủy.
Có thể truyền sẵn username bằng `--username tien.lavan`.

Sau khi login thành công, `eval` nạp hai biến vào terminal hiện tại:

- `FORGERUST_ADMIN_TOKEN`
- `FORGERUST_NATIVE_OPERATOR_TOKEN`

CLI là process con nên không thể tự sửa môi trường shell cha; cần dùng
`eval "$(…)"`. Prompt/thông báo đi qua stderr, stdout chỉ chứa hai lệnh export
sau khi response được kiểm tra. Không chạy login trần nếu không muốn hiển thị
lệnh export chứa JWT. Không dùng `set -x` khi nạp secret qua shell.

Mặc định gọi `http://127.0.0.1:3300/api/auth/login`. Dùng server khác:

```bash
export FORGERUST_SERVER_URL=https://forge.example
eval "$(forgerust auth login --shell bash)"
```

HTTP chỉ được phép trên loopback; server remote phải dùng HTTPS.
Login không theo redirect, không retry, timeout 30 giây. Khi thất bại/hủy,
không xuất assignment và các token đang có vẫn giữ nguyên.
JWT chỉ tồn tại trong terminal và process con; không tự ghi vào file config.
Đóng terminal hoặc chạy lệnh sau để bỏ token:

```bash
unset FORGERUST_ADMIN_TOKEN FORGERUST_NATIVE_OPERATOR_TOKEN
```

Sau login, có thể gọi:

```bash
forgerust agent invoke --profile-id 1 --project-id 10 --message "Xin chào"
```


## CLI tự gia hạn đăng nhập — 2026-12-19

`forgerust` và `forgerust chat` lưu access token + refresh token trong
`~/.config/forgerust/auth.json` qua FileService (file `0600`, thư mục `0700`).
Không lưu password. File cũ chỉ chứa access token vẫn đọc được, nhưng cần
đăng nhập một lần để nhận refresh token.

Trước request chat, progress, cancel và session/edit action, CLI kiểm tra `exp`
của JWT như gợi ý local; server vẫn xác minh chữ ký/quyền. Còn dưới 30 giây
thì gọi `/api/auth/refresh`, lưu nguyên tử cả access token và refresh token
mới sau rotation, rồi gửi request dữ liệu. CLI dùng khóa `auth-refresh.lock`
qua FileService để các request/process đồng thời không rotate chồng nhau.

API trả HTTP 401 thì CLI refresh và retry đúng một lần. Không tự retry request
khi lỗi mạng, timeout hay HTTP 5xx. Lỗi server tạm thời giữ credential để dùng
lại khi server hoạt động; refresh hết hạn/thu hồi yêu cầu login lại. `::quit`
không xóa token. Restart server không làm mất đăng nhập nếu JWT secret,
issuer/audience và dữ liệu refresh token giữ nguyên.

Access token hiện cấu hình 900 giây (15 phút); refresh token mặc định 604800
giây (7 ngày), phụ thuộc cấu hình backend. CLI không thay TTL hay JWT secret.
Các lệnh ngoài chat đang dùng biến môi trường token riêng vẫn theo contract
của lệnh đó; thay đổi này không tự sửa môi trường của shell cha.

### Validation của thay đổi refresh

- `cargo check --lib`: PASS.
- `cargo test --test auth_cli auth_refresh_cli -- --test-threads=1`: 1 passed, 0 failed; fixture loopback kiểm tra refresh chủ động trước hết hạn, hai CLI đồng thời chỉ rotate một lần, process mới dùng lại token, HTTP 401 retry đúng một lần, HTTP 503 giữ credential và revoked refresh yêu cầu login.
- `cargo test --lib modules::files::cli_auth::tests -- --test-threads=1`: 2 passed, 0 failed; kiểm tra legacy access-only, rotation lưu cả hai token, quyền file và symlink denial.
- `cargo fmt --all --check`, `git diff --check`: PASS.
- CLI đã build và cài lại tại `~/.local/bin/forgerust`.
- Chạy cả `tests/auth_cli.rs`: 1 passed, 1 failed. Ca PTY cũ `auth_login_pty` chạy tới fixture `auth_cache_pty.py` rồi timeout ở `chat` với stdin pipe `::quit`; kiểm tra source hiện tại cho thấy InputBroker không tạo reader cho chế độ noninteractive. Chưa thay đổi luồng renderer/input trong nhiệm vụ refresh. Không coi toàn bộ PTY suite là PASS.
- Không chạy full regression, không sửa TTL backend, không dùng database/provider thật cho fixture refresh.
