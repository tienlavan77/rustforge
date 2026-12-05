# ForgeRust MCP Tool — Phase 4 / Revision 10
## Hướng dẫn đóng production handoff và xác nhận operational ownership

> Ngày: 2026-12-05
>
> Nguồn: `docs/mcp-tool/phase-4/revision-9-rp.md`, `production-runbook.md` và `release-checklist.md`.
>
> Trạng thái: READY FOR DEPLOYMENT-OWNER VERIFICATION

## 1. Kết luận Revision 9

Revision 9 đã hoàn tất phần handoff documentation và giữ đúng evidence boundary:

```text
MCP Phase 4 / Revision 9: PASS local — production handoff pending
```

Local evidence đã PASS:

```text
MCP/API/HTTP/stdio tests
isolated logical dump/restore/reconciliation
audit integrity/export/soft archive
migration/startup/readiness/drain behavior
Admin v1 auth/RBAC/two-person approval
metrics/degraded behavior
full regression inherited from R8: 226 passed, 0 failed, 2 ignored
git diff --check
```

Production evidence chưa có:

```text
production backup provider: NOT VERIFIED / NOT RUN
KMS/encryption/key rotation: NOT VERIFIED / NOT RUN
immutable retention/legal hold: NOT VERIFIED / NOT RUN
staging deployment smoke: NOT RUN
production deployment smoke: BLOCKED
remote exact-SHA CI: NOT RUN
release commit/tag: NOT AVAILABLE
```

R10 không được gọi local evidence là production compliance và không được tạo provider/KMS/legal-hold giả.

## 2. Mục tiêu Revision 10

R10 là revision quyết định handoff:

1. Xác nhận mọi owner/dependency trong runbook có owner thật và status cập nhật.
2. Chạy deployment-owner preflight khi environment được cấp.
3. Chạy authorized staging/production-like backup, restore, KMS và alert drills.
4. Chốt retention/legal-hold decision.
5. Xác nhận remote exact-SHA CI/release evidence nếu được ủy quyền.
6. Nếu dependency vẫn chưa được cấp, đóng revision với trạng thái `PASS local — production handoff pending`, không tiếp tục lặp implementation local.

Không làm trong R10:

```text
không thay đổi MCP transport hoặc agent data-plane contract;
không thêm capability mới;
không mở physical deletion khi legal/retention owner chưa phê duyệt;
không commit/push/tag/trigger CI nếu chưa được yêu cầu;
không lưu provider run ID, KMS metadata nhạy cảm hoặc credential trong repository;
không dùng fixture local để claim production evidence.
```

## 3. Deployment-owner preflight

Trước mọi production action, deployment owner phải hoàn thành bảng sau trong hệ thống deployment, không nhất thiết commit vào repository:

```text
backup provider identity và restore target;
KMS/secret-manager identity, key ownership và rotation evidence;
immutable retention/WORM/legal-hold policy;
trusted proxy/TLS boundary;
alert routing và incident contact;
exact binary commit/artifact;
rollback approval và drain window;
```

Mỗi mục phải có:

```text
owner;
role/access đã cấp;
preflight probe;
expected result;
run/evidence ID;
expiry hoặc review date;
status PASS/NOT RUN/BLOCKED.
```

Không ghi secret value, database URL, JWT, private key hoặc dump vào report/repository.

## 4. Authorized staging smoke

Nếu staging environment được cấp, chạy theo thứ tự:

```text
verify exact artifact/commit;
verify migration checksum/version;
start với production-like configuration;
GET /healthz -> liveness;
GET /readyz -> ready sau registry/policy/audit verification;
Admin v1 auth/list/read mutation;
MCP HTTP/stdio initialize/list/call;
SSE notification và project isolation;
soft archive/integrity verify/export;
rate-limit 429/fail-closed drill;
backup provider metadata và logical/physical restore;
restore reconciliation và readiness;
drain/shutdown;
restart và re-verify.
```

Staging smoke phải dùng credentials do secret manager cấp. Không in token/header/password vào log hoặc report.

## 5. Production backup/KMS verification

Chỉ chạy sau khi có approval và owner chịu trách nhiệm.

Phải xác minh:

```text
backup scope bao gồm registry, policy, revision, approval và audit state;
backup encryption at rest;
KMS key ownership/rotation/access audit;
restore target isolation;
backup immutability/retention;
restore audit chain integrity;
revision monotonicity;
disabled/removed state không resurrect;
readyz chỉ PASS sau reconciliation;
```

MCP backup endpoint vẫn là:

```text
metadata-only
```

