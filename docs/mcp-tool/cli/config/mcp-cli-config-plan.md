# ForgeRust MCP CLI — Kế hoạch tạo MCP settings cho từng project

> Ngày: 2026-12-05
>
> Mục tiêu: thêm lệnh CLI để tạo/cập nhật file cấu hình MCP **project-local** cho Claude Code và Codex CLI. Sau khi cài, chính Claude/Codex CLI sẽ tự khởi động ForgeRust MCP server bằng stdio khi agent chạy trong project.
>
> Trạng thái: PLAN — chưa triển khai.

## 1. Sửa đúng kiến trúc mục tiêu

Không dùng mô hình HTTP cho Claude/Codex CLI trong feature này. HTTP/Streamable HTTP thuộc MCP transport dành cho Agent SDK/remote clients, được triển khai và cấu hình theo kế hoạch riêng.

Mô hình cần triển khai là:

```text
Project A
  -> forgerust CLI tạo MCP settings của project A
  -> Claude/Codex CLI đọc settings
  -> Claude/Codex tự spawn `forgerust mcp-server`
  -> ForgeRust MCP server bind project A
```

Project B có cấu hình và process MCP riêng:

```text
Project A -> MCP process A -> project_id A
Project B -> MCP process B -> project_id B
```

Mỗi project được ForgeRust quản lý sẽ có thể cài MCP entry riêng cho Claude Code và Codex CLI. Không cần một `forgerust-server` HTTP process chung để agent sử dụng theo phương án này.

HTTP/Streamable HTTP dành cho Agent SDK/remote clients trong roadmap riêng; **không nằm trong CLI settings feature này**. CLI settings feature chỉ cấu hình MCP stdio để Claude Code/Codex CLI tự spawn process theo từng project.

## 2. Mục tiêu sử dụng

Từ thư mục project đã đăng ký:

```bash
cd /path/to/project
forgerust mcp client install --client claude
forgerust mcp client install --client codex
```

Sau đó:

```text
Claude Code/Codex CLI đọc project MCP settings;
client tự chạy command ForgeRust;
command nhận project root của project hiện tại;
ForgeRust resolve đúng registered project;
MCP server chạy stdio và bind context bất biến;
agent thấy các tool được cấu hình cho project đó.
```

CLI không chạy MCP server foreground trong terminal của người dùng. CLI chỉ **ghi settings**; Claude/Codex là process supervisor và tự spawn MCP server khi cần.

## 3. CLI contract đề xuất

Mở rộng `forgerust mcp` hiện tại:

```bash
forgerust mcp client install --client claude
forgerust mcp client install --client codex
forgerust mcp client install --client all
forgerust mcp client status --client all
forgerust mcp client doctor --client all
forgerust mcp client enable --client claude
forgerust mcp client disable --client codex
forgerust mcp client remove --client all
forgerust mcp client tools list --client all
forgerust mcp client tools allow --client claude --name skills_discover
forgerust mcp client tools deny --client claude --name skills_load
```

Có thể dùng tên `configure` thay cho `install`, nhưng phải chọn một command contract duy nhất.

### 3.1 Project selection

Mọi command phải hỗ trợ:

```text
--project-root <PATH>
--project-id <ID>
--client <claude|codex|all>
--json
--dry-run
--yes
```

Rules:

```text
--project-root và --project-id mutually exclusive;
không truyền option -> dùng current directory;
root phải canonicalize;
root phải khớp chính xác một registered project;
root chưa đăng ký -> reject;
ambiguous root -> reject;
--project-id phải tồn tại và được phép quản lý;
project A không được ghi settings của project B.
```

CLI phải lấy `project_id` từ ForgeRust database để kiểm tra, nhưng file settings không được biến thành nơi agent có thể override project context.

## 4. Settings entry mà CLI phải tạo

Entry chính phải là stdio MCP server, ví dụ theo schema client tương ứng:

```json
{
  "mcpServers": {
    "forgerust": {
      "command": "/home/tienlavan/.local/bin/forgerust",
      "args": [
        "mcp-server",
        "--project-root",
        "${PROJECT_ROOT}"
      ]
    }
  }
}
```

Hoặc dùng project ID cố định nếu client không hỗ trợ biến root:

