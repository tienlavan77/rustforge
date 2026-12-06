# ForgeRust MCP CLI Dynamic Registry — Revision 2
## Hướng dẫn tháo active hardcode, seed registry và đăng ký built-in tool qua CLI

> Ngày: 2026-12-06
>
> Nguồn: `mcp-cli-tools-dynamic-registry-r1-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION / PERSISTED BUILT-IN REGISTRY

## 1. Kết luận Revision 1

R1 mới triển khai handler catalog an toàn:

```text
handlers list: PASS
allowlisted handler catalog: PASS
arbitrary executable/shell/dynamic library: bị từ chối
admin lifecycle/token boundary: giữ nguyên
project exposure/policy enforcement: giữ nguyên
```

Nhưng blocker chính vẫn còn:

```text
bootstrap_registry() còn active tool definitions hardcode;
register built-in tool không cần admin token: CHƯA CÓ;
runtime chưa load active tool definitions từ persistent registry;
full dynamic registration chưa được chứng minh.
```

Vì vậy:

```text
MCP CLI dynamic tool registry / Revision 1: PARTIAL local
```

## 2. Mục tiêu Revision 2

R2 phải chuyển **active registry state** ra khỏi hardcoded array trong `bootstrap_registry()`, nhưng vẫn giữ implementation handler là built-in allowlisted Rust code.

Mục tiêu runtime:

```text
persistent registry row
  -> validate handler_key
  -> resolve built-in handler catalog
  -> build ToolDefinition
  -> project exposure filter
  -> tools/list
  -> tools/call dispatch
```

Mục tiêu CLI:

```bash
forgerust mcp tools handlers list --json
forgerust mcp tools register --builtin skills_discover --yes
forgerust mcp tools publish --name skills_discover --version 1 --yes
forgerust mcp tools enable --name skills_discover --version 1 --yes
```

Nếu register/publish/enable vẫn yêu cầu trusted admin authorization theo policy sản phẩm, CLI phải báo rõ boundary đó. Không được gọi `client install` là admin command. R2 bắt buộc chứng minh riêng:

```text
client install không cần FORGERUST_MCP_ADMIN_TOKEN;
admin control-plane mutation vẫn giữ authorization boundary.
```

## 3. Không được hiểu sai “bỏ hardcode”

R2 phải bỏ hardcode **active tool definitions**, không bỏ built-in safety catalog.

Được giữ trong source:

```text
ToolHandler::SkillsDiscover implementation;
ToolHandler::SkillsLoad implementation;
ToolHandler::SkillsDiscoverAndLoad implementation;
handler key allowlist;
trusted schema/capability definitions.
```

Phải bỏ khỏi active bootstrap:

```text
mảng quyết định tool nào active;
status enabled mặc định mỗi startup;
active version chỉ lấy từ compiled array;
```

Không được làm:

```text
manifest chạy shell/executable tùy ý;
dynamic library loading;
agent tự đăng ký handler;
registry row tự cấp capability ngoài allowlist;
```

## 4. Migration và seed strategy

Chọn một strategy rõ ràng và ghi evidence:

### Khuyến nghị: migration seed + idempotent backfill

Migration phải:

```text
thêm/đảm bảo cột handler_key;
seed ba built-in rows nếu chưa tồn tại;
không duplicate name/version;
không overwrite metadata managed khác một cách âm thầm;
đặt lifecycle/status theo trạng thái hiện tại;
đảm bảo schema hash/capabilities đúng;
```

Ba rows baseline:

```text
skills_discover / version 1 / handler_key skills_discover
skills_load / version 1 / handler_key skills_load
skills_discover_and_load / version 1 / handler_key skills_discover_and_load
```

Nếu registry đã có rows từ admin lifecycle, migration phải backfill `handler_key` bằng mapping an toàn và fail closed khi mapping không rõ.

Không seed lại mỗi server startup. Seed là migration/explicit transaction, có audit/concurrency semantics phù hợp.

## 5. Runtime refactor

Tách ba trách nhiệm:

```text
BuiltInHandlerCatalog
  -> handler_key -> ToolHandler/schema/capabilities

RegistryRepository
  -> đọc active rows từ database

RuntimeRegistryBuilder
  -> validate row + resolve catalog + tạo ToolDefinition
```

`bootstrap_registry()` không còn trả active definitions từ array hardcode. Có thể giữ tên hàm nếu đổi semantics, nhưng phải:

```text
đọc rows từ persistence;
validate name/version/handler/schema/capabilities;
resolve handler key từ BuiltInHandlerCatalog;
loại bỏ row unknown/invalid theo fail-closed;
filter status published/enabled đúng lifecycle;
không tự chuyển draft thành enabled.
```

`tools/list` và `tools/call` phải dùng cùng runtime registry/policy:

```text
registry enabled;
project exposure;
capability;
immutable project binding;
handler allowlist.
```

Unknown handler behavior:

```text
startup hoặc registry load fail closed;
không expose unknown row;
`tools/call` trả `tool_not_found`/`unknown_handler` bounded;
không panic production process;
```

## 6. CLI register built-in

Thêm command contract vào parser/dispatcher:

```bash
forgerust mcp tools register \
  --builtin skills_discover \
  --yes
