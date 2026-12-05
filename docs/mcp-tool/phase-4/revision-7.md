# ForgeRust MCP Tool — Phase 4 / Revision 7
## Hướng dẫn production release hardening, audit operations và final acceptance

> Ngày: 2026-12-05
>
> Nguồn: `docs/mcp-tool/phase-4/revision-6-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION / RELEASE HARDENING

## 1. Nghiệm thu Revision 6

Revision 6 đã sửa lỗi MariaDB `DECIMAL` decode bằng `CAST(... AS UNSIGNED)` và hoàn tất runtime evidence:

```text
MCP Phase 4 / Revision 6: PASS local
```

Evidence đã PASS:

```text
digest insert và chained audit event
audit integrity tamper detection qua HTTP
audit export auth/bounds/redaction
backup metadata
isolated schema backup/restore/reconciliation
rollback compatibility fail-closed
approval/CLI parity/persistence/reconciliation
Phase 3 regression
Phase 4 targeted regression
full cargo test --all-targets
git diff --check
```

Giới hạn phải giữ nguyên trong report:

```text
backup endpoint: metadata-only
full physical backup: không trả qua MCP response path
rate limit: MariaDB fixed-window
external Redis/distributed limiter: NOT CLAIMED
working tree: DIRTY
release commit: NOT AVAILABLE
remote exact-SHA CI: NOT RUN
ignored tests: 2, có lý do môi trường/fixture
```

R7 không được sửa lại wire contract, digest semantics hoặc project isolation đã PASS nếu không có decision/revision riêng.

## 2. Mục tiêu Revision 7

R7 là release-hardening revision, tập trung vào:

1. Chốt production runbook cho MCP control plane.
2. Xác minh migration/startup/upgrade/rollback sequence trên environment isolated.
3. Bổ sung audit retention/export/integrity operational policy mà không làm mất append-only evidence.
4. Xác minh alert/metrics và degraded-mode response.
5. Kiểm tra backup/restore ownership, encryption và access boundary ở deployment layer.
6. Rerun full regression sau mọi thay đổi.
7. Tạo report release-readiness rõ ràng, tách local evidence với remote CI/release commit.

Không làm trong R7:

```text
không mở admin mutation cho agent;
không đổi MCP JSON-RPC/tool schema;
không đổi audit digest format;
không xóa audit history để giảm storage;
không claim physical backup nếu chỉ có metadata endpoint;
không claim external distributed rate-limit backend;
không thêm arbitrary filesystem/shell/network tools;
không commit/push/trigger remote CI nếu chưa được yêu cầu.
```

## 3. Production runbook

Tạo hoặc cập nhật runbook không chứa credential thật, database URL, JWT, private key hoặc skill content. Runbook phải ghi:

```text
required migrations và thứ tự apply;
minimum database privileges;
registry/policy/audit readiness dependencies;
admin API v1 routes và auth/RBAC;
approval workflow hai Admin identities;
MariaDB fixed-window rate-limit scope;
body/header/session/in-flight/request/idle bounds;
healthz/readyz probes;
graceful drain/shutdown;
operator test channel prohibition;
backup/restore responsibility;
audit integrity verification;
rollback/upgrade compatibility;
incident response và disable procedure.
```

Phân biệt rõ:

```text
MCP backup endpoint -> metadata-only;
database backup -> deployment/database operator responsibility;
audit export -> bounded Admin-only logical export;
audit verification -> read-only integrity check.
```

## 4. Migration và upgrade safety

### 4.1 Startup sequence

Production-like smoke phải chứng minh:

```text
validate configuration;
apply/verify migration version;
load persistent registry/policy/audit state;
verify audit integrity;
reconcile live ToolRegistry;
start HTTP/stdio traffic;
readyz PASS only after all required checks.
```

Migration failure, schema mismatch hoặc audit integrity failure phải:

```text
fail closed/not ready;
không nhận admin mutation;
không nhận MCP data-plane request yêu cầu registry chưa verified;
không trả SQL/path/credential;
trả reason code bounded.
```

### 4.2 Upgrade/rollback matrix

Test trên disposable schemas:

```text
current binary + current schema -> PASS;
new binary + migrated schema -> PASS;
new binary + old schema -> stable fail closed hoặc documented compatibility;
old binary + new schema -> stable refusal nếu incompatible;
future migration marker -> fail closed;
rollback sau drain -> không mất audit/revision evidence;
```

Không rollback bằng cách xóa migration rows hoặc sửa audit chain thủ công.

## 5. Audit operations

### 5.1 Retention

Định nghĩa policy bằng metadata/configuration:

```text
retention duration;
archive destination/owner;
legal/operational hold nếu có;
delete authority và approval;
verification trước archive;
restore/archive test;
```

Nếu chưa triển khai deletion/archival thật, ghi:

```text
retention deletion: DEFERRED / NOT IMPLEMENTED
```

Không gọi retention metadata là retention enforcement.

### 5.2 Export and verification

Audit export/verify phải giữ:

```text
Admin-only;
project/role scope;
bounded rows/bytes/time range;
deterministic ordering;
redaction;
read-only verifier;
export/verify action audit evidence;
```

Test regression cho:

```text
corrupt previous_digest/event_digest;
sequence gap;
unauthorized export/verify;
limit overflow;
verification failure không trả payload.
```

Không cho export raw database dump hoặc skill content qua MCP response.

## 6. Metrics, alerts và degraded mode

Giữ metric labels fixed/code-defined:

```text
mcp_registry_revision
mcp_registry_reconciliation_total{outcome}
mcp_audit_integrity_failures_total
mcp_admin_mutations_total{operation,outcome}
mcp_policy_denials_total{reason}
mcp_rate_limit_rejections_total{scope}
mcp_rate_limit_backend_errors_total
mcp_active_sessions
mcp_inflight_calls
```

Không dùng raw session ID, project path, query, skill slug/content, JWT hoặc Authorization làm label.

Runbook phải định nghĩa response cho:

```text
registry/policy load failure;
audit integrity failure;
audit write failure;
MariaDB rate-limit unavailable;
rate-limit 429 spike;
readiness not-ready;
SSE queue drop/in-flight saturation;
admin auth denial spike.
```

Behavior bắt buộc:

```text
audit integrity failure -> fail closed/not ready;
audit-required mutation khi audit unavailable -> reject;
rate-limit storage failure -> documented fail-closed policy;
metrics failure không làm request unbounded;
draining -> readyz 503 và request mới 503.
```

## 7. Backup, restore và access control

Deployment owner phải xác minh backup physical/logical theo policy ngoài MCP response path:

```text
backup credentials không nằm trong source/report;
backup encryption/key ownership được document;
backup access chỉ cho operator role;
restore target isolated;
audit integrity verify sau restore;
registry reconciliation sau restore;
revision/disabled/removed state không bị reset;
readyz chỉ PASS sau verification.
```

Nếu chỉ có isolated schema restore harness, report phải ghi đúng:

```text
isolated restore evidence: PASS
production backup provider: NOT VERIFIED/NOT RUN
```

Không nâng isolated restore thành chứng cứ production backup compliance.

## 8. Final integration and regression

Sau mọi R7 changes chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib modules::mcp --no-fail-fast -- --test-threads=1
cargo test --test mcp_admin_auth --test mcp_admin_tools --test mcp_policy --test mcp_audit --no-fail-fast -- --test-threads=1
cargo test --test mcp_audit_integrity --test mcp_audit_export --no-fail-fast -- --test-threads=1
cargo test --test mcp_persistence --test mcp_reconciliation --test mcp_operations --no-fail-fast -- --test-threads=1
cargo test --test mcp_disaster_recovery --test mcp_admin_versioning --no-fail-fast -- --test-threads=1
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
non-blocking warnings;
local isolated evidence vs production deployment evidence;
working tree/HEAD/release commit;
remote exact-SHA CI.
```

