# ForgeRust MCP CLI — Kế hoạch bỏ hardcode tool và đăng ký bằng CLI

> Ngày: 2026-12-06
>
> Mục tiêu: tháo danh sách ba MCP tool khỏi `bootstrap_registry()` hardcode, chuyển sang registry/persistence và cho phép đăng ký tool bằng lệnh CLI an toàn để MCP CLI expose qua `tools/list`/`tools/call`.
>
> Trạng thái: PLAN — chưa triển khai.

## 1. Yêu cầu mới

Hiện tại ba tool được khai báo trực tiếp trong source:

```text
skills_discover
skills_load
skills_discover_and_load
```

Mục tiêu sau khi sửa:

```text
Tool definition/metadata -> database registry
Tool handler -> built-in allowlisted handler catalog
CLI register -> ghi registry
publish/enable -> lifecycle
project tools add -> project exposure
MCP startup -> đọc registry đã đăng ký
`tools/list` -> expose tool enabled + project-allowed
`tools/call` -> dispatch handler đã allowlist và enforce policy
```

Ba tool hiện tại phải được chuyển thành **built-in registrations qua CLI/migration**, không còn là danh sách bắt buộc được bootstrap trực tiếp trong code.

## 2. Phân biệt bỏ hardcode và arbitrary execution

Bỏ hardcode không có nghĩa là cho manifest chạy arbitrary command.

### Được phép

```text
CLI đăng ký một built-in handler đã được ForgeRust allowlist;
registry lưu name/version/schema/capability/status/handler key;
MCP resolve handler key qua catalog tĩnh an toàn;
project policy quyết định tool có được expose không.
```

### Không được phép

```text
manifest chứa shell command tùy ý rồi MCP thực thi;
agent tự upload/register handler;
tool tự gọi admin mutation;
registry entry trỏ executable/path tùy ý;
client settings cấp quyền server;
```

Vì vậy source vẫn có thể chứa **handler implementation** và allowlist handler key, nhưng không còn hardcode danh sách tool active trong `bootstrap_registry()`.

## 3. Kiến trúc mục tiêu

```text
BuiltInHandlerCatalog
  -> handler_key -> Rust handler implementation

MCP registry database
  -> name/version/handler_key/schema/capabilities/status

CLI register
  -> validate handler_key + metadata
  -> insert registry row

CLI publish/enable
  -> lifecycle mutation

Project exposure policy
  -> project_id + tool/version

MCP session startup
  -> read enabled registry rows
  -> resolve allowlisted handler key
  -> filter project exposure
  -> tools/list

MCP tools/call
  -> registry admission
  -> capability/project policy
  -> handler catalog dispatch
```

Nếu handler key không có trong `BuiltInHandlerCatalog`, MCP phải fail closed:

```text
unknown_handler
```

Không được load Rust code, dynamic library hoặc executable từ manifest.

## 4. CLI contract mới

Đề xuất command cho built-in handler:

```bash
# Xem handler có thể đăng ký
forgerust mcp tools handlers list --json

# Đăng ký built-in tool, không cần admin HTTP token nếu chạy local CLI
forgerust mcp tools register \
  --name skills_discover \
  --version 1 \
  --handler skills_discover \
  --yes

forgerust mcp tools register \
  --name skills_load \
  --version 1 \
  --handler skills_load \
  --yes

forgerust mcp tools register \
  --name skills_discover_and_load \
  --version 1 \
  --handler skills_discover_and_load \
  --yes
```

Có thể hỗ trợ shorthand:

```bash
forgerust mcp tools register --builtin skills_discover --yes
```

Nhưng phải map nội bộ tới cùng validation/transaction path. Không tạo hai semantics khác nhau.

Lifecycle:

```bash
forgerust mcp tools publish --name skills_discover --version 1 --yes
forgerust mcp tools enable --name skills_discover --version 1 --yes
```

Project exposure:

```bash
forgerust mcp project tools add \
  --name skills_discover \
  --version 1 \
  --yes
```

`mcp client install` vẫn chỉ ghi settings và không tự register/enable tool.

## 5. Token boundary

Phải tách rõ:

```text
mcp client install/status/doctor/enable/disable/remove
  -> current project settings
  -> không cần admin token
  -> không gọi admin HTTP

mcp tools register/publish/enable
  -> trusted registry mutation
  -> có thể chạy local qua database transaction theo quyền operator;
  -> không dùng agent tools/call;
  -> phải có confirmation/audit/concurrency control.

mcp admin ...
  -> remote/trusted HTTP control plane
  -> vẫn yêu cầu FORGERUST_MCP_ADMIN_TOKEN.
```

