# ForgeRust MCP CLI Dynamic Registry — Revision 3
## Hướng dẫn hoàn tất migration seed, live database projection và nghiệm thu

> Ngày: 2026-12-06
>
> Nguồn: `mcp-cli-tools-dynamic-registry-r2-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION / LIVE DATABASE VERIFICATION

## 1. Kết luận Revision 2

R2 đã đạt phần refactor runtime quan trọng:

```text
runtime stdio đọc projection từ database: PASS theo implementation
builtin Rust handler catalog allowlist: PASS
unknown handler fail closed: PASS
active runtime state đã tách khỏi builtin definitions: PASS theo report
handler_key migration/backfill: đã triển khai
register-builtin CLI contract: PASS nhưng vẫn qua admin control plane
5 test R2 mới: 5 passed, 0 failed
```

Nhưng chưa đủ nghiệm thu:

```text
live MariaDB integration cho từng flow: CHƯA CÓ
migration chưa seed đầy đủ JSON manifest độc lập: CHƯA ĐẠT
full all-target regression: CHƯA CÓ summary đáng tin cậy
live tools/list/tools/call với database disposable mới: CHƯA CÓ
```

Trạng thái bắt buộc:

```text
MCP CLI dynamic tool registry / Revision 2: PARTIAL local
```

Không gọi R2 là PASS chỉ vì unit/contract tests pass hoặc compiler pass.

## 2. Mục tiêu Revision 3

R3 tập trung hoàn tất evidence và migration semantics:

1. Chốt cơ chế seed ba built-in tools cho database mới và database hiện có.
2. Chạy migration trên disposable MariaDB thật.
3. Chạy register/publish/enable và projection live với database thật.
4. Chạy MCP stdio thật qua `tools/list` và `tools/call` từ projection database.
5. Xác minh unknown handler fail closed trên live path.
6. Chạy full all-target regression với fixture MariaDB ổn định.
7. Tạo `mcp-cli-tools-dynamic-registry-r3-rp.md`.

Không làm:

```text
không bỏ handler allowlist;
không cho manifest chạy arbitrary executable/shell/dynamic library;
không bỏ admin token khỏi register-builtin nếu đó là policy registry mutation;
không gọi client install là registry mutation;
không đánh dấu blocked database tests thành PASS;
không copy số test cũ sau migration/runtime change;
không ghi credentials/database URL/raw skill content vào report.
```

## 3. Chốt seed strategy

Phải chọn và test một strategy duy nhất, khuyến nghị:

```text
migration tạo/backfill registry rows cho ba built-in tools;
projection/startup chỉ đọc rows, không tự mutate registry;
seed idempotent;
metadata/schema/capability/handler_key nhất quán;
```

Ba baseline rows:

```text
skills_discover / 1 / handler_key=skills_discover
skills_load / 1 / handler_key=skills_load
skills_discover_and_load / 1 / handler_key=skills_discover_and_load
```

Migration phải xử lý cả:

```text
fresh database không có registry rows;
existing database có legacy `handler` rows;
row đã có `handler_key` đúng;
row có handler/handler_key không mapping được;
duplicate name/version;
```

Expected:

```text
fresh database -> ba built-in rows đầy đủ và runtime load được;
existing database -> backfill idempotent, không duplicate;
unknown legacy mapping -> fail closed hoặc migration fail rõ, không tự đoán;
server startup không tự insert ngoài migration/explicit seed transaction.
```

Nếu implementation cố ý seed trong persistence initialization thay vì migration, phải document rõ transaction boundary, idempotency và audit; vẫn phải có live test trên database rỗng.

## 4. Live MariaDB fixture

Dùng disposable MariaDB lifecycle riêng:

```text
database/schema unique cho test run;
credentials chỉ qua environment/fixture, không ghi report;
readiness kiểm tra connection thật;
migrations hoàn tất trước test;
connection pool bounded;
cleanup success và failure path;
không dùng production/application schema;
không stale process/connection;
```

Reproduce riêng trước khi full regression:

```bash
cargo test --test mcp_cli_tools_registry --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_register_builtin --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_registry_migration --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_dynamic_stdio --no-fail-fast -- --test-threads=1
```

Nếu MariaDB không khả dụng:

```text
live migration/projection: BLOCKED
full regression: BLOCKED hoặc NOT RUN
status: PARTIAL local
```

Không tăng timeout vô hạn hoặc sửa test để bỏ qua failure.

## 5. Live CLI registry flow

Với disposable database thật, chứng minh:

```bash
forgerust mcp tools handlers list --json
forgerust mcp tools register-builtin \
  --builtin skills_discover \
  --yes