Không dùng R6 PASS cũ làm evidence mới nếu R7 thay đổi shared code. Nếu chỉ thay docs/runbook, vẫn chạy các smoke phù hợp và ghi rõ test scope.

## 9. Report Revision 7

Sau verification tạo:

```text
docs/mcp-tool/phase-4/revision-7-rp.md
```

Report phải gồm:

```text
R6 acceptance confirmation;
production runbook;
migration/startup/upgrade/rollback matrix;
audit retention status;
audit export/integrity runtime;
metrics/alerts/degraded behavior;
backup/restore ownership and scope;
security/operator channel status;
Phase 3 and Phase 4 regression;
full validation;
passed/failed/ignored/blocked/not-run;
working-tree/HEAD/release evidence;
remote exact-SHA CI hoặc NOT RUN.
```

## 10. Acceptance Revision 7

Chỉ kết luận:

```text
MCP Phase 4 / Revision 7: PASS local — operationally ready
```

khi đồng thời đạt:

```text
production runbook hoàn chỉnh và secret-safe;
migration/startup/upgrade/rollback behavior có runtime evidence;
audit integrity/export runtime PASS;
retention enforcement được phân biệt với metadata/deferred;
metrics/alerts/degraded mode có contract và test;
backup/restore scope được ghi chính xác và integrity verify sau restore;
operator/admin/data-plane separation giữ nguyên;
Phase 3 HTTP/stdio regression PASS;
Phase 4 regression PASS;
full cargo test --all-targets PASS;
git diff --check PASS.
```

Nếu thiếu production backup provider evidence, retention enforcement hoặc rollback smoke, dùng:

```text
MCP Phase 4 / Revision 7: PARTIAL local
```

Không claim remote CI, release commit hoặc production deployment nếu chưa thực sự có evidence. Remote exact-SHA CI ghi `NOT RUN` nếu chưa chạy.
