# ForgeRust MCP Tool — Phase 4 / Revision 11
## Hướng dẫn đóng handoff boundary và nghiệm thu maintenance mode

> Ngày: 2026-12-05
>
> Nguồn: `docs/mcp-tool/phase-4/revision-10-rp.md`.
>
> Trạng thái: READY FOR FINAL HANDOFF VERIFICATION

## 1. Kết luận Revision 10

R10 đã hoàn tất deployment-owner documentation mà không thay đổi Rust production code hoặc MCP contract:

```text
MCP Phase 4 / Revision 10: PASS local — production handoff pending
```

Local evidence đã có:

```text
MCP/API/HTTP/stdio/security tests
isolated logical dump/restore/reconciliation
audit integrity/export/soft archive
alert/degraded/drain contracts
migration/readiness/startup/shutdown documentation
owner/dependency matrix
full regression inherited from R8: 226 passed, 0 failed, 2 ignored
git diff --check
```

Production evidence còn chờ:

```text
authorized staging smoke: NOT RUN
production backup/KMS/restore: BLOCKED / NOT RUN
immutable retention/legal hold: NOT VERIFIED / NOT RUN
physical retention deletion: DEFERRED / NOT IMPLEMENTED
remote exact-SHA CI: NOT RUN
release commit/tag: NOT AVAILABLE
```

Không được gọi local evidence là production compliance.

## 2. Mục tiêu Revision 11

R11 là revision xác nhận cuối cùng cho implementation local và chuyển hệ thống sang maintenance/handoff mode:

1. Kiểm tra tính nhất quán của runbook, checklist và report với code/contract hiện tại.
2. Xác nhận local regression không bị claim lại như production evidence.
3. Nếu deployment owner cung cấp environment/authorization, chạy staging smoke và production preflight theo checklist.
4. Nếu chưa cung cấp, ghi rõ các mục `NOT RUN/BLOCKED` và đóng handoff mà không giả lập evidence.
5. Chốt maintenance cadence, ownership và điều kiện mở revision mới.
6. Tạo `docs/mcp-tool/phase-4/revision-11-rp.md`.

R11 không làm:

```text
không thay đổi MCP transport hoặc agent data-plane contract;
không thêm capability/tool mới;
không triển khai physical deletion khi chưa có legal/retention approval;
không tạo backup/KMS/provider giả;
không tự trigger production action;
không commit/push/tag/trigger remote CI nếu chưa được yêu cầu.
```

## 3. Contract consistency review

Đối chiếu các file sau với implementation và report:

```text
docs/mcp-tool/plan.md
docs/mcp-tool/phase-4/production-runbook.md
docs/mcp-tool/phase-4/release-checklist.md
docs/mcp-tool/phase-4/revision-8-rp.md
docs/mcp-tool/phase-4/revision-9-rp.md
docs/mcp-tool/phase-4/revision-10-rp.md
```

Phải xác nhận không mâu thuẫn về:

```text
Admin v1 routes và authentication;
agent không có control-plane mutation;
project/global isolation;
audit digest/verify/export/archive;
MCP backup metadata-only;
soft archive vs physical deletion;
MariaDB fixed-window limiter;
healthz/readyz/draining;
operator test channel;
working tree/release/remote CI status.
```

Nếu documentation gọi một mục `PASS production` trong khi report ghi `NOT RUN/BLOCKED`, sửa tài liệu về trạng thái trung thực. Không sửa code chỉ để khớp report.

## 4. Local maintenance verification

Nếu R11 không thay đổi production code/config, chạy tối thiểu:

```bash
cargo fmt --check
cargo check --all-targets
git diff --check
git status --short
git rev-parse HEAD
```

Nếu có bất kỳ code/config/migration change nào, phải chạy lại:

```bash
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu thay đổi audit, auth, HTTP, migration, policy hoặc runtime state, chạy lại toàn bộ target bị ảnh hưởng và không dùng evidence cũ làm PASS mới.

Report phải ghi rõ:

```text
validation fresh hay inherited;
commands thực sự chạy;
passed/failed/ignored/blocked;
working tree/HEAD;
remote exact-SHA CI;
release commit/tag.
```

## 5. Authorized staging smoke

Chỉ chạy khi deployment owner cung cấp environment và authorization. Không tự suy đoán staging từ local.

Thứ tự bắt buộc:

```text
verify exact artifact/commit;
verify migration checksum/version;
start production-like config;
healthz liveness;
readyz sau registry/policy/audit verification;
Admin v1 auth/list/read mutation;
MCP HTTP/stdio initialize/list/call;
SSE notification và project isolation;
soft archive/integrity/export;
rate-limit 429/fail-closed;
backup provider metadata và restore;
reconcile/readiness;
drain/shutdown;
restart/re-verify.
```

Evidence staging phải redacted và tách khỏi repository. Không ghi token, Authorization, database URL, KMS value, dump hoặc private key.

Nếu environment không có:

```text
Authorized staging smoke: NOT RUN
```

## 6. Production handoff checklist

Deployment owner phải xác nhận bên ngoài repository:

```text
backup provider identity/scope;
KMS key ownership/rotation/access audit;
immutable retention/legal hold;
trusted proxy/TLS boundary;
alert routing và incident response;
rollback approval/drain window;
exact artifact/commit;
restore run ID và integrity verification;
```

Mỗi mục cần owner, status và evidence ID. Chỉ lưu identifier redacted; không lưu secret/value trong report.

Physical retention deletion tiếp tục:

```text
DEFERRED / NOT IMPLEMENTED
```

cho tới khi có legal/operational policy, two-person approval, pre-delete verification và restore evidence.

## 7. Maintenance mode và incident ownership

Sau khi local scope được đóng, maintenance process phải quy định:

```text
security patch -> revision riêng + affected regression;
migration/schema change -> isolated restore test trước traffic;
audit integrity failure -> fail closed và incident;
backup/restore change -> deployment-owner evidence;
rate-limit policy change -> abuse/overflow regression;
admin API breaking change -> versioned revision;
production incident -> không sửa audit history để che dấu sự kiện.
```

Không mở Phase 4 capability mới chỉ để xử lý production dependency chưa được cấp. Handoff dependency cho đúng owner trong deployment system.

## 8. Security closure

Kiểm tra lần cuối các output:

```text
Admin API;
audit verify/export/archive;
backup metadata;
metrics/alerts;
health/readiness errors;
startup/migration failures;
rollback/recovery diagnostics.
```

Không được lộ:

```text
Authorization/JWT/token;
DB URL/password/private key/KMS value;
raw SQL;
absolute path;
skill content/reference body;
FileService/internal handles;
unbounded request data.
```

Production operator channel phải tiếp tục disabled khi `APP_ENV=production`; agent data plane không có admin mutation/verify/export/archive route.

## 9. Report Revision 11

Tạo:

```text
docs/mcp-tool/phase-4/revision-11-rp.md
```

Report phải tách rõ:

```text
R10 confirmation;
contract/document consistency review;
fresh local validation vs inherited evidence;
authorized staging result;
production backup/KMS/restore result;
retention/legal-hold result;
alert/incident ownership;
maintenance mode/handoff status;
passed/failed/ignored/blocked/not-run;
working tree/HEAD/release evidence;
remote exact-SHA CI.
```

## 10. Acceptance Revision 11

### Chưa có deployment authorization

Có thể kết luận:

```text
MCP Phase 4 / Revision 11: PASS local — handoff closed, production pending
```

chỉ khi:

```text
runbook/checklist/report nhất quán;
owner/dependency matrix hoàn chỉnh;
local checks sau R10 PASS;
không có code/test failure chưa giải quyết;
production items ghi NOT RUN/BLOCKED chính xác;
maintenance/incident ownership rõ;
secret-safe boundary giữ nguyên.
```

### Có staging/production authorization

Chỉ kết luận:

```text
MCP Phase 4 / Revision 11: PASS local + deployment handoff verified
```

khi staging smoke, backup/KMS/restore, retention decision, alert drill và rollback evidence đều PASS trong phạm vi được ủy quyền.

Nếu documentation, owner matrix hoặc local validation còn thiếu:

```text
MCP Phase 4 / Revision 11: PARTIAL local
```

Không claim production compliance chỉ từ local tests. Remote exact-SHA CI ghi `NOT RUN` nếu chưa thực sự chạy.

## 11. Handoff sau Revision 11

Sau R11, chỉ mở revision mới khi có một trong các trigger:

```text
production provider/KMS evidence được cấp;
retention/legal policy thay đổi;
admin API version mới;
security incident hoặc audit integrity incident;
migration/schema change;
rate-limit/operations change;
remote release process được ủy quyền.
```

Nếu không có trigger, giữ implementation ở maintenance mode và theo dõi các owner/dependency trong deployment system.
