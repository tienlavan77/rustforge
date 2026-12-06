# ForgeRust MCP CLI — Kế hoạch thêm tool để Agent CLI sử dụng

> Ngày: 2026-12-05
>
> Nguồn: `mcp-cli-config-r6-rp.md`, `mcp-cli-config-usage.md`.
>
> Trạng thái: PLAN — cần triển khai và kiểm thử riêng.

## 1. Vấn đề hiện tại

MCP client settings đã được nghiệm thu local, nhưng workflow thêm tool chưa phù hợp với người sử dụng:

```text
mcp client install
  -> tạo `.mcp.json`/`.codex/config.toml`

mcp client tools allow/deny
  -> chỉ là client-side filter;
  -> hiện UNSUPPORTED;
  -> không đăng ký tool và không thay đổi ToolRegistry.

mcp admin tools register
  -> workflow operator với manifest, revision và mutation id;
  -> quá nặng cho việc chọn tool mà Agent CLI được phép sử dụng.
```

Kết quả là người dùng có thể cài MCP nhưng không có workflow rõ ràng để thêm/bật tool cho Agent CLI.

## 2. Mục tiêu

Bổ sung workflow user-facing để một operator/project owner có thể:

```text
xem tool catalog;
đăng ký tool từ manifest an toàn;
publish/enable tool;
chọn tool được expose cho MCP project;
cài hoặc cập nhật client settings;
để Agent CLI thấy tool qua `tools/list` và gọi qua `tools/call`.
```

Workflow phải phân biệt rõ ba việc:

```text
register tool
  -> thêm định nghĩa tool vào ForgeRust catalog/registry.

enable tool
  -> cho phép server cung cấp tool theo lifecycle/policy.

client install/expose
  -> ghi settings để Claude/Codex spawn MCP server.
```

`client tools allow/deny` không được đổi nghĩa thành server registration. Nếu client không có schema filtering đáng tin cậy, lệnh này vẫn trả `UNSUPPORTED`.

## 3. Kiến trúc sau khi triển khai

```text
Tool manifest
    -> validate bounded schema
    -> ForgeRust ToolRegistry
    -> publish/enable + server policy
    -> project tool exposure policy
    -> project-local MCP settings
    -> Claude/Codex spawn `forgerust mcp-server --project-id <id>`
    -> initialize/tools/list
    -> agent tools/call
```

Project A và B có exposure policy riêng:

```text
Registry tool T enabled globally
  -> Project A: exposed
  -> Project B: not exposed hoặc denied
```

Tool không được lấy quyền project từ client arguments. MCP process vẫn bind project một lần bằng `--project-id`; `tools/call` không được override project context.

HTTP/Streamable HTTP không thuộc kế hoạch này. Đây là workflow cho local stdio của Claude/Codex CLI.

## 4. CLI contract đề xuất

Tên command phải thống nhất, ưu tiên nhóm `mcp tools` cho server/catalog và `mcp client` cho settings:

```bash
# Catalog/server lifecycle
forgerust mcp tools list
forgerust mcp tools register --manifest <path> --dry-run
forgerust mcp tools register --manifest <path> --yes
forgerust mcp tools publish --name <name> --version <version> --yes
forgerust mcp tools enable --name <name> --version <version> --yes
forgerust mcp tools disable --name <name> --version <version> --yes

# Project exposure
forgerust mcp project tools list --project-id <id>
forgerust mcp project tools add --project-id <id> --name <name> --version <version> --yes
forgerust mcp project tools remove --project-id <id> --name <name> --version <version> --yes

# Client settings
forgerust mcp client install --client claude --project-id <id>
forgerust mcp client status --client claude --project-id <id> --json
```

Nếu không muốn thêm nhóm `mcp project`, có thể dùng:

```bash
forgerust mcp client tools expose --client claude --project-id <id> --name <name> --version <version>
```

Nhưng command đó phải ghi rõ nó thay đổi **server/project exposure** hay chỉ thay đổi client settings. Khuyến nghị không dùng `client tools allow` cho server exposure vì dễ gây hiểu nhầm.

## 5. Workflow sử dụng khuyến nghị

### 5.1 Xem catalog

```bash
forgerust mcp tools list --json
```

Output bounded, không chứa secret, skill content hoặc source path nhạy cảm:

```json
{
  "name": "skills_discover",
  "version": "1",
  "status": "enabled",
  "capability": "read",
  "exposable": true
}
```

### 5.2 Validate manifest trước khi ghi

