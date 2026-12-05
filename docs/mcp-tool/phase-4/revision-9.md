# ForgeRust MCP Tool — Phase 4 / Revision 9
## Hướng dẫn production handoff, external evidence và operational ownership

> Ngày: 2026-12-05
>
> Nguồn: `docs/mcp-tool/phase-4/revision-8-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION / DEPLOYMENT HANDOFF

## 1. Nghiệm thu Revision 8

R8 đã được nghiệm thu trong phạm vi local isolated:

```text
MCP Phase 4 / Revision 8: PASS local — isolated operational scope
```

Evidence local đã PASS:

```text
Admin API v1
startup/migration checks
audit integrity/export
bounded Admin-only soft archive
logical backup/restore isolated
reconciliation/readiness
rollback compatibility
degraded behavior
HTTP/stdio/security/shutdown suites
full regression: 226 passed, 0 failed, 2 ignored
git diff --check
```

R8 không claim production compliance. Các dependency ngoài local scope vẫn phải giữ nguyên:

```text
production backup provider: NOT VERIFIED / NOT RUN
encryption/key ownership/rotation: NOT VERIFIED / NOT RUN
immutable backup retention/legal hold: NOT VERIFIED / NOT RUN
physical retention deletion: DEFERRED / NOT IMPLEMENTED
remote exact-SHA CI: NOT RUN
release commit: NOT AVAILABLE
working tree: DIRTY
```

R9 không được thay đổi MCP transport, agent data-plane contract, digest format hoặc project isolation. R9 là kế hoạch handoff và verification tại deployment owner.

## 2. Mục tiêu Revision 9

R9 phải hoàn thành hoặc chuyển giao có kiểm soát:

1. Xác định owner và environment cho production backup/KMS/secret manager.
2. Chạy production-authorized backup/restore drill nếu credentials và environment được cấp.
3. Xác minh encryption, key ownership, rotation và access boundary.
4. Chốt immutable retention/legal hold policy hoặc ghi deferred chính thức.
5. Chạy remote exact-SHA CI và tạo release commit nếu được ủy quyền.
6. Kiểm tra deployment observability, alerts và incident response.
7. Tạo report R9 phân biệt local, staging và production evidence.

Nếu deployment credentials/provider chưa được cấp, R9 phải là handoff `BLOCKED` cho các mục production, không tạo provider giả.

## 3. Production handoff contract

Cập nhật `production-runbook.md` và `release-checklist.md` với owner cụ thể cho:

```text
application/runtime owner;
database owner;
backup provider owner;
KMS/secret-manager owner;
security/RBAC owner;
deployment/rollback owner;
CI/release owner;
incident-response owner;
retention/legal-hold owner.
```

Mỗi dependency phải có:

```text
required access/role;
configuration source;
preflight command/probe;
expected success/failure state;
rollback/incident contact;
secret handling rule;
PASS/NOT RUN/BLOCKED status.
```

Không ghi credential, token, private key, database URL hoặc secret-manager value vào tài liệu.

## 4. Production backup and restore drill

Chỉ chạy khi environment và authorization đã được xác nhận. Không thao tác trên production data nếu chưa có approval.

### 4.1 Backup evidence

Phải chứng minh:

```text
backup job/provider identity;
backup scope gồm MCP registry/policy/revision/audit/approval state;
encryption at rest;
KMS key ownership và rotation;
access policy chỉ cho operator role;
immutability/WORM hoặc equivalent retention;
backup success/failure alert;
backup metadata không chứa secret.
```

MCP endpoint vẫn giữ:

```text
GET /api/mcp/admin/backup -> metadata-only
```

Không trả dump hoặc credential qua MCP.

### 4.2 Restore evidence

Restore vào isolated target trước production cutover:

```text
verify backup identity/integrity;
restore schema/data;
verify migration version;
verify audit digest chain;
verify registry revision monotonicity;
reconcile ToolRegistry;
verify disabled/removed state không resurrect;
verify approval expiry/payload binding;
readyz chỉ PASS sau toàn bộ checks;
HTTP/stdio tools/list và admin audit verify PASS.
```

Test failure cases:

```text
wrong/incompatible backup;
corrupt backup;
missing audit table;
invalid KMS/decryption access;
future migration marker;
revision rollback;
```

Mọi failure phải fail closed/not ready và không lộ SQL, path, credential hay audit payload.

## 5. Retention, archive và legal hold

### 5.1 Current local contract

Giữ nguyên:

```text
soft archive: PASS runtime;
archive bounded và Admin-only;
integrity verify trước archive;
physical deletion: DEFERRED / NOT IMPLEMENTED;
append-only audit evidence không bị xóa.
```

Không gọi soft archive là physical retention enforcement.

### 5.2 Production policy decision

Deployment owner phải chọn:

```text
physical deletion triển khai theo approval/legal policy;
hoặc tiếp tục DEFERRED / NOT IMPLEMENTED.
```

Nếu triển khai deletion:

```text
minimum retention period;
legal/operational hold;
two-person approval;
pre-delete integrity verification;
bounded batch;
post-operation audit evidence;
restore/verification drill;
```

Nếu tiếp tục deferred, ghi rõ storage cost/retention owner và không expose deletion endpoint cho agent.

## 6. Deployment security verification

Production/staging smoke phải xác minh:

```text
TLS/trusted proxy identity đúng deployment boundary;
JWT issuer/audience/secret từ secret manager;
Admin API không expose public ngoài policy;
agent data plane không có control-plane mutation;
operator test channel disabled;
project/session isolation;
healthz/readyz probes;
graceful drain/shutdown;
metrics/alerts không chứa secret;
rate-limit failure fail-closed;
```

Không dùng test bypass hoặc fixture principal trong production evidence.

## 7. Remote CI và release evidence

Nếu được ủy quyền chạy CI:

```text
checkout exact commit;
run remote exact-SHA workflow;
record workflow/run identifier và result;
verify artifacts/checksums;
review ignored/blocked tests;
create release commit/tag theo repository policy.
```

Nếu chưa được ủy quyền hoặc CI unavailable:

```text
Remote exact-SHA CI: NOT RUN
Release commit: NOT AVAILABLE
```

Không tự commit, push, tag hoặc trigger remote CI trong R9 chỉ vì cần release evidence.

## 8. Validation và regression

Nếu R9 chỉ thay đổi docs/runbook, chạy các checks affected và xác nhận code tree không đổi. Nếu có code/config changes, chạy lại toàn bộ:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

Nếu có production-authorized deployment drill, lưu evidence redacted bên ngoài repository hoặc theo policy; không commit dump/log chứa secret.

Report phải tách:

```text
local isolated PASS;
staging PASS/NOT RUN;
production PASS/NOT RUN/BLOCKED;
backup provider status;
KMS/encryption status;
retention/legal hold status;
remote CI/release status;
passed/failed/ignored/blocked;
working tree/HEAD.
```

## 9. Report Revision 9

Tạo:

```text
docs/mcp-tool/phase-4/revision-9-rp.md
```

Report phải gồm:

```text
R8 isolated-scope confirmation;
owner/dependency handoff;
production backup/restore evidence;
encryption/KMS/access evidence;
retention/archive/legal-hold decision;
deployment security smoke;
remote exact-SHA CI và release evidence;
full regression nếu code/config thay đổi;
passed/failed/ignored/blocked/not-run;
secret-safe evidence boundary.
```

## 10. Acceptance Revision 9

### Nếu production evidence được cấp và PASS

```text
MCP Phase 4 / Revision 9: PASS local + production handoff verified
```

chỉ khi backup/restore, encryption/access, deployment security, retention decision và authorized release evidence đều được xác minh.

### Nếu production environment chưa được cấp

```text
MCP Phase 4 / Revision 9: PASS local — production handoff pending
```

chỉ khi:

```text
R8 local acceptance không regression;
owner/dependency checklist hoàn chỉnh;
production items ghi NOT RUN/BLOCKED trung thực;
không có code/test failure mới;
runbook secret-safe;
```

Nếu checklist/owner chưa hoàn chỉnh:

```text
MCP Phase 4 / Revision 9: PARTIAL local
```

Không nâng isolated local evidence thành production compliance. Remote exact-SHA CI ghi `NOT RUN` nếu chưa thực sự chạy.
