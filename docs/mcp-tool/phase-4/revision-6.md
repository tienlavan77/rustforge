# ForgeRust MCP Tool — Phase 4 / Revision 6
## Hướng dẫn sửa audit digest insert và nghiệm thu integrity, export, restore

> Ngày: 2026-12-05
>
> Nguồn: `docs/mcp-tool/phase-4/revision-5-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION / BLOCKER RESOLUTION

## 1. Kết luận Revision 5

R5 đã giải quyết được database fixture blocker:

```text
MariaDB disposable server: PASS
CREATE/DROP DATABASE preflight: PASS
isolated migration/cleanup: PASS
```

Các runtime target đã đi đến production HTTP/MariaDB boundary, nhưng audit chain insert đầu tiên vẫn lỗi sau migration `20261205000500_mcp_audit_integrity`:

```text
mcp_audit_integrity -> 503 registry_unavailable
mcp_audit_export -> blocked by audit insert
backup/restore -> blocked by audit chain creation
rollback smoke -> blocked
full all-targets after R4 integrity changes -> NOT RUN
```

Không được bỏ qua test hoặc biến lỗi thành ignored. Trạng thái hiện tại:

```text
MCP Phase 4 / Revision 5: PARTIAL local
```

## 2. Mục tiêu Revision 6

R6 chỉ tập trung sửa defect digest audit insert và hoàn tất evidence bị chặn:

1. Xác định chính xác lỗi đầu tiên khi ghi `previous_digest/event_digest`.
2. Sửa schema/model/serialization/transaction theo đúng dữ liệu runtime.
3. Giữ audit chain atomic với mutation hiện tại.
4. Chạy lại integrity tamper và export qua HTTP thật.
5. Chạy backup/restore/reconciliation và deployment/rollback smoke.
6. Chạy full Phase 3/Phase 4 regression và `cargo test --all-targets` sau thay đổi.
7. Tạo `docs/mcp-tool/phase-4/revision-6-rp.md` bằng evidence mới.

Không làm trong R6:

```text
không bỏ digest để làm test pass;
không bỏ audit insert khỏi transaction;
không catch lỗi rồi báo mutation success;
không dùng audit fixture giả thay cho production repository;
không đổi MCP wire contract;
không claim external Redis/distributed limiter;
không commit/push/trigger remote CI nếu chưa được yêu cầu.
```

## 3. Điều tra lỗi audit insert

### 3.1 Bắt lỗi gốc, không chỉ typed error

Trong disposable database, chạy đúng flow tạo audit event đầu tiên sau integrity migration và thu thập nội bộ:

```text
SQLSTATE/error kind;
failed table/column constraint;
serialized previous_digest/event_digest length;
NULL/empty/default behavior;
character set/collation nếu liên quan;
transaction state sau lỗi;
```

Diagnostics phải được redacted trước khi xuất report. Report chỉ ghi loại lỗi, không ghi database URL, password, raw SQL chứa secret hoặc full payload.

Các điểm cần đối chiếu:

```text
migration column type/length;
Rust struct field type/Option semantics;
SQL bind type và byte length;
event canonical serialization;
hex/base64/prefix format;
unique/index constraints;
existing audit insert path và integrity insert path;
```

Không sửa bằng cách truncate digest. Digest phải được verify bằng đúng canonical bytes và format đã document.

### 3.2 Contract digest

Chốt một format duy nhất, ví dụ:

```text
previous_digest: NULL cho event đầu tiên hoặc canonical genesis value;
event_digest: sha256:<lowercase-hex>;
```

Nếu dùng prefix `sha256:`, schema phải chứa đủ bytes cho prefix và digest. Mọi code path tạo audit event phải dùng cùng helper:

```text
canonical audit fields
  -> deterministic serialization
  -> previous digest lookup
  -> event digest calculation
  -> bounded insert