```bash
forgerust mcp tools register \
  --manifest ./tool-manifest.json \
  --dry-run \
  --json
```

`--dry-run` không mutate registry, database hoặc project settings.

### 5.3 Register/publish/enable

Sau khi review output:

```bash
forgerust mcp tools register \
  --manifest ./tool-manifest.json \
  --yes

forgerust mcp tools publish \
  --name <name> \
  --version <version> \
  --yes

forgerust mcp tools enable \
  --name <name> \
  --version <version> \
  --yes
```

Nếu hệ thống vẫn yêu cầu optimistic concurrency, CLI phải tự đọc revision hiện tại hoặc hiển thị lỗi bounded để người dùng chạy lại; không bắt người dùng đoán revision. `mutation_id` nên được CLI tạo khi command thực sự mutate, không bắt người dùng tự nhập UUID cho workflow thông thường.

Các thao tác destructive hoặc policy-changing phải có `--yes`/confirmation và audit event. `--dry-run` phải được hỗ trợ trước mutation.

### 5.4 Expose cho một project

```bash
forgerust mcp project tools add \
  --project-id 10 \
  --name <name> \
  --version <version> \
  --yes
```

Rules:

```text
project phải registered;
tool phải tồn tại và ở trạng thái publish/enable phù hợp;
exposure phải scoped đúng project;
add idempotent;
remove không disable tool global;
project A không thay đổi exposure của project B;
```

Nếu thiết kế không cần exposure riêng từng project vì mọi tool enabled đều được expose, phải document rõ default policy. Không để người dùng tưởng `install` tự cấp toàn bộ tool ngoài policy.

### 5.5 Cài settings và kiểm tra

```bash
forgerust mcp client install \
  --client claude \
  --project-id 10

forgerust mcp client doctor \
  --client claude \
  --project-id 10

forgerust mcp client status \
  --client claude \
  --project-id 10 \
  --json
```

Sau đó mở Claude Code từ project tương ứng. Client tự spawn:

```text
forgerust mcp-server --project-id 10
```

Agent phải nhận danh sách qua `tools/list`. Việc file settings tồn tại hoặc TOML parse được không đủ để gọi là client integration PASS.

## 6. Manifest và tool safety

Tool mới không được cho phép arbitrary shell, filesystem hoặc network access chỉ vì được đăng ký từ CLI.

Manifest tối thiểu cần validate:

```text
name: bounded identifier;
version: immutable/valid version;
description: bounded length;
input schema: valid JSON Schema, bounded depth/size;
output schema: bounded nếu có;
capability: explicit;
project scope: explicit;
side effects: explicit;
status/lifecycle: draft -> published -> enabled/disabled;
```

Reject:

```text
wildcard tool name;
duplicate name/version không có explicit update;
unknown capability;
recursive/unbounded schema;
secret/token/password fields trong config;
command string shell tùy ý;
manifest trỏ arbitrary executable chưa được allowlist;
tool gọi admin mutation trực tiếp;
tool tự override project binding.
```

Skill tools hiện có vẫn là baseline:

```text
skills_discover
skills_load
skills_discover_and_load
```

Tool mới phải đi qua cùng ToolRegistry, capability policy, project scope và audit boundary; không tạo bypass riêng cho Agent CLI.

## 7. Server-side policy và client settings

Phải giữ nguyên precedence:

```text
registry tool disabled -> tools/call bị server reject;
project exposure denied -> tool không được server expose;
client settings không cấp quyền mới;
client filter chỉ là UX nếu client thực sự hỗ trợ;
manual tools/call không bypass server policy.
```

Không viết các field chưa được schema client xác minh:

```text
allowedTools
deniedTools
tools.allow
tools.deny
```

Nếu Claude/Codex không hỗ trợ filtering theo tool, Agent CLI vẫn sử dụng được tool nhờ server `tools/list`; server quyết định tool nào được expose theo project policy. Đây là đường dùng chính, không phụ thuộc `client tools allow/deny`.

## 8. Cập nhật `tools/list` và cache

Sau khi project exposure hoặc tool lifecycle thay đổi:

```text
server trả danh sách tool mới cho session mới;
server gửi `notifications/tools/list_changed` nếu runtime hỗ trợ;
client session cũ được refresh hoặc phải restart theo client behavior;
status/doctor hiển thị revision/policy metadata bounded.
```

Không ghi raw skill content vào settings. Settings chỉ chứa command/args và các field schema client đã xác minh.

## 9. Permissions và UX

Có hai mode rõ ràng:

### Operator mode