Không trả physical dump qua MCP. Production provider evidence chỉ được ghi bằng run ID/status redacted, không ghi secret hoặc raw dump.

Nếu provider/KMS chưa được cấp:

```text
production backup/KMS evidence: BLOCKED / NOT RUN
```

Giữ nguyên local acceptance, không sửa code để giả lập dependency.

## 6. Retention và legal hold decision

### Nếu triển khai physical deletion

Bắt buộc có:

```text
legal/operational retention period;
hold prevents archive/delete;
two-person approval;
pre-delete chain verification;
bounded batch;
post-operation audit evidence;
restore test;
operator rollback/incident procedure.
```

Physical deletion không được làm hỏng digest chain hoặc biến audit verification thành PASS giả. Không expose deletion qua agent data plane.

### Nếu tiếp tục deferred

Ghi rõ:

```text
soft archive: PASS runtime;
physical deletion: DEFERRED / NOT IMPLEMENTED;
append-only evidence retained;
storage lifecycle owner assigned;
legal hold owner assigned;
production retention enforcement: NOT VERIFIED / NOT RUN.
```

## 7. Alerting và incident drill

Chạy hoặc ghi `NOT RUN` cho các drill:

```text
backup failure;
restore/integrity failure;
readiness loss;
registry revision stall;
MariaDB rate-limit failure;
429 spike;
approval rejection/expiry spike;
SSE queue/in-flight saturation;
Admin auth denial spike;
server draining.
```

Alert phải chỉ chứa:

```text
bounded reason code;
non-sensitive service/scope label;
correlation ID;
time/status;
```

Không gửi Authorization/JWT, DB URL, SQL, path, skill content hoặc KMS secret vào alerting backend.

## 8. Remote CI và release artifact

Nếu người dùng/release owner ủy quyền:

```text
run exact-SHA CI;
verify all required checks;
record workflow/run ID ngoài repository hoặc metadata redacted;
verify artifact checksum;
review ignored/blocked test reasons;
create release commit/tag theo repository policy.
```

Nếu không có ủy quyền:

```text
Remote exact-SHA CI: NOT RUN
Release commit/tag: NOT AVAILABLE
```

Không tự thực hiện outward-facing release action.

## 9. Code and regression validation

R10 chỉ thay đổi docs/checklist nếu deployment dependencies chưa có. Khi đó kiểm tra:

```bash
cargo fmt --check
cargo check --all-targets
git diff --check
git status --short
git rev-parse HEAD
```

Nếu có code/config change, bắt buộc chạy lại:

```bash
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu có thay đổi audit, migration, auth, HTTP hoặc runtime state, phải chạy lại các target bị ảnh hưởng và không dùng evidence cũ làm PASS mới.

## 10. Report Revision 10

Tạo:

```text
docs/mcp-tool/phase-4/revision-10-rp.md
```

Report phải tách rõ:

```text
R9 local handoff confirmation;
owners/dependencies assigned;
staging smoke result;
production backup/KMS result;
retention/legal-hold decision;
restore/reconciliation result;
alert/incident drill result;
remote exact-SHA CI/release result;
code/regression validation;
passed/failed/ignored/blocked/not-run;
working tree/HEAD/release evidence.
```

Không đưa run ID nhạy cảm, token, credential, dump hoặc private key vào report.

## 11. Acceptance Revision 10

### Có production/staging evidence đầy đủ

```text
MCP Phase 4 / Revision 10: PASS local + production handoff verified
```

chỉ khi:

```text
owner/preflight complete;
staging/production-like smoke PASS;
backup/KMS/restore evidence PASS;
retention/legal-hold decision PASS hoặc deferred được owner chấp thuận;
alert/incident drill PASS;
full affected regression PASS;
release evidence được ủy quyền và xác minh.
```

### Chưa có production environment hoặc authorization

Có thể kết luận:

```text
MCP Phase 4 / Revision 10: PASS local — production handoff pending
```

chỉ khi:

```text
R9 local behavior không regression;
runbook/checklist có owner/dependency đầy đủ;
mọi production item ghi NOT RUN/BLOCKED chính xác;
không còn code/test failure chưa giải quyết;
secret-safe evidence boundary giữ nguyên.
```

Nếu owner/dependency checklist còn thiếu hoặc docs không nhất quán:

```text
MCP Phase 4 / Revision 10: PARTIAL local
```

Không claim production compliance khi provider/KMS/legal hold/deployment smoke chưa được xác minh. Remote exact-SHA CI ghi `NOT RUN` nếu chưa thực sự chạy.
