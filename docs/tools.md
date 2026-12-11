# ForgeRust Tools — Hướng dẫn sử dụng

> Cập nhật: 2026-12-09  
> Phạm vi: MCP tools hiện có, công cụ tìm/đọc code và quản lý skill.

## 1. Các tool hiện có

ForgeRust MCP hiện expose các tool sau:

| Tool | Mục đích |
| --- | --- |
| `skills_discover` | Tìm skill phù hợp theo nhiệm vụ, ngôn ngữ hoặc từ khóa. |
| `skills_load` | Nạp nội dung skill đã chọn bằng `skill_id`, checksum và revision. |
| `skills_discover_and_load` | Tìm và nạp skill trong một workflow. |
| `code_search` | Tìm symbol, file và quan hệ trong code index của project. |
| `code_read` | Đọc source excerpt của symbol qua FileService. |
| `file_read` | Đọc file theo relative path/range qua FileService hoặc overlay, không cần index. |
| `code_grep` | Tìm nội dung file qua FileService trong project đã bind. |

Project scope được gắn khi MCP server khởi động. Request không được tự truyền hoặc đổi `project_id`.

Danh sách trên tập trung vào nhóm skill và đọc/tìm code; catalog thực tế còn có nhóm edit workspace. `file_read` chỉ có ở project-bound stdio, không expose qua HTTP/global. Xem [hướng dẫn file_read](read-file/guide.md) cho request, giới hạn, overlay, checksum và lỗi.

## 2. Điều kiện trước khi dùng

Đứng tại project đã đăng ký với ForgeRust:

```bash
cd /path/to/project
```

Project phải có:

- project row trong database;
- root path tồn tại;
- code index đã rebuild hoặc watcher đã index source khi dùng `code_search`/`code_read`; `file_read` không cần index;
- MCP client đã được cài project-local.

Cài MCP cho Codex:

```bash
forgerust mcp client install --client codex
```

Cài cho Claude Code:

```bash
forgerust mcp client install --client claude
```

Cài cho cả hai:

```bash
forgerust mcp client install --client all
```

Kiểm tra settings:

```bash
forgerust mcp client status --client codex --json
forgerust mcp client doctor --client codex
```

Các lệnh `mcp client` chạy local và không cần `FORGERUST_MCP_ADMIN_TOKEN`.

## 3. Workflow bắt buộc: tìm skill trước khi code

Trước khi sửa code, gọi:

```text
skills_discover
```

Ví dụ input:

```json
{
  "query": "Rust backend FileService project scoped search",
  "language": "rust",
  "task": "implement",
  "limit": 10
}
```

Kết quả trả về skill metadata, thường gồm:

- `skill_id`;
- `name`;
- `scope` (`global` hoặc `project`);
- checksum;
- revision;
- mô tả và điểm phù hợp.

Sau khi chọn skill, gọi `skills_load`:

```json
{
  "skill_id": 12,
  "scope": "project",
  "expected_checksum": "<checksum-tu-ket-qua-discover>",
  "expected_revision": "r3",
  "include_references": true,
  "reference_limit": 10
}
```

Nếu chưa biết skill ID hoặc muốn thực hiện một bước, dùng `skills_discover_and_load`:

```json
{
  "query": "Rust backend worker",
  "language": "rust",
  "task": "code",
  "limit": 5,
  "include_references": true,
  "reference_limit": 10
}
```

Không đọc file skill trực tiếp bằng đường dẫn ngoài project. Skill chỉ cung cấp hướng dẫn; nó không cấp quyền truy cập hay quyền mutation.

## 4. Workflow tìm và đọc code

Luôn dùng chuỗi:

```text
code_search -> code_read
```

### 4.1. Tìm code

Ví dụ:

```json
{
  "query": "authentication login",
  "language": "rust",
  "path": "src/modules",
  "limit": 10,
  "include_related": true,
  "relation": "calls",
  "related_limit": 5,
  "include_non_resolved": false
}
```

Các trường thường dùng:

- `query`: từ khóa hoặc tên symbol;
- `language`: lọc ngôn ngữ;
- `path`: path tương đối hoặc directory prefix;
- `kind`: lọc function, struct, module...;
- `limit`: tối đa 50;
- `include_related`: trả quan hệ graph;
- `relation`: `imports`, `dependencies`, `calls`, `references`, `tests`;
- `include_non_resolved`: có lấy relation chưa resolve hay không.

Kết quả cần giữ lại:

- `path`;
- `name` hoặc `symbol_key`;
- `sha256`;
- `start_line`/`end_line` nếu client hiển thị;
- trạng thái current/stale.

### 4.2. Đọc source

Dùng kết quả từ `code_search`:

```json
{
  "path": "src/modules/auth/service.rs",
  "symbol": "AuthService::login",
  "expected_sha256": "sha256:<checksum>"
}
```