Dành cho register/publish/enable/disable và policy mutation:

```text
trusted shell/control plane;
audit event;
explicit confirmation;
optimistic concurrency;
không chạy từ agent tools/call.
```

### Project user mode

Dành cho project exposure và client settings:

```text
chỉ project đã registered;
chỉ tool đã publish/enable;
không thay global registry;
không thay project khác;
confirmation khi add/remove exposure;
```

Nếu một user không có quyền register global tool, command phải trả lỗi rõ:

```text
Tool registration requires trusted operator permission; use project exposure for an already published tool.
```

## 10. Tests bắt buộc

Tạo hoặc mở rộng tests dưới `tests/`:

```text
tests/mcp_cli_tools_list.rs
tests/mcp_cli_tools_register.rs
tests/mcp_cli_tools_project_scope.rs
tests/mcp_cli_tools_lifecycle.rs
tests/mcp_cli_tools_agent_spawn.rs
```

Coverage:

```text
list chỉ trả tool bounded và không lộ secret;
manifest dry-run không mutate;
register validate/reject schema sai;
register idempotency và duplicate handling;
publish/enable/disable lifecycle;
mutation cần confirmation/audit;
project A exposure không ảnh hưởng B;
remove exposure không disable global tool;
client install giữ entry MCP khác;
MCP process project A chỉ expose tool policy A;
tools/list phản ánh tool enabled/exposed;
tools/call thành công cho tool allowed;
tools/call bị reject khi server policy deny;
EOF/no orphan;
notifications/tools/list_changed hoặc refresh behavior;
Claude/Codex actual smoke được tách khỏi protocol harness.
```

Validation tối thiểu:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_cli_tools_list --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_register --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_project_scope --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_lifecycle --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_agent_spawn --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
```

Evidence phải phân loại:

```text
registry/unit/fixture test;
ForgeRust subprocess MCP test;
Claude actual client smoke;
Codex actual client smoke;
blocked/unsupported/not-run.
```

## 11. Deliverables

Tạo hoặc cập nhật:

```text
docs/mcp-tool/cli/mcp-cli-tools-plan.md
docs/mcp-tool/cli/mcp-cli-tools-usage.md
docs/mcp-tool/cli/mcp-cli-tools-r1.md
docs/mcp-tool/cli/mcp-cli-tools-r1-rp.md
```

`mcp-cli-tools-usage.md` phải có quickstart thật:

```bash
forgerust mcp tools list
forgerust mcp tools register --manifest ./tool-manifest.json --dry-run
forgerust mcp tools register --manifest ./tool-manifest.json --yes
forgerust mcp tools enable --name <name> --version <version> --yes
forgerust mcp project tools add --project-id <id> --name <name> --version <version> --yes
forgerust mcp client install --client claude --project-id <id>
```

## 12. Acceptance

Chỉ kết luận:

```text
MCP CLI tool exposure: PASS local
```

khi:

```text
user-facing list/register/publish/enable hoặc safe refusal hoạt động;
project exposure scoped đúng;
Agent CLI session nhận tool qua `tools/list`;
agent gọi được tool hợp lệ qua `tools/call`;
server policy vẫn enforce;
client settings không được dùng để cấp quyền mới;
project A/B không leak context;
confirmation/audit/optimistic concurrency hoạt động;
full relevant regression không failed;
actual vendor smoke được ghi PASS hoặc NOT AVAILABLE/NOT RUN trung thực.
```

Nếu mới đăng ký được tool trong registry nhưng chưa chứng minh MCP subprocess expose/call:

```text
MCP CLI tool exposure: PARTIAL local
```

## 13. Kết quả người dùng cần đạt

Sau khi triển khai hoàn chỉnh, workflow bình thường sẽ là:

```bash
# Operator/project owner
forgerust mcp tools list
forgerust mcp tools register --manifest ./tool-manifest.json --yes
forgerust mcp tools publish --name my_tool --version 1 --yes
forgerust mcp tools enable --name my_tool --version 1 --yes

# Project owner
forgerust mcp project tools add --project-id 10 --name my_tool --version 1 --yes
forgerust mcp client install --client claude --project-id 10

# Agent CLI
claude
# Claude tự spawn ForgeRust MCP và thấy my_tool qua tools/list
```

Đây là mục tiêu của kế hoạch: **cài MCP không chỉ tạo file settings; nó phải có đường hợp lệ để tool được registry/server expose và Agent CLI sử dụng được**, nhưng vẫn giữ server-side authorization và project isolation làm security boundary.