```

Vì register-builtin là registry mutation, report phải ghi rõ:

```text
admin control-plane path: dùng token theo policy;
client install path: không dùng token;
```

Nếu cần admin token để chạy live mutation, không ghi token hoặc header vào report. Kiểm tra:

```text
register built-in đúng handler_key;
metadata/schema/capability lấy từ trusted catalog;
duplicate cùng metadata idempotent;
duplicate khác metadata reject;
unknown builtin reject;
--dry-run không mutate;
publish/enable chuyển lifecycle đúng;
```

Sau mutation, query registry/list phải thấy row persistent, không chỉ response CLI thành công.

## 6. Live MCP stdio projection

Khởi động `forgerust mcp-server` với project fixture đã registered và policy exposure phù hợp. Qua stdin/stdout thật:

```text
initialize;
notifications/initialized;
tools/list;
tools/call skills_discover;
EOF;
bounded child exit;
no orphan.
```

Bắt buộc chứng minh runtime không còn lấy active list từ hardcoded array:

```text
row enabled + handler_key known -> tool xuất hiện;
row disabled -> tool không xuất hiện/call bị reject;
row exposure project absent -> tool không xuất hiện/call bị reject;
row unknown handler_key -> fail closed;
row registry metadata thay đổi hợp lệ -> projection phản ánh sau session restart.
```

Nếu test bằng ba baseline tools, vẫn phải xóa/disable một row trong disposable registry để chứng minh `tools/list` thực sự phụ thuộc database. Không được chỉ kiểm tra trường hợp cả ba rows đều có.

## 7. Project isolation và policy precedence

Dùng A/B project fixtures:

```text
A expose skills_discover;
B không expose skills_discover;
```

Expected:

```text
A tools/list có tool và A tools/call dispatch đúng handler;
B tools/list không có tool và B tools/call bị reject;
registry disabled thắng project exposure;
request không override project binding;
remove exposure A không thay đổi B;
unknown handler không được expose cho project nào.
```

Giữ nguyên boundary:

```text
server ToolRegistry/capability/project policy là authority;
client settings không cấp quyền mới;
agent tools/call không register/publish/enable/expose tool;
mcp client install không gọi admin executor.
```

## 8. Tests bắt buộc R3

Tạo hoặc mở rộng:

```text
tests/mcp_cli_tools_registry.rs
tests/mcp_cli_tools_register_builtin.rs
tests/mcp_cli_tools_registry_migration.rs
tests/mcp_cli_tools_dynamic_stdio.rs
tests/mcp_cli_tools_project_scope.rs
tests/mcp_cli_install_current_project.rs
```

Coverage fresh:

```text
fresh database migration seed ba rows;
existing database handler_key backfill;
seed/register idempotency;
unknown handler fail closed;
registry row disabled/removed behavior;
registry row controls tools/list;
registry row controls tools/call;
A/B exposure isolation;
admin token register boundary;
client install no-admin-token boundary;
EOF/no orphan;
MariaDB cleanup.
```

## 9. Validation bắt buộc

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_cli_tools_registry --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_register_builtin --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_registry_migration --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_dynamic_stdio --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_project_scope --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_install_current_project --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

Report phải phân loại:

```text
fresh database evidence;
inherited unit evidence;
passed/failed/ignored;
blocked/not-run;
fixture root cause;
admin token negative control;
client install no-token evidence;
stdio list/call evidence;
Claude/Codex vendor smoke.
```

Nếu full command còn failed hoặc database fixture bị blocked, không PASS.

## 10. Report Revision 3

Tạo:

```text
docs/mcp-tool/cli/tools/mcp-cli-tools-dynamic-registry-r3-rp.md
```

Report phải có:

```text
R2 confirmation;
seed strategy và migration result;
fresh/legacy database behavior;
register-builtin live result;
handler catalog/unknown handler result;
registry projection result;
stdio tools/list/tools/call;
A/B policy isolation;
admin-token/client-install boundary;
EOF/no orphan;
full regression mới;
passed/failed/ignored/blocked/not-run;
working tree/HEAD;
remote exact-SHA CI.
```

## 11. Acceptance Revision 3

Chỉ kết luận:

```text
MCP CLI dynamic tool registry / Revision 3: PASS local
```

khi đồng thời:

```text
active runtime tool state lấy từ persistent registry, không từ hardcoded active array;
fresh database seed/migration hoạt động;
legacy backfill an toàn;
CLI register-builtin/publish/enable evidence live;
unknown/arbitrary handler bị reject;
tools/list và tools/call phản ánh registry thật;
project A/B isolation PASS;
client install không cần project ID/admin token;
admin mutation boundary vẫn giữ;
full all-target regression mới có 0 failed;
EOF/no orphan PASS;
git diff --check PASS.
```

Nếu migration seed hoặc live projection chưa chạy được:

```text
MCP CLI dynamic tool registry / Revision 3: PARTIAL local
```

Không nghiệm thu chỉ vì five contract tests pass; mục tiêu là registry persistent thật sự điều khiển tool mà Agent CLI nhận và gọi qua MCP runtime.
