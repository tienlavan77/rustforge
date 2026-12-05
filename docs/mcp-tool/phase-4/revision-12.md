# ForgeRust MCP Tool — Phase 4 / Revision 12
## Hướng dẫn production evidence khi dependency được cấp và maintenance verification

> Ngày: 2026-12-05
>
> Nguồn: `docs/mcp-tool/phase-4/revision-11-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION / CONDITIONAL DEPLOYMENT VERIFICATION

## 1. Kết luận Revision 11

R11 đã đóng local implementation và handoff documentation:

```text
MCP Phase 4 / Revision 11: PASS local — handoff closed, production pending
```

R11 không thay đổi Rust production code, config hoặc migration. Các điểm đã xác nhận:

```text
contract/document consistency: PASS
maintenance mode/ownership: PASS local
agent data-plane isolation: PASS inherited
project/global isolation: PASS inherited
audit append-only/digest contract: PASS inherited
MCP backup metadata-only: PASS inherited
MariaDB fixed-window rate limit: PASS inherited
health/readiness/drain/operator channel: PASS inherited
```

Các dependency production vẫn chưa có evidence:

```text
authorized staging smoke: NOT RUN
production backup/KMS/restore: BLOCKED / NOT RUN
immutable retention/legal hold: NOT VERIFIED / NOT RUN
physical retention deletion: DEFERRED / NOT IMPLEMENTED
alert/incident deployment drill: NOT RUN
remote exact-SHA CI: NOT RUN
release commit/tag: NOT AVAILABLE
working tree: DIRTY
```

Không nâng local evidence thành production compliance.

## 2. Mục tiêu Revision 12

R12 là conditional verification revision. Chỉ thực hiện deployment actions khi owner cung cấp environment và authorization:

1. Xác nhận preflight owner/dependency matrix còn hợp lệ.
2. Chạy authorized staging smoke nếu staging được cấp.
3. Chạy production backup/KMS/restore drill nếu được phê duyệt.
4. Chốt retention/legal-hold policy; physical deletion vẫn deferred nếu chưa có approval.
5. Chạy alert/incident drills.
6. Chạy remote exact-SHA CI/release evidence chỉ khi được ủy quyền.
7. Nếu không có dependency mới, thực hiện documentation consistency/maintenance review, không lặp implementation local.
8. Tạo `docs/mcp-tool/phase-4/revision-12-rp.md`.

Không làm trong R12:

```text
không tự truy cập production;
không tự trigger backup/restore hoặc remote CI;
không commit/push/tag release nếu chưa được yêu cầu;
không tạo fake provider/KMS/legal hold;
không expose physical dump qua MCP;
không mở agent-facing control-plane mutation;
không thay đổi transport, digest format hoặc project isolation.
```

## 3. Preflight gate

Trước mỗi deployment action phải xác nhận:

```text
owner đã chỉ định;
environment/target đã chỉ định;
authorization/approval còn hiệu lực;
exact artifact/commit đã xác định;
rollback window đã xác định;
secret-manager access sẵn sàng;
restore target isolated;
incident contact và alert route đã xác định.
```

Nếu thiếu bất kỳ điều kiện nào, kết quả phải là:

```text
NOT RUN hoặc BLOCKED — <dependency cụ thể>
```

Không thay thế bằng local fixture.

## 4. Authorized staging smoke

Nếu staging được cấp, chạy theo thứ tự:

```text
verify exact artifact/commit;
verify migration version/checksum;
start production-like configuration;
GET /healthz -> liveness;
GET /readyz -> ready sau registry/policy/audit verification;
Admin v1 auth/list/read mutation;
MCP HTTP/stdio initialize/list/call;
SSE notification và project isolation;
soft archive/integrity verify/export;
rate-limit overflow và fail-closed behavior;
backup metadata/restore/reconciliation;
drain/shutdown;
restart và verify readiness.
```

Evidence phải được redacted và lưu ngoài repository nếu chứa provider/run metadata. Không ghi token, Authorization, database URL, KMS value, dump hoặc private key.

## 5. Production backup/KMS/restore

Chỉ chạy khi có explicit authorization. Phải xác minh:

```text
backup scope gồm mcp registry/policy/revision/approval/audit state;
encryption at rest;
KMS key owner, rotation và access audit;
backup immutability/retention;
restore target isolation;
audit digest verification sau restore;
registry revision monotonicity;
disabled/removed state không resurrect;
AppState reconciliation;
readyz chỉ PASS sau verification.
```

MCP endpoint vẫn giữ:

```text
GET /api/mcp/admin/v1/backup -> metadata-only
```

Nếu provider/KMS chưa có:

```text
production backup/KMS/restore: BLOCKED / NOT RUN
```

Nếu đã chạy, report chỉ ghi status/scope/run identifier redacted, không ghi credential hoặc dump.

## 6. Retention và legal hold

### 6.1 Giữ deferred

Nếu chưa có policy production:

```text
soft archive: PASS local;
physical deletion: DEFERRED / NOT IMPLEMENTED;
append-only audit evidence: retained;
retention/legal owner: assigned or BLOCKED;
production enforcement: NOT VERIFIED / NOT RUN.
```

### 6.2 Triển khai physical deletion

Chỉ được triển khai khi có policy và approval:

```text
minimum retention period;
legal/operational hold;
two-person approval;
pre-delete integrity verification;
bounded deletion batch;
post-operation audit evidence;
restore/verification drill;
incident rollback procedure.
```

Deletion không được đi qua agent data plane, không được rewrite digest chain và không được xóa evidence để che incident.

## 7. Alert và incident drills

Chạy hoặc ghi `NOT RUN` cho:

```text
backup failure;
restore/integrity failure;
registry/policy readiness loss;
audit write/integrity failure;
MariaDB rate-limit failure;
429 spike;
approval rejection/expiry spike;
SSE queue/in-flight saturation;
Admin auth denial spike;
server draining.
```

Alert chỉ được chứa bounded reason code, scope label không nhạy cảm, correlation ID và timestamp. Không gửi secret, SQL, path, skill content hoặc KMS material.

Incident procedure phải ghi:

```text
who declares incident;
who drains/pauses MCP;
who verifies audit integrity;
who restores isolated target;
who approves rollback;
who reopens readiness;
```

## 8. Remote CI và release evidence

Chỉ khi user/release owner ủy quyền:

```text
run exact-SHA workflow;
verify required checks and artifacts;
record redacted run identifier;
review ignored/blocked tests;
create release commit/tag theo repository policy.
```

Nếu chưa được ủy quyền:

```text
Remote exact-SHA CI: NOT RUN
Release commit/tag: NOT AVAILABLE
```

## 9. Validation

Nếu R12 chỉ cập nhật docs/checklist và không sửa code/config:

```bash
cargo fmt --check
cargo check --all-targets
git diff --check
git status --short
git rev-parse HEAD
```

Nếu có bất kỳ code/config/migration/runtime change nào:

```bash
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu production evidence không được cấp, không cần chạy lại full regression chỉ để biến inherited evidence thành fresh PASS; phải ghi rõ `inherited` và `not run`. Nếu code thay đổi, inherited evidence không còn đủ.