Có thể truyền tên symbol hoặc `symbol_key`. Nếu kết quả báo `ambiguous_symbol`, gọi lại bằng symbol key đầy đủ.

`code_read` tự resolve line range từ index. Không truyền `start_line` hoặc `end_line` vào MCP tool. Nếu checksum/index đã stale, tool từ chối để tránh đọc source không còn khớp evidence; hãy rebuild hoặc chờ watcher index xong rồi search lại.

### 4.3. Ví dụ điều tra một function

```text
1. skills_discover("Rust service authentication")
2. skills_load(skill_id, expected_checksum)
3. code_search("AuthService login", path="src")
4. code_read(path, symbol_key, expected_sha256)
5. code_search("AuthService login", include_related=true, relation="calls")
6. code_read các caller cần kiểm tra
```

Không suy ra caller/import chỉ từ tên file. Chỉ dùng relation đã được index và trả về bởi graph.

## 5. Dùng MCP qua Codex hoặc Claude

Khởi động client tại đúng project root:

```bash
codex
```

hoặc:

```bash
claude
```

Client sẽ khởi động MCP stdio server theo settings project-local. Trình tự thường là:

```text
initialize
notifications/initialized
tools/list
tools/call
```

Nếu tool không xuất hiện:

```bash
forgerust mcp tools list --json
forgerust mcp project tools list --json
forgerust mcp client status --client codex --json
```

Sau khi thay đổi exposure hoặc lifecycle, restart session MCP để đọc projection mới.

## 6. Lifecycle và exposure của MCP tool

Xem built-in handler:

```bash
forgerust mcp tools handlers list --json
```

Đăng ký built-in tool:

```bash
forgerust mcp tools register-builtin \
  --builtin skills_discover \
  --yes
```

Xem registry:

```bash
forgerust mcp tools list --json
```

Publish và enable:

```bash
forgerust mcp tools publish --name skills_discover --version 1 --yes
forgerust mcp tools enable --name skills_discover --version 1 --yes
```

Expose cho project hiện tại:

```bash
forgerust mcp project tools add \
  --name skills_discover \
  --version 1 \
  --yes
```

Xem hoặc xóa exposure:

```bash
forgerust mcp project tools list --json

forgerust mcp project tools remove \
  --name skills_discover \
  --version 1 \
  --yes
```

Disable thắng exposure: tool disabled sẽ không được list/call dù project vẫn có policy expose.

Các lệnh local `mcp tools` và `mcp client` không cần HTTP server hoặc admin token. Nhóm `mcp admin` là control plane riêng và cần `FORGERUST_MCP_ADMIN_TOKEN`.

## 7. Project isolation và bảo mật

- MCP server bind một project khi khởi động.
- Caller không được override project context trong request.
- `code_search` chỉ tìm index của project đã bind.
- `code_read` đọc source qua FileService và root project.
- Path trả về là relative path; không expose absolute root.
- Checksum/revision dùng để phát hiện stale source.
- Không đưa JWT, password, database URL, private key hoặc admin token vào tool arguments.
- Không dùng settings client để tự cấp quyền.
- Unknown handler phải fail closed.
- Không có arbitrary shell, executable hoặc dynamic library handler.
- Không đọc file vượt project root.

## 8. Lỗi thường gặp

### Tool không xuất hiện

Kiểm tra registry, project exposure và client settings:

```bash
forgerust mcp tools list --json
forgerust mcp project tools list --json
forgerust mcp client doctor --client codex
```

Sau đó restart Codex/Claude.

### `ambiguous_symbol`

Symbol trùng tên. Dùng `symbol_key` đầy đủ từ kết quả `code_search` rồi gọi lại `code_read`.

### `stale_index`

Code đã thay đổi sau lần index. Chạy rebuild/index project hoặc chờ worker watcher cập nhật, rồi gọi lại `code_search`.

### `Project root is missing`

Project row có root không tồn tại hoặc chưa tạo root. Kiểm tra project metadata và root path trước khi index.

### `MCP admin token is required`

Bạn đang gọi nhóm `mcp admin`. Dùng local `mcp tools`/ `mcp client` nếu chỉ cần cài hoặc quản lý tool project; admin command mới cần token.

### `tool_not_allowed`

Tool chưa enabled, chưa expose cho project, hoặc policy không cho phép. Không giải quyết bằng cách gửi thêm token vào tool call.

## 9. Quickstart

```bash
cd /path/to/registered-project

# Cài MCP cho Codex
forgerust mcp client install --client codex

# Kiểm tra
forgerust mcp client doctor --client codex
forgerust mcp tools list --json
forgerust mcp project tools list --json

# Mở Codex từ project root
codex
```

Trong session agent:

```text
skills_discover
  -> skills_load
  -> code_search
  -> code_read
```

Đây là workflow chuẩn để agent tìm skill, tìm symbol và đọc source có checksum evidence.

