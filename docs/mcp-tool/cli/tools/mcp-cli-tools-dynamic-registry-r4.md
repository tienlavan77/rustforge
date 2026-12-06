# ForgeRust MCP CLI Dynamic Registry — Revision 4
## Hướng dẫn khôi phục môi trường quota, chạy live registry và nghiệm thu

> Ngày: 2026-12-06
>
> Nguồn: `mcp-cli-tools-dynamic-registry-r3-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION / ENVIRONMENT RECOVERY AND LIVE VERIFICATION

## 1. Kết luận Revision 3

R3 đã cải thiện idempotent backfill:

```text
baseline row backfill theo từng `(name, version)`: PASS theo implementation
handler_key + legacy handler validation: fail closed
5 dynamic registry contract tests: PASS
cargo check --all-targets: PASS
```

Nhưng chưa được nghiệm thu vì:

```text
mcp_stdio: 0 passed, 3 failed
root cause: Filesystem ... QuotaExceeded
full all-target regression: không có summary đáng tin cậy
live MariaDB register/publish/enable: CHƯA CÓ
live disabled-row projection: CHƯA CÓ
live unknown-handler behavior: CHƯA CÓ
live A/B stdio isolation: CHƯA CÓ
EOF/no-orphan: CHƯA CÓ do quota
```

Trạng thái bắt buộc:

```text
MCP CLI dynamic tool registry / Revision 3: PARTIAL local
```

Không được gọi quota failure là lỗi logic, nhưng cũng không được gọi test bị quota block là PASS.

## 2. Mục tiêu Revision 4

R4 tập trung khôi phục môi trường và lấy fresh runtime evidence:

1. Giải phóng hoặc chuyển test temporary storage sang volume có quota đủ.
2. Không xóa production data, worker data, user data hoặc database data để lấy disk.
3. Chạy lại `mcp_stdio` và xác nhận EOF/no-orphan.
4. Chạy disposable MariaDB lifecycle thật.
5. Chứng minh seed/backfill và register/publish/enable live.
6. Chứng minh database projection điều khiển `tools/list`/`tools/call`.
7. Chứng minh disabled row và unknown handler fail closed.
8. Chứng minh A/B isolation trên stdio.
9. Chạy full regression mới.
10. Tạo `mcp-cli-tools-dynamic-registry-r4-rp.md`.

Không làm:

```text
không xóa dữ liệu để che quota;
không đánh dấu 3 mcp_stdio failures thành ignored;
không copy số test cũ;
không fallback về hardcoded active tool list;
không bỏ builtin handler allowlist;
không cho arbitrary executable/shell/dynamic library;
không bỏ admin token khỏi register-builtin;
không đưa token/database URL/raw skill content vào report.
```

## 3. Xử lý filesystem quota an toàn

### 3.1 Xác định blocker

Ghi lại redacted:

```text
filesystem nào bị quota;
target/fixture/temp path nào không ghi được;
quota là bytes hay inode;
MariaDB fixture nằm trên volume nào;
MCP stdio fixture ghi file nào;
```

Không ghi sensitive absolute path nếu không cần.

### 3.2 Recovery

Chỉ dùng disposable/test-owned resources. Có thể:

```text
chuyển target/temp fixture sang volume test được phép;
cleanup artifact test thuộc run hiện tại;
giảm fixture payload hợp lệ mà không giảm coverage;
dùng unique temp directory trên volume đủ quota;
```

Không tự ý:

```text
xóa production/application database;
kill/restart worker/server không thuộc disposable test;
rm -rf thư mục không xác định ownership;
xóa logs/audit để che lỗi;
đổi test thành ignored;
tăng quota bằng cách phá dữ liệu khác.
```

Nếu không thể phục hồi volume test an toàn:

```text
filesystem fixture: BLOCKED
mcp_stdio: BLOCKED/NOT RUN
full regression: BLOCKED/NOT RUN
status: PARTIAL local
```

## 4. Fresh stdio regression

Sau khi fixture storage hoạt động:

```bash
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
```

Bắt buộc:

```text
initialize/tools/list/tools/call PASS;
stdout protocol-only;
stderr diagnostics-only;
EOF làm child exit bounded;
no orphan;
quota không còn failure.
```

Nếu test vẫn fail, ghi error thực tế và không chuyển sang PASS.

## 5. Live migration và database projection

Dùng disposable MariaDB riêng, không dùng production schema.

### Fresh database

Xác nhận:

```text
migration/persistence initialization hoàn tất;
ba built-in rows được seed/backfill đầy đủ;
handler_key/schema/capability/version đúng;
projection load được từ database;
không duplicate.
```

### Existing database

Xác nhận:

```text
row thiếu handler_key được backfill đúng;
row đã có handler_key không bị overwrite sai;
unknown mapping fail closed;
backfill idempotent;
transaction rollback đúng khi row invalid.
```

R3 dùng explicit `persistence::initialize` transaction thay vì SQL migration JSON seed. R4 phải chứng minh strategy này bằng live database test hoặc chuyển seed metadata vào migration có versioned evidence. Không để server startup silently mutate registry ngoài transaction/audit boundary.

## 6. Live register/publish/enable

Với database disposable và quyền operator hợp lệ:

```bash
forgerust mcp tools handlers list --json
forgerust mcp tools register-builtin \
  --builtin skills_discover \
  --yes