```

Không để API handler, CLI handler và repository tự tính digest theo cách khác nhau.

### 3.3 First event và chain ordering

Test riêng:

```text
first event insert thành công với previous_digest theo contract;
event thứ hai tham chiếu đúng event trước;
concurrent mutation không tạo chain fork ngoài policy;
rollback không tạo event/digest gap;
retry idempotent không tạo duplicate chain event;
```

Audit mutation thành công phải atomic với registry mutation nếu đó là contract hiện tại:

```text
registry update + audit insert + revision head update
-> cùng transaction
-> commit hoặc rollback toàn bộ
```

Notification/projection chỉ chạy sau commit. Lỗi digest insert phải làm mutation fail và không phát success event/list_changed.

## 4. Integrity runtime sau khi sửa

Chạy qua authenticated production HTTP boundary trên disposable schema:

```text
mutation A tạo audit event đầu tiên;
mutation B tạo event nối chain;
GET /api/mcp/admin/audit/verify -> verified;
GET /api/mcp/admin/audit/export -> mcp-audit-v1 bounded response;
```

Tạo từng corruption case trên fixture riêng:

```text
sửa previous_digest;
sửa event_digest;
sửa action/outcome/resource;
xóa event giữa chain;
tạo duplicate event ID;
tạo sequence gap;
```

Mỗi case phải chứng minh:

```text
verifier phát hiện corruption;
HTTP trả stable 503/typed registry_unavailable;
không trả audit payload bị lỗi;
không tự sửa/xóa history;
readiness/degraded state đúng contract;
khôi phục fixture sạch sau test.
```

Test denial:

```text
unauthenticated -> 401;
non-Admin -> 403;
agent JSON-RPC -> không có audit verify/export route;
wrong project/admin scope -> reject theo policy;
```

## 5. Audit export và backup

### 5.1 Export

Xác minh runtime:

```text
Admin export PASS;
limit tối đa 100 rows được enforce;
filter/time/page bounds bounded;
ordering deterministic;
redaction ổn định;
export action không tạo vòng lặp audit vô hạn;
```

Không được có trong response:

```text
Authorization/JWT/token;
DB URL/password/private key;
absolute path/raw SQL;
skill content/reference body;
FileService/internal handle;
unbounded request body.
```

### 5.2 Backup metadata

Nếu endpoint chỉ trả metadata, report phải gọi chính xác là:

```text
backup metadata: PASS
full data backup: NOT CLAIMED nếu chưa chạy
```

Xác minh metadata không bị hiểu nhầm là backup data. Nếu có backup/restore procedure thật, chạy ngoài MCP response path bằng công cụ được phê duyệt và ghi scope rõ ràng.

## 6. Restore/reconciliation smoke

Trên database isolated mới:

```text
apply migrations;
create registry/policy/audit chain;
record revision và integrity verification;
backup theo documented procedure;
restore sang database isolated thứ hai;
verify schema/migration version;
verify audit chain;
khởi tạo AppState mới;
reconcile live projection;
GET /readyz -> PASS sau reconciliation;
admin tools và MCP tools/list khớp persisted state;
disabled/removed tool không resurrect;
revision không reset/lùi ngoài policy;
```

Failure injection:

```text
restore thiếu bảng integrity;
corrupt digest trong restored DB;
registry head mismatch;
invalid handler mapping;
policy row malformed;
```

Mỗi lỗi phải fail closed/not ready và không lộ SQL/path/credential. Không dùng copy memory hoặc gọi helper trực tiếp để thay restore runtime.

## 7. Deployment/rollback smoke

Chạy production-like local process với fixture credentials:

```text
migrations apply;
server startup;
/healthz liveness;
/readyz ready;
admin v1 read/mutation;
MCP HTTP/stdio list/call;
backup/restore isolated state;
drain/shutdown;
new MCP request -> 503 server_draining;
restart từ persisted state;
reconcile và readyz PASS.
```

Rollback phải kiểm tra:

```text
schema/binary compatibility trước traffic;
drain trước rollback;
mutation timeout sau commit không duplicate khi retry;
recovery audit bounded;
operator test channel disabled trong production;
```

Nếu không thể chạy rollback an toàn, ghi `BLOCKED` với dependency, không gắn PASS vào code review.

## 8. Full regression bắt buộc

Sau khi sửa digest insert, chạy lại toàn bộ:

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

Không dùng PASS của R3 hoặc R4 làm evidence mới. Report phải phân biệt:

```text
passed;
failed;
ignored + lý do;
blocked + fixture/dependency;
warnings;
full all-targets sau digest fix;
working tree/HEAD/release commit;
remote exact-SHA CI.
```

## 9. Report Revision 6

Sau implementation và verification tạo:

```text
docs/mcp-tool/phase-4/revision-6-rp.md
```

Phải ghi rõ:

```text
root cause digest insert;
format/schema/serialization fix;
first-event và chain runtime;
audit verify tamper runtime;
audit export runtime;
backup metadata vs full backup scope;
restore/reconciliation;
deployment/rollback;
Phase 3 regression;
full all-targets;
passed/failed/ignored/blocked;
working tree/HEAD/release evidence;
remote exact-SHA CI hoặc NOT RUN.
```

## 10. Acceptance Revision 6

Chỉ kết luận:

```text
MCP Phase 4 / Revision 6: PASS local
```

khi đồng thời đạt:

```text
digest insert đầu tiên PASS trên disposable MariaDB;
audit chain second event PASS;
rollback không để audit false success;
integrity tamper verifier PASS qua HTTP;
audit export auth/bounds/redaction PASS;
backup/restore/reconciliation PASS đúng scope;
deployment/rollback smoke PASS hoặc blocker được ghi chính xác;
Phase 3 HTTP/stdio regression PASS;
full cargo test --all-targets PASS;
git diff --check PASS.
```

Nếu digest insert vẫn fail, hoặc integrity/export/restore/full regression chưa chạy sau fix, kết luận bắt buộc:

```text
MCP Phase 4 / Revision 6: PARTIAL local
```

Remote exact-SHA CI ghi `NOT RUN` nếu chưa chạy. Không commit, push hoặc trigger remote CI nếu chưa được yêu cầu.
