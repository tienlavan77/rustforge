# ForgeRust MCP Tool — Phase 4 / Revision 8
## Hướng dẫn hoàn tất production evidence, retention policy và release handoff

> Ngày: 2026-12-05
>
> Nguồn: `docs/mcp-tool/phase-4/revision-7-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION / RELEASE CLOSURE

## 1. Kết luận Revision 7

R7 đã đạt runtime evidence đầy đủ trong phạm vi isolated local deployment:

```text
admin API v1 compatibility                 PASS runtime
startup/migration/upgrade checks           PASS runtime
audit soft archive                         PASS runtime
audit integrity/export                    PASS runtime
metrics/alerts/degraded behavior           PASS bounded local contract
isolated logical backup/restore            PASS runtime
rollback compatibility                     PASS isolated runtime
Phase 3 regression                         PASS
Phase 4 regression                         PASS
full cargo test --all-targets              PASS
```

Tuy nhiên R7 chưa được gọi là operationally ready toàn diện vì:

```text
retention deletion enforcement              DEFERRED / NOT IMPLEMENTED
production backup provider                 NOT VERIFIED / NOT RUN
MCP Phase 4 / Revision 7                   PARTIAL local
```

Giới hạn phải giữ nguyên:

```text
working tree: DIRTY
release commit: NOT AVAILABLE
remote exact-SHA CI: NOT RUN
external Redis/distributed limiter: NOT CLAIMED
```

R8 là release-closure decision. Không được tự động nâng R7 thành PASS nếu chưa xử lý hoặc chấp nhận rõ các giới hạn trên.

## 2. Mục tiêu Revision 8

R8 phải chọn và document rõ một trong hai hướng:

### Hướng A — Hoàn tất production evidence

Cung cấp production-like backup provider fixture, encryption/key ownership evidence và retention enforcement runtime thật; sau đó chạy full regression.

### Hướng B — Chốt local operational scope

Nếu production backup provider không thuộc quyền kiểm soát của repository/môi trường:

```text
giữ retention deletion ở trạng thái DEFERRED / NOT IMPLEMENTED;
ghi production backup provider NOT VERIFIED / NOT RUN;
đóng gói runbook với owner/dependency rõ ràng;
không gọi local evidence là production compliance;
đánh dấu Phase 4 là PASS local trong verified isolated scope hoặc PARTIAL local nếu acceptance yêu cầu production evidence bắt buộc.
```

Không được tạo fake provider, fake encryption, fake archive hoặc test giả để biến `NOT RUN` thành PASS.

## 3. Retention policy decision

### 3.1 Giữ append-only mặc định

Audit evidence vẫn phải:

```text
append-only;
chained integrity;
Admin-only query/export/archive;
soft archive bounded;
không xóa vật lý tùy tiện;
archive không phá digest verification;
```

Nếu triển khai retention deletion trong R8, phải có:

```text
explicit policy/configuration;
minimum retention period;
legal/operational hold;
two-person approval;
pre-delete integrity verification;
bounded batch size;
transaction/audit evidence;
restore/verification test;
```

Deletion không được là một endpoint agent-facing. Mọi operation phải audit metadata mà không lưu raw content/secret.

### 3.2 Nếu retention deletion tiếp tục deferred

Runbook và report phải ghi chính xác:

```text
soft archive: PASS runtime;
physical deletion: DEFERRED / NOT IMPLEMENTED;
archived rows vẫn giữ append-only evidence;
operator chịu trách nhiệm retention storage lifecycle;
```

Không gọi `archived_at` là deletion enforcement.

## 4. Production backup provider evidence

### 4.1 Nếu có provider thật

Chỉ chạy trên environment được ủy quyền và dùng credential qua secret manager, không đưa credential vào source/log/report.

Phải chứng minh:

```text
backup owner và access role;
encryption at rest;
key ownership/rotation;
backup retention/immutability;
restore target isolation;
restore audit integrity;
registry/policy/revision reconciliation;
rollback/incident procedure;
```

Backup data không được đi qua MCP response path. MCP endpoint vẫn chỉ metadata-only nếu đó là contract đã freeze.

### 4.2 Nếu không có provider

Ghi rõ từng mục:

```text
production backup provider: NOT VERIFIED / NOT RUN;
encryption key ownership: NOT VERIFIED / NOT RUN;
production archive retention: NOT VERIFIED / NOT RUN;
isolated logical dump/restore: PASS runtime;
```

Không claim production operational readiness cho những mục chưa chạy. Handoff dependency cho deployment owner với preflight checklist cụ thể.

## 5. Release-readiness contract

Tạo checklist release gồm:

```text
migration checksum/version verified;
startup verifies migrations before listener bind;
audit chain verified before readiness;
registry/policy projection reconciled;
Admin v1 auth/RBAC/approval verified;
agent data plane cannot mutate control plane;
soft archive/deletion policy explicit;
backup/restore scope explicit;
metrics/alerts/degraded behavior documented;
MariaDB rate-limit failure is fail-closed;
operator test channel disabled in production;
healthz/readyz/drain behavior verified;
secret-safe logs/errors/exports;
rollback compatibility verified;
full regression after final changes.
```

Mỗi checkbox phải có:

```text
command/test/evidence;
PASS, PARTIAL, BLOCKED hoặc NOT RUN;
owner/dependency nếu chưa chạy.
```

## 6. Security closure

R8 phải review lại các output sau final changes:

```text
Admin API responses;
audit verify/export/archive responses;
backup metadata;
metrics endpoint;
health/readiness errors;
startup/migration failures;
rollback/recovery diagnostics;
```

Không được xuất hiện:

```text
Authorization/JWT/token;
DB URL/password/private key;
raw SQL;
absolute source path;
skill content/reference body;
FileService/internal handles;
unbounded request payload.
```

Kiểm tra production:

```text
FORGERUST_MCP_OPERATOR_TEST bị vô hiệu khi APP_ENV=production;
agent tools/list/tools/call không có admin mutation/verify/export/archive;
project A/B/global isolation giữ nguyên;
rate-limit key lấy từ trusted principal/session/project;
archive/delete không bypass approval;
```

## 7. Final regression

Sau mọi thay đổi R8 chạy lại:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib modules::mcp --no-fail-fast -- --test-threads=1
cargo test --test mcp_admin_auth --test mcp_admin_tools --test mcp_admin_versioning --test mcp_policy --no-fail-fast -- --test-threads=1
cargo test --test mcp_audit --test mcp_audit_integrity --test mcp_audit_export --test mcp_audit_retention --no-fail-fast -- --test-threads=1
cargo test --test mcp_persistence --test mcp_reconciliation --test mcp_operations --test mcp_disaster_recovery --no-fail-fast -- --test-threads=1
cargo test --test mcp_http --test mcp_http_auth --test mcp_http_isolation --test mcp_http_notifications --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_compat --test mcp_http_shutdown --test mcp_http_sse_hardening --test mcp_http_security --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

Report phải phân biệt:

```text
passed;
failed;
ignored + reason;
blocked + dependency;
not run;
local isolated evidence;
production provider evidence;
working tree/HEAD/release commit;
remote exact-SHA CI.
```

Không copy PASS của R7 nếu R8 thay đổi code. Nếu chỉ thay runbook/policy, vẫn phải chạy các target affected và ghi scope.

## 8. Report Revision 8

Sau implementation/decision và verification tạo:

```text
docs/mcp-tool/phase-4/revision-8-rp.md
```

Report phải gồm:

```text
R7 status confirmation;
retention decision và enforcement scope;
production backup provider status;
encryption/key ownership status;
release checklist;
backup/restore/reconciliation evidence;
security/secret-safety closure;
metrics/alerts/degraded behavior;
Phase 3/Phase 4 regression;
full validation;
passed/failed/ignored/blocked/not-run;
working-tree/HEAD/release evidence;
remote exact-SHA CI hoặc NOT RUN;
Phase 5/future operations handoff nếu phù hợp.
```

## 9. Acceptance Revision 8

### Nếu production provider evidence được cung cấp

Chỉ kết luận:

```text
MCP Phase 4 / Revision 8: PASS local — release-ready
```

khi:

```text
retention policy/enforcement có runtime evidence;
backup provider/encryption/restore có evidence được ủy quyền;
release checklist hoàn tất;
security closure PASS;
Phase 3/Phase 4 regression PASS;
full cargo test --all-targets PASS;
git diff --check PASS.
```

### Nếu provider production nằm ngoài môi trường local

Có thể kết luận giới hạn:

```text
MCP Phase 4 / Revision 8: PASS local — isolated operational scope
```

chỉ khi:

```text
soft archive và audit integrity/export PASS;
isolated backup/restore/reconciliation PASS;
runbook nêu rõ owner/dependency production;
retention deletion được ghi DEFERRED;
production provider/encryption ghi NOT VERIFIED / NOT RUN;
không có test failure chưa giải quyết;
full cargo test --all-targets PASS;
git diff --check PASS.
```

Nếu acceptance của tổ chức bắt buộc production provider hoặc retention deletion mà chưa có, dùng:

```text
MCP Phase 4 / Revision 8: PARTIAL local
```

Remote exact-SHA CI ghi `NOT RUN` nếu chưa chạy. Working tree dirty/release commit unavailable phải ghi chính xác.

## 10. Handoff

Sau khi R8 đạt một trong các trạng thái PASS rõ phạm vi:

```text
handoff production backup/encryption/retention owner;
admin API lifecycle/versioning;
audit archive/restore operations;
metrics dashboard/alert routing;
disaster recovery drill cadence;
remote CI/release commit process.
```

Không mở thêm capability mới hoặc thay đổi agent data plane cho tới khi các dependency production được owner xác nhận.