Nếu product yêu cầu mọi registry mutation phải qua admin authorization, CLI phải báo rõ và dùng local operator authentication phù hợp; không được âm thầm bỏ security boundary. Điều bắt buộc của kế hoạch là `client install` không bị kéo vào admin-token path.

## 6. Registry schema và migration

Tận dụng `mcp_tools`/registry schema hiện có nếu đủ; nếu chưa đủ, migration phải bổ sung tối thiểu:

```text
name;
version;
handler_key;
description;
input_schema;
schema_hash;
capabilities;
status;
revision;
created_at/updated_at;
```

Rules:

```text
unique(name, version);
handler_key phải thuộc built-in catalog;
schema hash được tính server-side;
capabilities không do agent tự cấp;
version immutable sau publish;
register idempotent khi metadata giống nhau;
conflict khi cùng name/version khác metadata;
transaction atomic;
```

Không lưu:

```text
shell command;
arbitrary executable path;
JWT/token/password;
raw skill content;
secret database URL;
```

Nếu registry hiện đã có `handler` column, dùng column đó sau khi kiểm tra migration/production compatibility; không tạo field song song chỉ vì tên khác.

## 7. Built-in handler catalog

Tách catalog implementation khỏi active registry:

```rust
pub(crate) struct BuiltInHandler {
    pub key: &'static str,
    pub handler: ToolHandler,
    pub schema: fn() -> Value,
    pub capabilities: &'static [ToolCapability],
}
```

Catalog chỉ chứa implementation được build-in:

```text
skills_discover -> ToolHandler::SkillsDiscover
skills_load -> ToolHandler::SkillsLoad
skills_discover_and_load -> ToolHandler::SkillsDiscoverAndLoad
```

Catalog không quyết định tool nào active. Active state chỉ lấy từ database registry.

Refactor bắt buộc trong `src/modules/mcp/server.rs`:

```text
bootstrap_registry() không còn tạo ba ToolDefinition từ array hardcode;
startup/load registry đọc rows từ persistence;
tool descriptor dựng từ stored metadata;
handler dispatch resolve `handler_key` qua BuiltInHandlerCatalog;
unknown/malformed registry row fail closed;
```

Tên, schema và capability phải được validate khi register, không silently trust database row.

## 8. Seed ba tool hiện tại

Migration/deployment phải có đường chuyển tiếp an toàn:

```text
fresh database -> migration tạo registry rows hoặc CLI seed command;
existing database -> backfill ba built-in rows idempotently;
registry rows giữ đúng version/schema/capability/status hiện tại;
project exposure baseline được giữ theo policy đã nghiệm thu;
```

Có hai lựa chọn, phải chọn một và test:

### Lựa chọn A — migration seed

Migration insert ba rows với `INSERT ... ON DUPLICATE KEY`/tương đương, không overwrite metadata đã quản lý trái phép.

### Lựa chọn B — explicit CLI seed

Một command operator chạy một lần:

```bash
forgerust mcp tools seed-builtins --yes
```

Khuyến nghị lựa chọn A cho fresh install và migration backfill, sau đó vẫn cho phép CLI register idempotent để chứng minh workflow user-facing.

Không để server tự seed mỗi lần startup nếu điều đó làm registry mutation ngoài transaction/audit.

## 9. Register validation

`mcp tools register` phải validate trước khi mutate:

```text
name bounded và không wildcard;
version hợp lệ;
handler/--builtin tồn tại trong catalog;
schema JSON hợp lệ và bounded;
capability thuộc enum đã biết;
name/version chưa tồn tại hoặc metadata giống hệt;
project scope không được nhúng vào global registry row;
```

Output bounded:

```json
{
  "name": "skills_discover",
  "version": "1",
  "handler": "skills_discover",
  "status": "registered",
  "dry_run": false
}
```

Không trả source path, skill content, credential hoặc internal database details.

## 10. MCP runtime behavior

### Startup

```text
load registry rows;
validate status/lifecycle;
resolve handler key;
construct ToolDefinition;
filter global/project policy;
create immutable session snapshot.
```

### `tools/list`

Chỉ trả tool:

```text
registry status enabled;
handler key known;
capability/session policy hợp lệ;
project exposure cho bound project hợp lệ.
```