forgerust mcp tools publish \
  --name skills_discover \
  --version 1 \
  --yes
forgerust mcp tools enable \
  --name skills_discover \
  --version 1 \
  --yes
```

Report phải phân biệt:

```text
register-builtin là registry mutation và vẫn qua admin/token boundary;
mcp client install là local settings, không dùng admin executor.
```

Không ghi token vào shell transcript/report. Kiểm tra live:

```text
register persistent row;
duplicate same metadata idempotent;
conflicting duplicate reject;
unknown builtin reject;
dry-run không mutate;
publish/enable lifecycle thay đổi đúng;
row query sau command thấy state persistent.
```

Nếu token/control plane không khả dụng, status live mutation là `BLOCKED/NOT RUN`, không tự bỏ security boundary.

## 7. Chứng minh runtime không còn hardcode active list

Dùng disposable registry để thay đổi state sau seed:

```text
disable hoặc remove skills_discover row;
restart MCP stdio process;
`tools/list` không còn skills_discover;
`tools/call` bị reject.
```

Sau đó re-enable hoặc register lại:

```text
restart process;
`tools/list` có lại tool;
`tools/call` dispatch đúng builtin handler.
```

Đây là test bắt buộc. Nếu cả ba rows luôn enabled thì test không chứng minh runtime đọc database thay vì hardcoded list.

Unknown handler test:

```text
insert/prepare disposable row với handler_key không thuộc catalog;
restart/load projection;
row không được expose;
call bị reject bounded;
process không panic.
```

Không thực hiện unknown-handler mutation trên production hoặc database không disposable.

## 8. A/B project isolation

Dùng hai registered disposable projects:

```text
A expose skills_discover;
B không expose skills_discover;
```

Chạy MCP stdio thật:

```text
A `mcp-server --project-id A`:
  tools/list có skills_discover;
  tools/call thành công nếu policy/capability hợp lệ.

B `mcp-server --project-id B`:
  tools/list không có skills_discover;
  tools/call bị tool_not_allowed/tool_not_found.
```

Kiểm tra thêm:

```text
A remove exposure không đổi B;
registry disable thắng cả A và B;
request argument không đổi project binding;
EOF/no orphan cho cả hai child.
```

## 9. Tests bắt buộc

Tạo hoặc mở rộng:

```text
tests/mcp_cli_tools_dynamic_registry.rs
tests/mcp_cli_tools_register_builtin.rs
tests/mcp_cli_tools_registry_migration.rs
tests/mcp_cli_tools_dynamic_stdio.rs
tests/mcp_cli_tools_project_scope.rs
tests/mcp_cli_install_current_project.rs
```

Coverage fresh:

```text
quota-safe fixture startup/cleanup;
fresh and existing registry seed;
register/publish/enable live;
disabled-row projection;
unknown handler fail closed;
A/B stdio list/call;
admin token negative control;
client install no-token;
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
cargo test --test mcp_cli_tools_project_scope --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_install_current_project --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

Report phải ghi:

```text
fresh pass/fail counts;
ignored + reason;
blocked/not-run + dependency;
quota root cause/recovery;
MariaDB lifecycle;
seed/backfill;
registry projection;
A/B stdio;
admin/client token boundary;
Claude/Codex vendor status;
working tree/HEAD.
```

Nếu còn `Filesystem QuotaExceeded`, `PoolTimedOut` hoặc bất kỳ failed test nào:

```text
MCP CLI dynamic tool registry / Revision 4: PARTIAL local
```

## 11. Report Revision 4

Tạo:

```text
docs/mcp-tool/cli/tools/mcp-cli-tools-dynamic-registry-r4-rp.md
```

Report phải tách inherited R1/R2/R3 evidence khỏi fresh R4 evidence. Không copy `5 passed` hoặc các số full regression cũ để thay thế runtime test mới.

## 12. Acceptance Revision 4

Chỉ kết luận:

```text
MCP CLI dynamic tool registry / Revision 4: PASS local
```

khi:

```text
quota blocker đã được xử lý hoặc test environment được cung cấp an toàn;
migration/seed/backfill live PASS;
active runtime list được điều khiển bởi persistent registry;
register/publish/enable live evidence PASS;
disabled/unknown rows fail closed;
A/B stdio tools/list/tools/call PASS;
EOF/no orphan PASS;
client install vẫn không cần admin token/project ID;
admin registry mutation boundary vẫn giữ;
full all-target regression mới có 0 failed;
git diff --check PASS.
```

Nếu chỉ contract tests pass hoặc database/stdio bị quota block:

```text
MCP CLI dynamic tool registry / Revision 4: PARTIAL local
```
