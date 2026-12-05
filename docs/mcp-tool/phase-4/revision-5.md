# ForgeRust MCP Tool — Phase 4 / Revision 5
## Hướng dẫn hoàn tất audit runtime, backup/restore và release verification

> Ngày: 2026-12-05
>
> Nguồn: `docs/mcp-tool/phase-4/revision-4-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION / BLOCKER RESOLUTION

## 1. Kết luận Revision 4

R4 đã triển khai code cho:

```text
admin API v1 compatibility aliases
audit integrity chain và verifier
audit export bounded/redacted
backup metadata endpoint
retention metadata
fail-closed degraded behavior
```

Nhưng các runtime evidence quan trọng chưa chạy được vì database fixture thiếu quyền tạo schema disposable:

```text
mcp_audit_integrity runtime: BLOCKED
mcp_audit_export runtime: BLOCKED
backup/restore/DR runtime: BLOCKED
deployment/rollback smoke: BLOCKED
full all-targets sau R4: NOT RUN
```

Kết luận phải giữ:

```text
MCP Phase 4 / Revision 4: PARTIAL local
```

Không được đánh dấu PASS bằng cách dùng code review, test cũ của R3 hoặc sửa test để bỏ qua fixture privilege.

## 2. Mục tiêu Revision 5

R5 tập trung giải quyết blocker và tạo evidence runtime mới:

1. Cung cấp disposable MariaDB account/schema có quyền `CREATE DATABASE` và `DROP DATABASE`, hoặc một isolated database provisioning mechanism tương đương.
2. Chạy thật `mcp_audit_integrity` và `mcp_audit_export` qua production HTTP boundary.
3. Chạy backup/restore/reconciliation smoke trên database isolated.
4. Chạy production-like deployment/rollback smoke.
5. Chạy lại toàn bộ Phase 3/Phase 4 regression và `cargo test --all-targets` sau R4 changes.
6. Regenerate `revision-5-rp.md` với kết quả thực tế.

Nếu environment không thể cấp quyền fixture, phải ghi rõ:

```text
MCP Phase 4 / Revision 5: BLOCKED local
```

cho các nhóm bị ảnh hưởng; không claim R4/R5 PASS.

## 3. Database fixture và quyền tối thiểu

### 3.1 Cấu hình fixture

Dùng `FORGERUST_MCP_TEST_DATABASE_URL` trỏ tới MariaDB test account có quyền tối thiểu cần thiết cho harness:

```text
CREATE DATABASE
DROP DATABASE
CREATE/ALTER/INSERT/UPDATE/SELECT trong disposable schema
```

Không dùng credential thật trong report hoặc commit. Không sửa/xóa application schema đang phục vụ môi trường khác.

Trước khi chạy test, xác nhận bằng một preflight an toàn:

```text
database connection thành công;
account/database scope đúng;
CREATE DATABASE trên tên fixture ngẫu nhiên thành công;
DROP DATABASE chỉ với fixture vừa tạo thành công;
```

Preflight phải cleanup fixture khi test setup thất bại. Nếu cleanup không chắc chắn, dừng và báo `BLOCKED`; không lặp lại destructive command trên schema không xác định.

### 3.2 Isolation rules

Tên database fixture phải:

```text
unique cho test run;
không trùng application schema;
không nhận raw name từ agent request;
được quote/validate theo database driver;
được cleanup sau test;
```

Nếu CI không cho phép `CREATE DATABASE`, dùng schema/database được provision trước bởi CI job hoặc admin fixture, nhưng phải chứng minh test runs độc lập và không xóa dữ liệu ngoài fixture. Không chuyển sang application database để làm workaround.

## 4. Audit integrity runtime

Chạy target mới qua database/MariaDB runtime thật và kiểm tra:

```text
mutation tạo audit event đầu tiên;
previous_digest/event_digest được lưu đúng;
mutation tiếp theo nối đúng chain;
GET /api/mcp/admin/audit/verify trả verified;
verify response bounded và không trả event payload nhạy cảm;
```

Tạo corruption chỉ trong disposable fixture, từng case một:

```text
xóa event giữa chain;
sửa action/outcome/resource;
sửa previous_digest;
sửa event_digest;
tạo duplicate event ID;
tạo sequence gap;
```

Mỗi corruption phải:

```text
verifier phát hiện;
HTTP trả stable 503/typed registry_unavailable theo contract;
không trả raw audit row/SQL/path/credential;
không tự sửa hoặc xóa audit history;
readiness/degraded behavior đúng policy;
```

Sau mỗi case phải recreate/restore fixture sạch. Không để corruption test ảnh hưởng test kế tiếp.

### 4.1 Chống false positive

Không gọi verifier trực tiếp trong unit test để claim HTTP runtime PASS. Tối thiểu phải có:

```text
authenticated HTTP request thật;
Admin role thật trong fixture;
production audit repository/service path;
response status/body được parse qua wire;
unauthorized user bị reject;
agent data plane không truy cập verifier/export.
```

## 5. Audit export runtime

Test `GET /api/mcp/admin/audit/export` qua authenticated HTTP:

```text
Admin hợp lệ -> export mcp-audit-v1;
non-Admin -> 403;
unauthenticated -> 401;
page/limit/time bounds được enforce;
order deterministic;
maximum 100 rows/response;
redaction giữ nguyên;
export action được audit nhưng không tạo vòng lặp vô hạn;
```

Kiểm tra export không chứa:

```text
Authorization/JWT/token;
DB URL/password/private key;
absolute source path;
raw SQL;
skill content/reference body;
FileService/internal handle;
unbounded request/payload.
```

Test oversized/invalid query parameters phải trả lỗi bounded, không query toàn bộ audit table vào memory.

## 6. Backup/restore và reconciliation runtime

### 6.1 Backup contract

`GET /api/mcp/admin/backup` hiện là metadata-only. Phải xác minh:

```text
chỉ Admin được gọi;
response không chứa credential, path, SQL hoặc skill content;
metadata schema/migration/revision bounded;
backup metadata không bị hiểu nhầm là data backup;
```

Nếu R5 cần tạo backup data thực, dùng công cụ deployment/database được phê duyệt ngoài request path; không trả SQL dump qua MCP admin response.

### 6.2 Restore smoke

Trên isolated database:

```text
apply migrations;
register/publish/enable tool;
perform approval-protected mutation nếu fixture hỗ trợ;
create audit chain và record revision;
create backup theo documented procedure;
restore vào database isolated mới;
verify schema/migration version;
verify audit integrity;
start AppState mới;
reconcile projection;
readyz PASS sau verification;
tools/list và admin list phản ánh persisted state;
revision không reset hoặc giảm ngoài policy;
disabled/removed tool không resurrect.
```

Nếu restore làm revision lùi hoặc audit chain invalid:

```text
server fail closed/not ready;
không nhận admin/MCP mutation;
error không lộ database detail;
operator action được document;
```

Không dùng backup/restore giả chỉ sao chép struct memory hoặc gọi domain helper trực tiếp.

## 7. Deployment và rollback smoke

Dùng configuration fixture không chứa credential thật:

```text
apply migrations vào isolated database;
start production-like server;
GET /healthz -> liveness;
GET /readyz -> ready sau registry/policy/audit reconciliation;
admin v1 authenticated read/mutation;
MCP HTTP/stdio tools/list và tools/call;
start drain/shutdown;
new MCP work -> stable 503/server_draining;
restart từ cùng persisted state;
readyz PASS sau recovery.
```

Rollback smoke phải xác minh:

```text
binary/schema compatibility được kiểm tra trước traffic;
old binary không chạy với incompatible migration;
drain trước rollback;
partial mutation không được báo success;
audit/recovery outcome bounded;
operator test channel disabled khi production;
```

Không chạy destructive rollback trên application database. Nếu rollback chưa thể chạy an toàn trong môi trường hiện tại, ghi `BLOCKED` với dependency cụ thể.

## 8. Metrics và degraded-mode verification

R4 chỉ ghi metrics là bounded local. R5 cần test runtime:

```text
metrics endpoint auth và role boundary;
fixed labels không chứa raw user input;
audit verifier failure metric tăng đúng;
export/backup rejection counters bounded;
readiness chuyển not-ready khi registry/audit dependency bắt buộc unavailable;
rate-limit MariaDB failure theo documented fail-closed policy;
server draining không trả readiness 200.
```

Không claim external Redis hoặc distributed rate-limit platform. Nếu MariaDB fixed-window limiter không thể kết nối:

```text
protected request bị reject hoặc degraded mode đúng policy;
không bypass limit;
không retry vô hạn;
không log credential/DB URL.
```

## 9. Full validation bắt buộc

Sau khi fixture privilege được giải quyết và mọi R5 smoke hoàn tất:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib modules::mcp --no-fail-fast -- --test-threads=1
cargo test --test mcp_audit_integrity --no-fail-fast -- --test-threads=1
cargo test --test mcp_audit_export --no-fail-fast -- --test-threads=1
cargo test --test mcp_disaster_recovery --no-fail-fast -- --test-threads=1
cargo test --test mcp_admin_versioning --no-fail-fast -- --test-threads=1
cargo test --test mcp_admin_auth --test mcp_admin_tools --test mcp_policy --test mcp_audit --no-fail-fast -- --test-threads=1
cargo test --test mcp_persistence --test mcp_reconciliation --test mcp_operations --no-fail-fast -- --test-threads=1
cargo test --test mcp_http --test mcp_http_auth --test mcp_http_isolation --test mcp_http_notifications --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_compat --test mcp_http_shutdown --test mcp_http_sse_hardening --test mcp_http_security --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

Report phải tách rõ:

```text
passed;
failed;
ignored + lý do;
blocked + fixture/dependency;
warnings;
R4 targets runtime result;
backup/restore result;
rollback result;
working tree/HEAD/release commit;
remote exact-SHA CI.
```

Không dùng kết quả R3 hoặc R4 trước blocker làm evidence mới cho R5. Không ghi full all-targets PASS nếu command chưa chạy sau R4 changes.

## 10. Report Revision 5

Sau implementation và runtime verification tạo:

```text
docs/mcp-tool/phase-4/revision-5-rp.md
```

Report phải ghi:

```text
fixture privilege/preflight result;
audit integrity tamper runtime;
audit export HTTP runtime;
backup metadata/data restore scope;
reconciliation after restore;
deployment/rollback smoke;
metrics/degraded/rate-limit behavior;
Phase 3 regression;
full all-targets;
passed/failed/ignored/blocked;
working-tree/HEAD/release evidence;
remote exact-SHA CI hoặc NOT RUN.
```

Nếu fixture vẫn không có `CREATE DATABASE` hoặc equivalent isolated provisioning:

```text
R5 runtime evidence: BLOCKED
MCP Phase 4 / Revision 5: PARTIAL local
```

Không đánh dấu PASS chỉ vì code đã compile.

## 11. Acceptance Revision 5

Chỉ kết luận:

```text
MCP Phase 4 / Revision 5: PASS local
```

khi đồng thời đạt:

```text
audit integrity verifier tamper test PASS qua runtime boundary;
audit export auth/bounds/redaction PASS;
backup/restore/reconciliation runtime PASS;
deployment/rollback smoke PASS hoặc documented safe not-applicable evidence;
metrics/degraded/rate-limit behavior PASS đúng phạm vi;
Phase 3 HTTP/stdio regression PASS;
full cargo test --all-targets PASS;
git diff --check PASS.
```

Nếu backup/restore, integrity/export runtime hoặc full regression chưa chạy, bắt buộc dùng:

```text
MCP Phase 4 / Revision 5: PARTIAL local
```

Remote exact-SHA CI ghi `NOT RUN` nếu chưa chạy. Working tree dirty và release commit unavailable phải được ghi chính xác, không ảnh hưởng cách mô tả evidence nhưng không được che giấu.
