# Hướng dẫn sử dụng MCP project-local của ForgeRust

> Cập nhật: 2026-12-05
>
> Phạm vi: Claude Code và Codex CLI chạy ForgeRust MCP server qua stdio trong từng project.

## 1. Kiến trúc hoạt động

ForgeRust CLI **không chạy MCP server foreground** khi cài cấu hình. CLI chỉ cập nhật settings của project:

```text
forgerust mcp client install
    -> ghi project-local MCP settings
    -> Claude Code/Codex đọc settings
    -> client tự spawn `forgerust mcp-server`
    -> server bind đúng project bằng `--project-id`
    -> MCP giao tiếp qua stdin/stdout
```

HTTP/Streamable HTTP không thuộc hướng dẫn này. Transport đó dành cho Agent SDK/remote clients.

## 2. Điều kiện trước khi sử dụng

Cần có:

- ForgeRust binary đã build/cài đặt.
- Database configuration hợp lệ và database đang khả dụng.
- Project đã được đăng ký trong ForgeRust.
- Đang đứng trong project đã đăng ký, hoặc biết `--project-id`/`--project-root`.
- Claude Code/Codex CLI được cài nếu muốn client tương ứng sử dụng MCP.

Kiểm tra CLI:

```bash
forgerust --version
forgerust mcp --help
forgerust mcp client --help
```

Project chưa đăng ký sẽ bị từ chối; lệnh không tự đăng ký project.

## 3. Chọn project

Có ba cách chọn project.

### 3.1 Dùng thư mục hiện tại

```bash
cd /path/to/registered-project
forgerust mcp client status --client claude
```

Khi không truyền `--project-root` hoặc `--project-id`, ForgeRust dùng current directory.

### 3.2 Chọn bằng project root

```bash
forgerust mcp client install \
  --client claude \
  --project-root /path/to/registered-project
```

Root phải canonicalize được và khớp đúng một project đã đăng ký.

### 3.3 Chọn bằng project ID

```bash
forgerust mcp client install \
  --client claude \
  --project-id 10
```

`--project-root` và `--project-id` loại trừ lẫn nhau. Project ID được pin vào args của MCP process, vì vậy đây là cách binding deterministic được khuyến nghị cho settings đã tạo.

## 4. Cài đặt MCP cho client

### Claude Code

Chạy từ project đã đăng ký:

```bash
forgerust mcp client install --client claude
```

ForgeRust cập nhật entry `forgerust` trong file project-local:

```text
.mcp.json
```

Entry stdio có dạng tương đương:

```json
{
  "mcpServers": {
    "forgerust": {
      "type": "stdio",
      "command": "/absolute/path/to/forgerust",
      "args": ["mcp-server", "--project-id", "10"]
    }
  }
}
```

`command` được lấy từ executable ForgeRust đang chạy. Không thêm token, JWT hoặc database password vào settings.

### Codex CLI

```bash
forgerust mcp client install --client codex
```

ForgeRust ghi project-local file:

```text
.codex/config.toml
```

với entry tương đương:

```toml
[mcp_servers.forgerust]
command = "/absolute/path/to/forgerust"
args = ["mcp-server", "--project-id", "10"]
```

Lưu ý: Codex CLI phiên bản đã kiểm tra chưa có runtime evidence chắc chắn rằng nó đọc project-local file này. ForgeRust không tự động ghi global Codex configuration. Hãy coi Codex project-local usage là `UNSUPPORTED` hoặc `NOT VERIFIED` cho tới khi client thật được xác minh.

### Cài cho cả hai client

```bash
forgerust mcp client install --client all
```

Kết quả được tách theo từng client. Nếu một adapter lỗi, output không được hiểu là cả hai client đã cài thành công.

## 5. Kiểm tra status và doctor

### Status

```bash
forgerust mcp client status --client claude
forgerust mcp client status --client codex
forgerust mcp client status --client all
```

Dùng JSON để đưa vào script hoặc CI:

```bash
forgerust mcp client status --client all --json
```

Output chỉ nên chứa metadata bounded như client, project ID, settings scope, path tương đối, trạng thái và dry-run; không chứa secret.

### Doctor

```bash
forgerust mcp client doctor --client claude
forgerust mcp client doctor --client all \
  --project-root "$PWD"
```

Doctor dùng để phát hiện:

- Project chưa đăng ký hoặc project selection sai.
- Settings chưa tồn tại hoặc không parse được.
- ForgeRust entry chưa cài.
- Command không còn executable.
- Args không bind đúng project.
- Entry bị xung đột hoặc không thuộc ForgeRust.

`doctor` là thao tác kiểm tra; không dùng nó để thay thế actual Claude/Codex smoke test.

