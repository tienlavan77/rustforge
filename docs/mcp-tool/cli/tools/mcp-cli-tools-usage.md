# ForgeRust MCP Tool CLI — Hướng dẫn sử dụng

> Cập nhật: 2026-12-06
>
> Phạm vi: đăng ký tool an toàn, bật lifecycle, expose tool cho project và cài MCP stdio cho Claude Code/Codex CLI.

## 1. Kiến trúc và boundary

ForgeRust tách ba workflow:

```text
mcp tools ...
  -> local database/service transaction
  -> không HTTP
  -> không FORGERUST_MCP_ADMIN_TOKEN

mcp client ...
  -> kiểm tra current directory là project ForgeRust đã quản lý
  -> ghi settings project-local
  -> không HTTP
  -> không admin token
  -> không cần --project-id hoặc --project-root trong workflow bình thường

mcp admin ...
  -> trusted loopback HTTP control plane
  -> FORGERUST_MCP_ADMIN_TOKEN bắt buộc
```

Claude Code và Codex CLI dùng MCP qua **stdio**. HTTP/Streamable HTTP dành cho Agent SDK hoặc remote clients, không phải workflow cài MCP local này.

Để Agent CLI gọi được một tool, cần đủ ba điều kiện:

```text
registry lifecycle = published + enabled
project exposure = tool được expose cho project hiện tại
client settings = MCP server entry được ghi vào project-local settings
```

Server vẫn là nơi enforce permission. Settings của client không tự cấp thêm quyền.

## 2. Xem builtin handler an toàn

```bash
forgerust mcp tools handlers list --json
```

Builtin handler là catalog Rust được allowlist. Manifest hoặc metadata không thể mở quyền chạy arbitrary shell, executable, filesystem, network hoặc dynamic library.

Các handler baseline:

```text
skills_discover
skills_load
skills_discover_and_load
```

## 3. Đăng ký builtin tool qua local CLI

Ví dụ đăng ký `skills_discover`:

```bash
forgerust mcp tools register-builtin \
  --builtin skills_discover \
  --yes
```

Lệnh này chạy local và không cần HTTP server hoặc admin token. Đăng ký lặp lại phải idempotent.

Xem registry:

```bash
forgerust mcp tools list --json
```

## 4. Publish và enable tool

Sau khi đăng ký, chuyển tool qua lifecycle:

```bash
forgerust mcp tools publish \
  --name skills_discover \
  --version 1 \
  --yes

forgerust mcp tools enable \
  --name skills_discover \
  --version 1 \
  --yes
```

Các lệnh trên đều là local mutation, không gọi HTTP và không đọc `FORGERUST_MCP_ADMIN_TOKEN`.

Tắt tool global:

```bash
forgerust mcp tools disable \
  --name skills_discover \
  --version 1 \
  --yes
```

`disable` thắng project exposure: project có policy expose nhưng tool đã disabled thì runtime không được list hoặc call tool.

## 5. Expose tool cho project

Registry lifecycle và project exposure là hai việc khác nhau. Tool phải published và enabled trước khi expose.

Nếu đang đứng trong project hiện tại, dùng project scope local theo workflow của CLI:

```bash
forgerust mcp project tools add \
  --name skills_discover \
  --version 1 \
  --yes
```

Liệt kê exposure của current project:

```bash
forgerust mcp project tools list --json
```

Xóa exposure khỏi current project:

```bash
forgerust mcp project tools remove \
  --name skills_discover \
  --version 1 \
  --yes
```

Exposure là idempotent. Remove chỉ xóa policy của project hiện tại; nó không disable hoặc xóa tool global và không ảnh hưởng project khác.

Nếu thao tác quản trị cần chỉ rõ project theo command schema hiện tại, có thể dùng `--project-id` khi command hỗ trợ. Tuy nhiên workflow cài đặt MCP bình thường không yêu cầu người dùng nhập project ID.

## 6. Cài MCP cho Claude Code hoặc Codex CLI

### Claude Code

Đứng tại root của project ForgeRust đã được quản lý:

```bash
cd /path/to/registered-project
forgerust mcp client install --client claude
```

CLI kiểm tra current directory trước khi ghi file. Khi hợp lệ, entry được ghi vào:

```text
.mcp.json
```

Không cần:

```text
--project-id
--project-root
FORGERUST_MCP_ADMIN_TOKEN
HTTP server đang chạy
```

### Codex CLI

```bash
cd /path/to/registered-project
forgerust mcp client install --client codex
```

CLI ghi project-local:

```text
.codex/config.toml
```

### Cài cho cả hai

```bash
forgerust mcp client install --client all
```