### `tools/call`

Phải kiểm tra lại admission từ snapshot/registry policy:

```text
tool tồn tại;
version/status hợp lệ;
handler key allowlisted;
project exposure hợp lệ;
capability hợp lệ;
request không override project;
handler chạy với immutable project context.
```

Không chỉ lọc `tools/list` rồi cho call bypass.

## 11. Project isolation

Test tối thiểu:

```text
A expose skills_discover -> A list/call được;
B không expose -> B list không có/call bị reject;
remove A -> B không đổi;
registry disable -> mọi project call bị reject;
unknown handler row -> fail closed;
request project khác -> project_context_mismatch;
```

`mcp client install` từ current managed project vẫn tự resolve root và ghi settings; không yêu cầu người dùng nhập project ID hoặc admin token.

## 12. Tests bắt buộc

Tạo hoặc mở rộng:

```text
tests/mcp_cli_tools_registry.rs
tests/mcp_cli_tools_register_builtin.rs
tests/mcp_cli_tools_project_scope.rs
tests/mcp_cli_tools_dynamic_stdio.rs
tests/mcp_cli_install_current_project.rs
```

Coverage:

```text
handlers list chỉ trả built-in allowlist;
register từng built-in tool;
register duplicate idempotent;
register unknown handler reject;
manifest/arbitrary executable reject;
wrong schema/capability reject;
publish/enable/disable lifecycle;
backfill/migration seed idempotent;
registry rows load thành runtime tools;
tools/list không còn phụ thuộc active hardcoded array;
tools/call dispatch đúng handler;
A/B exposure/list/call isolation;
unknown handler fail closed;
client install không có admin token;
admin command không có token vẫn reject;
EOF/no orphan;
full regression.
```

## 13. Validation

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_cli_tools_registry --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_register_builtin --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_project_scope --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_dynamic_stdio --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_install_current_project --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
```

Evidence phải phân biệt:

```text
registry persistence/CLI register;
built-in dispatch;
stdio tools/list/tools/call;
project A/B exposure;
client install no-token;
Claude/Codex vendor smoke;
blocked/unsupported/not-run.
```

## 14. Không được phá behavior hiện tại

Trong migration/refactor phải giữ:

```text
MCP stdio protocol compatibility;
EOF graceful/no orphan;
project binding immutable;
server policy authority;
HTTP/stdio parity;
existing project exposure policy;
unrelated client config entries;
admin token boundary;
client install current-directory/no-token boundary.
```

Không đánh dấu PASS nếu tool chỉ đăng ký được trong database nhưng chưa xuất hiện và gọi được qua MCP runtime.

## 15. Deliverables

Tạo:

```text
docs/mcp-tool/cli/tools/mcp-cli-tools-dynamic-registry-plan.md
docs/mcp-tool/cli/tools/mcp-cli-tools-dynamic-registry-usage.md
docs/mcp-tool/cli/tools/mcp-cli-tools-dynamic-registry-r1.md
docs/mcp-tool/cli/tools/mcp-cli-tools-dynamic-registry-r1-rp.md
```

Usage phải có quickstart:

```bash
forgerust mcp tools handlers list --json
forgerust mcp tools register --builtin skills_discover --yes
forgerust mcp tools publish --name skills_discover --version 1 --yes
forgerust mcp tools enable --name skills_discover --version 1 --yes
cd /path/to/managed-project
forgerust mcp project tools add --name skills_discover --version 1 --yes
forgerust mcp client install --client claude
claude
```

## 16. Acceptance

Chỉ kết luận:

```text
MCP CLI dynamic tool registry / PASS local
```

khi:

```text
active tool list không còn bootstrap từ hardcoded active array;
ba baseline tools được seed/registered qua migration hoặc CLI;
CLI register built-in handler hoạt động;
unknown/arbitrary handler bị reject;
registry load tạo runtime tool definitions;
tools/list và tools/call hoạt động qua registry;
project exposure và A/B isolation PASS;
client install không cần project ID/admin token;
admin token boundary vẫn giữ;
full relevant regression mới có 0 failed;
EOF/no orphan PASS;
git diff --check PASS.
```

Nếu chỉ tách được metadata nhưng startup vẫn dùng hardcoded active list, hoặc chỉ register database row nhưng runtime chưa dispatch được, status là:

```text
MCP CLI dynamic tool registry / PARTIAL local
```