## 6. Enable, disable và remove

### Enable

```bash
forgerust mcp client enable --client claude
forgerust mcp client enable --client all
```

Enable ghi lại entry ForgeRust ở trạng thái hoạt động.

### Disable

```bash
forgerust mcp client disable --client claude
```

Disable chỉ thay đổi project-local client settings. Nó không:

- Dừng `forgerust-server` HTTP.
- Disable ToolRegistry.
- Xóa project/database.
- Thay đổi server policy.

Đối với Claude, trạng thái disabled được biểu diễn bằng field `disabled`. Đối với Codex, adapter dùng field `enabled` theo TOML adapter hiện tại; khả năng Codex client thực sự tôn trọng field này chưa được runtime xác minh.

### Remove

```bash
forgerust mcp client remove --client claude
forgerust mcp client remove --client all
```

Remove chỉ xóa entry `forgerust` trong settings project-local và giữ các MCP entry khác. Không xóa database row hoặc global settings.

Nên kiểm tra status sau khi remove:

```bash
forgerust mcp client status --client claude --json
```

## 7. Dry run

Dùng `--dry-run` để kiểm tra command mà không ghi settings:

```bash
forgerust mcp client install \
  --client claude \
  --project-id 10 \
  --dry-run \
  --json
```

Có thể dùng với enable/disable/remove:

```bash
forgerust mcp client disable \
  --client claude \
  --project-root "$PWD" \
  --dry-run \
  --json
```

Luôn kiểm tra output trước khi chạy lệnh ghi thật trên project quan trọng.

## 8. Tool allow/deny

CLI hiện có các lệnh:

```bash
forgerust mcp client tools list \
  --client claude \
  --project-root "$PWD"

forgerust mcp client tools allow \
  --client claude \
  --name skills_discover \
  --project-root "$PWD"

forgerust mcp client tools deny \
  --client claude \
  --name skills_load \
  --project-root "$PWD"
```

Tuy nhiên client-side filtering hiện chưa có schema/behavior evidence đủ tin cậy. Vì vậy các lệnh này trả:

```text
client-side tool filtering: UNSUPPORTED;
server-side MCP policy remains authoritative
```

Không coi output `allow`/`deny` là thay đổi ToolRegistry. Các lệnh này không gọi MCP admin API và không thay đổi persistent server policy.

Muốn thay đổi server-side tool policy, phải dùng control plane admin với quyền operator phù hợp; đó là thao tác khác, không thuộc settings project-local.

## 9. Chạy và kiểm tra MCP server thủ công

Khi cần kiểm tra stdio server độc lập với Claude/Codex:

```bash
forgerust mcp-server --project-id 10
```

Hoặc:

```bash
forgerust mcp-server --project-root /path/to/registered-project
```

Lệnh này chạy foreground và chiếm terminal; đó là hành vi bình thường. Khi sử dụng qua Claude/Codex, không chạy lệnh này thủ công: client sẽ tự spawn và tự đóng stdin khi session kết thúc.

MCP server phải:

- Ghi JSON-RPC response vào stdout.
- Ghi diagnostic vào stderr.
- Không ghi log thường vào stdout.
- Nhận EOF và thoát bounded.
- Giữ project binding bất biến trong session.

## 10. Quy trình sử dụng khuyến nghị

```bash
cd /path/to/registered-project

# 1. Kiểm tra project và client settings hiện tại
forgerust mcp client doctor --client all --project-root "$PWD"

# 2. Cài project-local entries
forgerust mcp client install --client all --project-root "$PWD"

# 3. Xác nhận entry đã ghi
forgerust mcp client status --client all --project-root "$PWD" --json

# 4. Mở Claude Code hoặc Codex CLI từ chính project này
# 5. Để client tự spawn forgerust mcp-server
# 6. Khi cần tạm ngừng, disable thay vì xóa policy server
forgerust mcp client disable --client claude --project-root "$PWD"
```

Với project khác, lặp lại quy trình từ thư mục project đó. Không copy settings của project A sang project B nếu args đang chứa `--project-id A`.

## 11. An toàn và giới hạn

- Không sửa global Claude/Codex settings.
- Không ghi credential, JWT, Authorization header, database URL hoặc private key vào config.
- Không dùng `${PWD}` hoặc shell interpolation nếu client chưa xác minh hỗ trợ.
- Không overwrite entry `forgerust` không thuộc ForgeRust.
- Không làm mất MCP entry không liên quan.
- Client allow không vượt qua server deny.
- Claude/Codex vendor smoke phải được kiểm tra riêng; file settings parse được chưa đủ để kết luận client runtime tương thích.
- Codex project-local loading và per-tool filtering hiện chưa được nghiệm thu runtime.
