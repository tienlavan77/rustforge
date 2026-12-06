# Hướng dẫn sử dụng `forgerust mcp client install`

> Cập nhật: 2026-12-06
>
> Phạm vi: cài MCP project-local cho Claude Code và Codex CLI.

## 1. Cách dùng nhanh

Đứng trong project đã được ForgeRust quản lý:

```bash
cd /path/to/registered-project
forgerust mcp client install --client claude
```

Cài cho Codex:

```bash
forgerust mcp client install --client codex
```

Cài cho cả hai:

```bash
forgerust mcp client install --client all
```

Lệnh tự lấy current directory, canonicalize và kiểm tra project đó có phải project ForgeRust managed hay không.

## 2. Không cần project ID hoặc admin token

Workflow bình thường không cần:

```text
--project-id
--project-root
FORGERUST_MCP_ADMIN_TOKEN
MCP HTTP server
```

`mcp client install` là thao tác local project settings. Lệnh không gọi admin HTTP control plane.

Chỉ nhóm command sau mới cần admin token:

```bash
forgerust mcp admin tools list
forgerust mcp admin tools register ...
forgerust mcp admin tools publish ...
forgerust mcp admin tools enable ...
```

## 3. File được tạo hoặc cập nhật

Claude Code:

```text
<project>/.mcp.json
```

Codex CLI:

```text
<project>/.codex/config.toml
```

ForgeRust chỉ cập nhật entry của chính nó và giữ các MCP entry không liên quan.

Claude entry có dạng tương đương:

```json
{
  "mcpServers": {
    "forgerust": {
      "type": "stdio",
      "command": "/absolute/path/to/forgerust",
      "args": [
        "mcp-server",
        "--project-root",
        "/canonical/path/to/project"
      ]
    }
  }
}
```

Project root trong ví dụ được ForgeRust tự resolve; người dùng không phải nhập root hoặc ID.

## 4. Kiểm tra trước và sau khi cài

Kiểm tra project hiện tại:

```bash
forgerust mcp client doctor --client claude
```

Cài ở chế độ xem trước, không ghi file:

```bash
forgerust mcp client install \
  --client claude \
  --dry-run \
  --json
```

Cài thật:

```bash
forgerust mcp client install --client claude
```

Kiểm tra status:

```bash
forgerust mcp client status --client claude --json
```

## 5. Mở Agent CLI

Sau khi cài, mở client từ chính project đó:

```bash
cd /path/to/registered-project
claude
```

Claude/Codex sẽ tự spawn ForgeRust MCP bằng stdio. Người dùng không cần chạy riêng:

```bash
forgerust mcp-server
```

MCP session thực hiện:

```text
initialize
notifications/initialized
tools/list
tools/call
```

Các tool baseline hiện có:

```text
skills_discover
skills_load
skills_discover_and_load
```

## 6. Project không được ForgeRust quản lý

Nếu chạy tại thư mục không được đăng ký:

```bash
cd /tmp/unmanaged-project
forgerust mcp client install --client claude
```

Lệnh phải bị từ chối với lỗi bounded tương đương:

```text
Current directory is not a ForgeRust-managed project
```

Không được xảy ra các hành vi sau:

```text
không tạo `.mcp.json`;
không tạo `.codex/config.toml`;
không sửa global Claude settings;
không sửa global Codex settings;
không fallback sang project khác.
```

## 7. Enable, disable, remove

Các lệnh này cũng dùng project hiện tại nếu không truyền selector:

```bash
forgerust mcp client disable --client claude
forgerust mcp client enable --client claude
forgerust mcp client remove --client claude
```

Ý nghĩa:

```text
disable -> tắt entry ForgeRust trong settings project-local;
enable  -> bật lại entry;
remove  -> xóa entry ForgeRust, giữ entry MCP khác.
```

Các lệnh này không:

```text
xóa project;
xóa database row;
disable ToolRegistry;
thay đổi admin policy;
sửa global settings.
```

## 8. Tool exposure

`install` chỉ cài settings; nó không đăng ký hoặc enable tool.

Tool đã publish/enabled có thể được expose cho project bằng:

```bash
forgerust mcp project tools list --json
forgerust mcp project tools add \
  --name skills_discover \
  --version 1 \
  --yes
```

Các lệnh project tools cũng dùng current directory khi không truyền project selector. Chúng không cần admin token nếu user có quyền quản lý project.

Sau khi thay đổi exposure, khởi động lại MCP session để client đọc policy mới.

Không dùng:

```bash
forgerust mcp client tools allow ...
```

để đăng ký tool. Client-side allow/deny hiện là `UNSUPPORTED / NOT VERIFIED`; server-side project exposure và ToolRegistry mới là security boundary.

## 9. Nhiều project

Mỗi project phải cài settings từ thư mục riêng:

```bash
cd /path/to/project-a
forgerust mcp client install --client claude

cd /path/to/project-b
forgerust mcp client install --client claude
```

Không copy `.mcp.json` của project A sang project B nếu entry đang chứa binding của A. Mỗi project phải được ForgeRust resolve và ghi settings riêng.

## 10. An toàn

- Không ghi admin token, JWT, password, database URL hoặc private key vào settings.
- Không sửa global Claude/Codex configuration.
- Không overwrite unmanaged `forgerust` entry.
- Không xóa MCP server entry không liên quan.
- Project chưa registered bị reject trước khi ghi.
- MCP process tự bind project và không cho tool arguments đổi project context.
- HTTP/Streamable HTTP không thuộc workflow local này; transport đó dành cho Agent SDK/remote clients.