```json
{
  "mcpServers": {
    "forgerust": {
      "command": "/home/tienlavan/.local/bin/forgerust",
      "args": [
        "mcp-server",
        "--project-id",
        "10"
      ]
    }
  }
}
```

Khuyến nghị ưu tiên:

```text
--project-root -> settings portable trong chính project;
--project-id   -> fallback khi client không expand biến hoặc root mapping cần pin rõ.
```

Không dùng `${PWD}` nếu client không xác nhận có shell expansion. Với stdio config, nhiều client spawn command trực tiếp và **không chạy qua shell**, nên `${PWD}` có thể bị truyền nguyên văn. Adapter phải chọn một trong:

```text
absolute registered root path đã canonicalize;
project-id cố định;
client-supported variable được kiểm chứng;
wrapper command đã được test.
```

Command được ghi vào settings phải là executable đã xác định:

```text
/home/tienlavan/.local/bin/forgerust
```

hoặc path binary được resolve an toàn. Không ghi command shell dạng string có interpolation không được client hỗ trợ.

## 5. Claude Code và Codex phải có adapter riêng

Không được giả định Claude Code và Codex dùng cùng file/schema. Mỗi adapter phải xác định bằng tài liệu/version thực tế:

```text
project settings filename/location;
MCP server object schema;
stdio command field;
args field;
enabled/disabled field;
tool allow/deny syntax;
project trust requirements;
```

Ví dụ chỉ mang tính minh họa:

```text
Claude Code -> file/schema theo phiên bản Claude Code đang cài
Codex CLI   -> file/schema theo phiên bản Codex CLI đang cài
```

Nếu một client không hỗ trợ project-local MCP settings hoặc không hỗ trợ stdio MCP trong phiên bản hiện tại:

```text
client: NOT SUPPORTED / NOT VERIFIED;
không ghi file sai schema;
không claim client dùng được.
```

`--client all` chỉ thành công khi từng adapter đã xác minh schema và ghi được config hợp lệ. Nếu một adapter fail, output phải tách rõ từng client.

## 6. Tool allow/deny trong settings

CLI cần hỗ trợ cấu hình tool theo client/project:

```bash
forgerust mcp client tools list --client claude
forgerust mcp client tools allow --client claude --name skills_discover
forgerust mcp client tools allow --client claude --name skills_load
forgerust mcp client tools deny --client claude --name skills_load
```

Semantics:

```text
allow -> đưa tool vào client allowlist nếu client hỗ trợ;
deny -> đưa tool vào client denylist nếu client hỗ trợ;
list -> hiển thị configured và effective tools;
```

Nếu client không hỗ trợ per-tool allow/deny, CLI phải báo:

```text
client-side tool filtering: UNSUPPORTED
```

và không ghi field tùy ý mà client sẽ bỏ qua.

Security boundary vẫn là ForgeRust MCP server:

```text
client allow/deny chỉ là UX/configuration filter;
ToolRegistry status là server policy;
capability policy là server authorization;
agent không có registry mutation;
disabled tool vẫn bị server reject dù client allow.
```

`tools allow/deny` của CLI không được gọi admin API hoặc thay đổi persistent ToolRegistry. Muốn thay server policy phải dùng `forgerust mcp admin ...` với trusted operator authorization.

## 7. Cấu hình tool cho phép/chặn trong file settings

Đây là phần bắt buộc của feature. `install` không chỉ ghi server command; CLI phải tạo hoặc cập nhật phần tool policy của entry ForgeRust trong file settings của từng client.

### 7.1 Mô hình policy trong CLI

ForgeRust giữ một policy chuẩn nội bộ:

```rust
ClientToolPolicy {
    server: "forgerust",
    allowed: BTreeSet<String>,
    denied: BTreeSet<String>,
    mode: AllowList | DenyList,
}
```

Tool identity phải bao gồm version khi client/schema hỗ trợ:

```text
skills_discover@1
skills_load@1
skills_discover_and_load@1
```

Nếu client chỉ nhận tool name, adapter dùng:

```text
skills_discover
skills_load
skills_discover_and_load
```

Không cho phép một tool đồng thời nằm trong allow và deny. Nếu có conflict:

```text
deny thắng allow;
hoặc CLI reject cấu hình conflict;
```

Phải chọn một semantics duy nhất, document và test. Khuyến nghị: **reject conflict trước khi ghi file** để tránh người dùng tưởng tool đang được bật.

### 7.2 Default policy sau `install`

`install` phải tạo policy an toàn, không tự động mở toàn bộ tool:

```text
server entry: enabled
skills_discover: allowed
skills_load: allowed
skills_discover_and_load: allowed
mọi tool khác: không được client gọi
```

Nếu muốn mặc định chặt hơn:

```text
server entry: enabled
allowed: []
denied: []
client chỉ hiện tool sau lệnh allow rõ ràng
```

Phải chọn một default policy và ghi vào report. Khuyến nghị ban đầu chỉ allow ba skill tools đã được ForgeRust đăng ký; không wildcard `*`.

### 7.3 Các lệnh thao tác file settings

```bash
# Xem policy hiệu lực trong settings
forgerust mcp client tools list --client claude
forgerust mcp client tools list --client codex --json

# Cho phép tool trong entry ForgeRust
forgerust mcp client tools allow \\
  --client claude \\
  --name skills_discover

forgerust mcp client tools allow \\
  --client claude \\
  --name skills_load

# Chặn tool trong entry ForgeRust
forgerust mcp client tools deny \\
  --client claude \\
  --name skills_load

# Cho phép/chặn đồng thời cho cả hai client
forgerust mcp client tools allow --client all --name skills_discover
forgerust mcp client tools deny --client all --name skills_load
```

Các lệnh này phải:

```text
resolve registered project trước;
đọc file settings hiện tại;
đọc ForgeRust-owned server entry;
validate tool tồn tại trong live registry/manifest;
update đúng policy field của client;
preserve các MCP server khác;
write atomic;
report effective policy redacted.
```

Nếu chưa cài server entry, command phải báo:

```text
MCP server entry is not installed; run `mcp client install` first
```

Không tự tạo entry thiếu command/args chỉ vì người dùng gọi `tools allow`.

### 7.4 Hình dạng settings cần tạo

Mỗi client có schema thật riêng. Ví dụ minh họa **không được ghi trực tiếp nếu chưa xác minh schema client**:

```json
{
  "mcpServers": {
    "forgerust": {
      "command": "/home/tienlavan/.local/bin/forgerust",
      "args": ["mcp-server", "--project-id", "10"],
      "allowedTools": [
        "skills_discover",
        "skills_load"
      ],
      "deniedTools": [
        "skills_discover_and_load"
      ]
    }
  }
}
```

Hoặc client có thể dùng một trong các dạng khác:

```json
{
  "mcpServers": {
    "forgerust": {
      "command": "...",
      "args": ["..."],
      "tools": {
        "allow": ["skills_discover"],
        "deny": ["skills_load"]
      }
    }
  }
}
```

Hoặc chỉ có allowlist:

```json
{
  "mcpServers": {
    "forgerust": {
      "command": "...",
      "args": ["..."],
      "allowedTools": ["skills_discover"]
    }
  }
}
```

Các snippet trên chỉ mô tả những khả năng adapter phải biểu diễn; **không được tự phát minh field `allowedTools`, `deniedTools` hoặc `tools.allow/deny`**. Adapter phải dùng đúng field mà phiên bản Claude Code/Codex thực tế hỗ trợ. Nếu client không có denylist mà chỉ có allowlist, `deny` phải được compile thành allowlist còn lại từ registry snapshot, hoặc trả `UNSUPPORTED` nếu semantics không an toàn.

### 7.5 Enable/disable server entry khác với allow/deny tool

Phân biệt rõ trong settings:

```text
server disabled:
  Claude/Codex không spawn ForgeRust MCP process.

tool denied:
  server vẫn được spawn, nhưng client không expose/gọi tool đó.

tool allowed:
  client cho phép tool đó, nhưng server vẫn kiểm tra status/capability.
```

Ví dụ trạng thái:

```text
MCP server: ENABLED
skills_discover: ALLOWED
skills_load: DENIED
skills_discover_and_load: ALLOWED
```

Nếu client không hỗ trợ per-tool deny, không được giả lập bằng cách thêm field không được đọc. Khi đó:

```text
client-side deny: UNSUPPORTED
server-side policy: vẫn enforce được
```

### 7.6 Server policy luôn thắng client settings

File settings không cấp quyền mới. Các trường hợp bắt buộc:

```text
client allow + server enabled  -> tool có thể gọi nếu capability/session cho phép;
client allow + server disabled -> server trả tool_disabled;
client allow + server policy deny -> server trả authorization/capability denial;
client deny + server enabled   -> client không gửi call;
client deny bị bypass thủ công -> server vẫn enforce policy;
unknown tool trong settings    -> client adapter reject hoặc bỏ qua, không cấp quyền.
```

`tools allow/deny` không gọi `mcp admin tools enable/disable`; nó chỉ sửa project-local settings. Registry/persistent policy chỉ đổi qua trusted control plane.

### 7.7 Output/status phải hiển thị policy

```bash
forgerust mcp client status --client claude --json
```

Phải trả metadata bounded tương tự:

```json
{
  "project_id": 10,
  "client": "claude",
  "server": "forgerust",
  "enabled": true,
  "transport": "stdio",
  "tools": {
    "allowed": ["skills_discover", "skills_load"],
    "denied": ["skills_discover_and_load"],
    "unsupported_client_filters": []
  }
}
```

Không trả JWT, token, database URL, source path, skill content hoặc internal handle.

## 8. Enable/disable/remove MCP server setting

```bash
forgerust mcp client enable --client all
forgerust mcp client disable --client claude
forgerust mcp client remove --client codex
```

Semantics:

```text
enable  -> MCP entry active trong project settings;
disable -> entry bị disable theo schema client hoặc được chuyển vào managed backup;
remove  -> xóa đúng ForgeRust-owned entry sau confirmation;
```

Các lệnh này chỉ thay đổi settings của agent CLI:

```text
không stop forgerust-server HTTP;
không disable ToolRegistry;
không xóa database row;
không mutate admin policy.
```

`remove` phải bảo vệ MCP entries khác và refuse nếu entry cùng tên không phải do ForgeRust tạo.

## 8. File ownership và safe merge

CLI phải đọc file trước khi sửa và chỉ quản lý entry của ForgeRust.

Nếu client schema cho phép metadata, dùng marker:

```json
{
  "name": "forgerust",
  "managedBy": "forgerust",
  "projectId": 10
}
```

Nếu schema không cho phép metadata, lưu ownership ở sidecar project-local:

```text
.forgerust/mcp/claude.json
.forgerust/mcp/codex.json
```

Merge rules:

```text
preserve unrelated MCP servers;
preserve unrelated client settings;
refuse overwrite unmanaged `forgerust` entry;
backup existing ForgeRust entry trước replace;
write temp file rồi atomic rename;
preserve hoặc siết file permissions;
--force cần confirmation;
không ghi token/password/JWT vào file.
```

Không dùng shell heredoc trực tiếp để overwrite toàn bộ settings và không xóa settings hiện có của user.

## 9. Authentication và project binding cho stdio

Phương án settings này dùng stdio nên không cần JWT HTTP.

MCP server xác định context bằng command arguments do client khởi động:

```text
mcp-server --project-root <registered-root>
hoặc
mcp-server --project-id <registered-id>
```

Server phải:

```text
canonicalize/validate root;
resolve exact registered project;
validate project ID tồn tại;
bind context một lần cho process/session;
reject tool arguments cố đổi project;
project A không thấy project B;
```

Không truyền authentication token trong settings. Quyền OS của user và project binding là boundary của local stdio process; server vẫn phải giữ toàn bộ scope/checksum/revision/capability guards.

Nếu dùng remote HTTP trong tương lai, đó là transport/configuration khác và cần JWT/RBAC riêng; không trộn vào stdio settings feature này.

## 10. Process lifecycle

Claude/Codex sẽ tự quản lý process từ settings:

```text
start client -> spawn `forgerust mcp-server`;
initialize -> tools/list;
agent tools/call -> stdin JSON-RPC;
response -> stdout JSON-RPC;
exit client/session -> close stdin/process;
```

ForgeRust MCP server phải giữ:

```text
stdout chỉ chứa MCP JSON-RPC;
stderr chứa diagnostics;
frame/body bounds;
no arbitrary filesystem/shell/network access;
graceful EOF/shutdown;
```

CLI `install` không được tự chạy server foreground. Nếu cần kiểm tra binary, dùng `status/doctor` hoặc subprocess test riêng.

## 11. Status và doctor

```bash
forgerust mcp client status --client all --json
forgerust mcp client doctor --client all --project-root "$PWD"
```

Phải kiểm tra:

```text
registered project/root/id;
settings file path;
client schema/version;
ForgeRust entry tồn tại/enabled;
command executable tồn tại và executable;
args bind đúng root hoặc project-id;
configured tool allow/deny;
server-side effective tools nếu query được;
unmanaged conflict;
file permissions;
```

Không in:

```text
JWT/token/Authorization;
DB URL/password/private key;
absolute skill source path;
skill content/raw SQL/internal handle.
```

## 12. Tests bắt buộc

Tạo hoặc mở rộng:

```text
tests/mcp_client_cli.rs
tests/mcp_client_config_merge.rs
tests/mcp_client_project_scope.rs
tests/mcp_client_compat.rs
```

Coverage:

```text
registered project A install;
registered project B install;
A/B settings không overwrite nhau;
unregistered/ambiguous root reject;
Claude project settings parse/install;
Codex project settings parse/install;
entry command/args bind đúng project;
client tự spawn stdio subprocess;
initialize/tools/list/tools/call qua subprocess thật;
configured allow/deny behavior;
server policy vẫn deny tool bị disable;
existing unrelated MCP entries preserved;
unmanaged conflict không bị overwrite;
enable/disable/remove chỉ đổi config;
malformed/unwritable config fail safely;
atomic write/backup/permissions;
wrong project root/id reject;
production operator channel không ảnh hưởng stdio client;
```

Phải tách evidence:

```text
MCP stdio protocol harness: PASS/FAIL;
Claude Code actual client smoke: PASS/NOT AVAILABLE/NOT RUN;
Codex CLI actual client smoke: PASS/NOT AVAILABLE/NOT RUN.
```

Không gọi config file write thành công là client integration PASS.

## 13. Validation

Sau implementation:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_client_cli --no-fail-fast -- --test-threads=1
cargo test --test mcp_client_config_merge --no-fail-fast -- --test-threads=1
cargo test --test mcp_client_project_scope --no-fail-fast -- --test-threads=1
cargo test --test mcp_client_compat --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

Nếu Claude/Codex binary không có trong environment:

```text
actual client smoke: NOT AVAILABLE / NOT RUN
```

Không tự ghi config global hoặc config project khác ngoài project user đã chọn.

## 14. Deliverables

Sau implementation tạo:

```text
docs/mcp-tool/mcp-cli-config-report.md
```

Report phải ghi:

```text
CLI command contract;
project resolution;
actual Claude settings path/schema;
actual Codex settings path/schema;
entry command/args;
tool allow/deny support;
enable/disable/remove semantics;
safe merge/ownership/backup;
subprocess stdio evidence;
Claude/Codex client smoke status;
passed/failed/ignored/blocked/not-run;
working tree/HEAD;
remote CI status.
```

## 15. Acceptance

Chỉ kết luận:

```text
MCP client settings CLI: PASS local
```

khi:

```text
một command tạo được MCP settings cho từng registered project;
Claude và Codex adapter ghi đúng schema đã xác minh;
settings dùng stdio command để chính client spawn MCP server;
project A/B bind đúng và không leak context;
enable/disable/remove không phá MCP entries khác;
tool allow/deny hoạt động hoặc UNSUPPORTED được ghi chính xác;
server-side policy không bị client config bypass;
subprocess initialize/tools/list/tools/call PASS;
actual Claude/Codex smoke PASS hoặc NOT AVAILABLE/NOT RUN trung thực;
full relevant regression PASS;
git diff --check PASS.
```

Nếu chỉ mới ghi file settings mà chưa chứng minh client parse/spawn/call:

```text
MCP client settings CLI: PARTIAL local
```

Không claim Claude/Codex sử dụng được chỉ vì file JSON đã được tạo.