## 10. Report Revision 12

Tạo:

```text
docs/mcp-tool/phase-4/revision-12-rp.md
```

Report phải tách:

```text
R11 confirmation;
preflight gate result;
staging smoke result;
production backup/KMS/restore result;
retention/legal-hold decision;
alert/incident drill result;
maintenance/ownership status;
remote CI/release result;
fresh vs inherited validation;
passed/failed/ignored/blocked/not-run;
working tree/HEAD/release evidence.
```

Không đưa credential, token, dump, private key, KMS value hoặc raw production logs vào report.

## 11. Acceptance Revision 12

### Không có production authorization mới

Có thể kết luận:

```text
MCP Phase 4 / Revision 12: PASS local — maintenance/handoff pending production
```

chỉ khi:

```text
R11 contract/document consistency không regression;
owner/dependency matrix còn đầy đủ;
maintenance/incident process rõ;
production items ghi NOT RUN/BLOCKED chính xác;
không có code/test failure mới;
secret-safe boundary giữ nguyên.
```

### Có staging/production authorization

Chỉ kết luận:

```text
MCP Phase 4 / Revision 12: PASS local + deployment evidence verified
```

khi preflight, staging smoke, backup/KMS/restore, retention decision, alert drill và rollback evidence đều PASS trong phạm vi được ủy quyền.

Nếu còn thiếu owner matrix, local docs consistency hoặc có failure chưa giải quyết:

```text
MCP Phase 4 / Revision 12: PARTIAL local
```

Không claim production compliance chỉ từ local/inherited tests. Remote exact-SHA CI ghi `NOT RUN` nếu chưa thực sự chạy.

## 12. Handoff sau Revision 12

Sau R12, chỉ mở revision mới khi có trigger thực tế:

```text
production provider/KMS evidence;
retention/legal policy change;
security/audit incident;
migration/schema change;
admin API breaking/version change;
rate-limit/operations change;
authorized release/CI request.
```

Nếu không có trigger, giữ hệ thống ở maintenance mode và theo dõi dependency trong deployment system.