```

Hoặc dùng manifest đã validate:

```bash
forgerust mcp tools register \
  --name skills_discover \
  --version 1 \
  --handler skills_discover \
  --yes
```

Không cho phép vừa truyền `--builtin` vừa metadata conflict. Validation:

```text
builtin key tồn tại;
name/version khớp catalog nếu dùng shorthand;
handler key allowlisted;
schema/capability lấy từ trusted catalog hoặc validate bounded;
duplicate cùng metadata -> idempotent;
duplicate khác metadata -> reject;
unknown handler -> reject;
--dry-run không mutate;
confirmation/audit/concurrency đúng boundary.
```

Output bounded:

```json
{
  "name": "skills_discover",
  "version": "1",
  "handler": "skills_discover",
  "status": "registered",
  "dynamic_registration": "allowlisted_only"
}
```

Không output token, database URL, raw schema quá lớn, skill content hoặc path nhạy cảm.

## 7. Admin-token boundary

Phải có test riêng cho hai path:

```text
`mcp client install` không có FORGERUST_MCP_ADMIN_TOKEN -> PASS;
`mcp admin tools ...` không có token -> reject;
```

Đối với `mcp tools register` local:

```text
nếu command ghi database trực tiếp -> phải dùng trusted local operator authorization/audit;
nếu command gọi HTTP control plane -> cần admin token và phải ghi rõ;
không được âm thầm bỏ authorization;
```

R2 không được sửa `admin_execute()` để bỏ token. User-facing non-admin install path phải tiếp tục tách khỏi admin path.

## 8. Project exposure và MCP session

Sau register/publish/enable:

```bash
forgerust mcp project tools add \
  --name skills_discover \
  --version 1 \
  --yes
```

Nếu current-directory project resolver đã hỗ trợ thì không cần project ID. Nếu chưa, R2 phải ghi rõ limitation và không giả claim.

MCP process sau đó:

```text
mcp-server bound current managed project
  -> load persistent registry
  -> filter project exposure
  -> tools/list
  -> tools/call
```

Test không được chỉ kiểm tra row database. Phải xác nhận tool xuất hiện và dispatch đúng handler qua MCP stdio.

## 9. Tests bắt buộc

Tạo hoặc mở rộng:

```text
tests/mcp_cli_tools_dynamic_registry.rs
tests/mcp_cli_tools_register_builtin.rs
tests/mcp_cli_tools_registry_migration.rs
tests/mcp_cli_tools_dynamic_stdio.rs
tests/mcp_cli_no_admin_token.rs
```

Coverage:

```text
migration seed/backfill ba tool idempotent;
bootstrap không còn active hardcoded definitions;
registry row load tạo đúng runtime descriptors;
register --builtin từng tool;
register duplicate same metadata idempotent;
conflicting duplicate reject;
unknown handler reject;
unknown registry row fail closed;
publish/enable/disable lifecycle;
project exposure A/B;
stdio tools/list dùng registry row;
stdio tools/call dispatch đúng handler;
registry disable thắng exposure;
client install không cần token/project ID;
admin command không token vẫn reject;
EOF/no orphan;
full regression.
```

## 10. Validation

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_cli_tools_dynamic_registry --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_register_builtin --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_registry_migration --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_dynamic_stdio --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_no_admin_token --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

Report phải tách:

```text
fresh dynamic registry tests;
seed/migration evidence;
CLI register evidence;
stdio list/call evidence;
project A/B policy;
client install no-token;
admin negative control;
passed/failed/ignored/blocked/not-run;
Claude/Codex vendor smoke.
```

Không copy số full regression cũ sau code/schema change. Nếu còn failed hoặc fixture blocked, không PASS.

## 11. Report Revision 2

Tạo:

```text
docs/mcp-tool/cli/tools/mcp-cli-tools-dynamic-registry-r2-rp.md
```

Report phải có:

```text
R1 confirmation;
active hardcode đã tháo đến mức nào;
migration/seed/backfill;
handler catalog boundary;
CLI register/publish/enable;
admin token boundary;
registry -> runtime descriptor;
tools/list/tools/call stdio evidence;
A/B exposure;
unknown handler fail-closed;
full regression mới;
passed/failed/ignored/blocked/not-run;
working tree/HEAD;
remote exact-SHA CI.
```

## 12. Acceptance Revision 2

Chỉ kết luận:

```text
MCP CLI dynamic tool registry / Revision 2: PASS local
```

khi:

```text
active tool state không còn lấy từ hardcoded bootstrap array;
ba baseline tools được seed/backfill vào registry;
CLI register built-in hoạt động và idempotent;
unknown/arbitrary handler bị reject;
runtime load registry tạo descriptors;
tools/list và tools/call qua stdio dùng registry thật;
project exposure/A-B isolation PASS;
client install không cần project ID/admin token;
admin token boundary vẫn giữ;
full regression mới có 0 failed;
EOF/no orphan PASS;
git diff --check PASS.
```

Nếu chỉ có handler catalog command hoặc database row nhưng runtime vẫn hardcode active tools:

```text
MCP CLI dynamic tool registry / Revision 2: PARTIAL local
```
