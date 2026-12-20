# Native Anthropic — cấu hình gateway bằng file env

Chỉ hỗ trợ gateway tương thích Anthropic Messages với streaming SSE và tool_use/tool_result. Header xác thực là `x-api-key`, API version `2023-06-01`. Gateway chỉ có OpenAI Chat Completions/Responses hoặc yêu cầu Bearer auth chưa được hỗ trợ bởi route này.

Sao chép mẫu `native.env.example` tới file private, ví dụ `/home/USER/.config/forgerust/native.env`, rồi điền key và thông tin provider tại máy. Không gửi key vào chat, không đặt file chứa key trong source project hoặc index; đặt quyền file 600. ForgeRust không tạo global settings và không tự dò `.env` tại cwd.

```dotenv
ANTHROPIC_API_KEY=<điền tại máy>
FORGERUST_NATIVE_PROTOCOL=anthropic-messages
FORGERUST_CLAUDE_BASE_URL=https://gateway-cua-anh/v1/messages
FORGERUST_CLAUDE_MODEL=<model-id-provider>
FORGERUST_NATIVE_ALLOWED_MODELS=<model-id-được-host-phê-duyệt>
```

`FORGERUST_CLAUDE_BASE_URL` là **endpoint Messages đầy đủ**, không phải chỉ origin hoặc prefix `/v1`. Hỗ trợ prefix gateway trước `/v1/messages`. Không chấp nhận HTTP, URL user/password, query, fragment hoặc endpoint Chat Completions. Không tự chuyển giao thức, redirect, đọc OAuth hay gọi Claude Code.

Host chỉ định file bằng đường dẫn tuyệt đối:

```bash
export FORGERUST_NATIVE_CONFIG_FILE=/home/USER/.config/forgerust/native.env
```

Các biến tương ứng đã export trong process ưu tiên hơn file, kể cả giá trị rỗng sẽ bị validator từ chối. File được đọc qua `FileService::read_control_plane_env`; không `source` shell và không thay environment của process. Nếu file được chỉ định bị lỗi, không fallback sang file khác.

Nếu không chọn gateway protocol, giữ validator cũ: endpoint Anthropic chính thức và allowlist model compile từ N5. Với protocol gateway, host cung cấp allowlist riêng `FORGERUST_NATIVE_ALLOWED_MODELS` (tối đa 32 ID, phân cách dấu phẩy); model chọn phải thuộc danh sách.

Project/actor/profile vẫn được host cấp qua runtime:

```bash
export FORGERUST_NATIVE_ACTOR_ID=<admin-user-id>
export FORGERUST_NATIVE_PROJECT_ID=<disposable-project-id>
export FORGERUST_NATIVE_PROFILE=read_only
# Chỉ chạy sau khi đã duyệt phạm vi gửi dữ liệu và chi phí N6:
./target/debug/forgerust agent run --backend native-anthropic --prompt '<prompt đã duyệt>' --timeout-secs 30
```

Đây là hướng dẫn, chưa phải bằng chứng live acceptance. Key/config không đồng nghĩa consent tính phí. Ba ca N6 vẫn cần ngân sách và dữ liệu fixture được duyệt trước khi chạy.