Lệnh chỉ cập nhật settings project-local của current project; không sửa global Claude/Codex settings.

### Kiểm tra hoặc chẩn đoán

```bash
forgerust mcp client status --client claude --json
forgerust mcp client doctor --client claude
```

Thay `claude` bằng `codex` khi cần.

Nếu current directory không phải project ForgeRust đã đăng ký, lệnh phải từ chối trước khi ghi settings.

## 7. Chạy Agent CLI

Sau khi cài settings:

```bash
cd /path/to/registered-project
claude
```

Hoặc chạy Codex CLI từ đúng project root.

MCP client sẽ spawn server qua stdio. Session khởi tạo theo trình tự MCP thông thường:

```text
initialize
notifications/initialized
tools/list
tools/call
```

Tool chỉ xuất hiện khi đồng thời:

```text
registry status = enabled
project exposure = exposed
MCP process bind đúng project
handler/capability/policy hợp lệ
```

Sau khi add/remove exposure hoặc enable/disable tool, restart MCP session để session mới đọc projection/policy. Không dùng settings client để bypass server policy.

## 8. Kiểm tra project isolation

Ví dụ project A được expose tool còn project B không được expose:

```text
A tools/list -> có skills_discover
B tools/list -> không có skills_discover
A tools/call -> được phép khi policy hợp lệ
B tools/call -> bị reject
```

Project binding được xác định khi MCP process khởi động và không được request tự override. Không sao chép settings của A sang B.

## 9. Quản lý entry MCP của client

Tạm disable entry của client:

```bash
forgerust mcp client disable --client claude
```

Enable lại:

```bash
forgerust mcp client enable --client claude
```

Xóa entry project-local:

```bash
forgerust mcp client remove --client claude
```

Các lệnh này chỉ quản lý settings của client. Chúng không disable registry tool và không xóa project exposure policy.

## 10. Quy trình nhanh từ đầu đến cuối

```bash
cd /path/to/registered-project

# 1. Xem handler an toàn
forgerust mcp tools handlers list --json

# 2. Đăng ký builtin tool
forgerust mcp tools register-builtin \
  --builtin skills_discover \
  --yes

# 3. Publish và enable
forgerust mcp tools publish --name skills_discover --version 1 --yes
forgerust mcp tools enable --name skills_discover --version 1 --yes

# 4. Expose cho current project
forgerust mcp project tools add \
  --name skills_discover \
  --version 1 \
  --yes

# 5. Cài MCP project-local
forgerust mcp client install --client claude

# 6. Kiểm tra
forgerust mcp client doctor --client claude
forgerust mcp client status --client claude --json

# 7. Mở Agent CLI
claude
```

Đối với Codex, thay bước cài bằng:

```bash
forgerust mcp client install --client codex
```

Hoặc cài cả hai:

```bash
forgerust mcp client install --client all
```

## 11. Lỗi thường gặp

### `Project root is not registered`

Current directory chưa phải project ForgeRust đã quản lý. Chuyển đến đúng project root hoặc đăng ký project trước. Không dùng project ID của project khác để ghi settings.

### Tool không xuất hiện trong `tools/list`

Kiểm tra theo thứ tự:

```bash
forgerust mcp tools list --json
forgerust mcp project tools list --json
forgerust mcp client status --client claude --json
```

Đảm bảo tool đã published, enabled và exposed. Sau đó restart MCP session.

### `tool_not_allowed` hoặc `tool_not_found`

Server đang từ chối vì tool chưa được expose, đã disabled, hoặc policy/capability không cho phép. Đây là enforcement đúng; không sửa bằng cách thêm token vào settings.

### `MCP admin token is required`

Bạn đang chạy `mcp admin ...`. Admin path cần `FORGERUST_MCP_ADMIN_TOKEN`. Các lệnh `mcp client ...` và local `mcp tools ...` bình thường không cần token.

### MCP server chiếm terminal

Đây là hành vi bình thường khi chạy server stdio foreground. Claude Code/Codex CLI thường tự spawn và quản lý process đó. Khi client đóng stdin/thoát, server phải EOF và kết thúc bounded, không để orphan process.

## 12. Security rules

- Không ghi token, JWT, Authorization header, password, database URL hoặc private key vào settings.
- Không dùng client settings để cấp quyền mới.
- Agent không được tự register/publish/enable/expose tool qua `tools/call`.
- Server policy và project exposure là authority.
- Unknown handler phải fail closed.
- Không cho arbitrary shell, executable, filesystem, network hoặc dynamic-library handler.
- Project binding không được request override.
- HTTP/Streamable HTTP chỉ dành cho Agent SDK/remote clients; workflow Claude/Codex local dùng stdio.
