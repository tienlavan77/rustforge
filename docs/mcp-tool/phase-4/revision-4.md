# ForgeRust MCP Tool — Phase 4 / Revision 4
## Hướng dẫn production operations: API versioning, audit integrity, observability và disaster recovery

> Ngày: 2026-12-05
>
> Nguồn: `docs/mcp-tool/phase-4/revision-3-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Nghiệm thu Revision 3

Revision 3 đã chạy full regression sau toàn bộ thay đổi persistent MCP state và được nghiệm thu:

```text
MCP Phase 4 / Revision 3: PASS local
```

Evidence đã PASS:

```text
migration/isolation/re-run
persistent mutation/revision/idempotency
rollback/audit ordering
restart/reconciliation
approval identity/expiry/replay
HTTP/CLI parity
metrics bounded/secret-safe
shared MariaDB fixed-window rate limits
Phase 3 HTTP/stdio regression
Phase 4 regression
full cargo test --all-targets
git diff --check
```

Các giới hạn phải giữ trung thực:

```text
working tree: DIRTY
release commit: NOT AVAILABLE
remote exact-SHA CI: NOT RUN
ignored: 2 environment/fixture-specific tests
external Redis/distributed rate-limit platform: NOT CLAIMED
```

R4 không được quay lại sửa semantics đã PASS nếu không có regression evidence. Đây là revision hardening operations tiếp theo, không phải lý do để hạ R3.

## 2. Mục tiêu Revision 4

Bắt buộc triển khai hoặc xác minh:

1. Versioning và backward-compatibility policy cho admin API.
2. Audit retention, export, integrity verification và access control.
3. Metrics/alerting contract và operational dashboard evidence.
4. Backup/restore và disaster-recovery runbook cho MCP control-plane state.
5. MariaDB rate-limit failure/degraded-mode policy.
6. Production deployment/rollback/upgrade smoke.
7. Full regression sau mọi thay đổi.

Không làm trong R4:

```text
không đổi MCP agent JSON-RPC/tool schema đã freeze;
không mở agent-facing admin mutation;
không thay project/global isolation;
không thêm arbitrary shell/filesystem/network capability;
không claim external distributed limiter nếu chưa triển khai và test;
không xóa hoặc rewrite audit history;
không commit/push/trigger remote CI nếu chưa được yêu cầu.
```

## 3. Admin API versioning

Chọn một strategy duy nhất và ghi trong runbook. Khuyến nghị giữ v1 tương thích:

```text
/api/mcp/admin/v1/...
```

Nếu routes hiện tại không có version prefix, phải document compatibility alias và deprecation timeline; không âm thầm đổi route.

Versioning phải bao phủ:

```text
request/response schema;
error codes/status mapping;
expected_revision/idempotency behavior;
approval workflow;
audit query filters/pagination;
metrics names/labels nếu client/operator phụ thuộc.
```

Bắt buộc:

```text
unknown/unsupported API version -> stable 404/426/typed error;
old v1 client không bị đổi nghĩa response trong minor change;
breaking change phải mở version mới;
admin mutation không được retry mù khi response không rõ commit state;
idempotency semantics giữ nguyên trong cùng version.
```

Test HTTP thật:

```text
v1 list/register/enable/audit;
malformed version/route;
unsupported media type;
unknown field/strict schema;
old client response compatibility;
correlation ID và redaction.
```

## 4. Audit retention và integrity

### 4.1 Retention policy

Định nghĩa rõ:

```text
retention duration/configuration;
who may query/export;
maximum page/export size;
archival/deletion policy;
legal/operational hold nếu có;
behavior khi audit storage đầy hoặc unavailable.
```

Audit không được xóa tùy ý qua admin data plane. Nếu retention deletion cần thiết, phải là control-plane operation riêng, approval-protected và tự audit metadata của operation mà không xóa bằng chứng ngoài policy.

### 4.2 Integrity evidence

Mỗi audit event phải có identity/order/integrity strategy phù hợp, ví dụ:

```text
monotonic event sequence per store;
previous-event hash hoặc batch digest;
immutable insert-only permissions;
verification command/API read-only;
```

Không tự nhận tamper-proof chỉ vì bảng có `INSERT`. Test phải sửa/corrupt fixture trên database disposable và chứng minh verifier phát hiện:

```text
missing event;
changed action/outcome/resource;
sequence gap;
wrong digest/previous hash;
duplicate event ID.
```

Verifier không được trả audit payload chứa secret hoặc skill content.

### 4.3 Export

Export phải:

```text
authenticated admin-only;
project/role scope enforced;
bounded by time/page/byte limits;
deterministic ordering;
redacted by default;
streaming/batching không dùng unbounded memory;
được audit như read/export action;
```

Không cho export raw Authorization, JWT, DB URL, SQL, absolute path, skill body hoặc internal handle.

## 5. Observability và alerting

### 5.1 Metrics contract

Giữ labels bounded, code-defined:

```text
mcp_admin_mutations_total{operation,outcome}
mcp_registry_revision
mcp_registry_reconciliation_total{outcome}
mcp_audit_events_total{action,outcome}
mcp_audit_integrity_failures_total
mcp_policy_denials_total{reason}
mcp_rate_limit_rejections_total{scope}
mcp_rate_limit_backend_errors_total
mcp_active_sessions
mcp_inflight_calls
```

Không thêm raw user input, session ID, project path, skill content, query hoặc JWT vào labels.

### 5.2 Alert conditions

Document threshold/response cho tối thiểu:

```text
registry revision không tiến triển;
readiness chuyển not-ready;
reconciliation failure;
audit write failure/integrity failure;
rate-limit backend unavailable;
429 spike;
approval rejection/expiry spike;
SSE queue drop hoặc in-flight saturation;
admin auth denial spike.
```

Alert payload chỉ chứa reason code, bounded identifiers và correlation ID. Không gửi secret vào log/alerting backend.

### 5.3 Health/readiness degraded modes

Mỗi dependency phải có behavior rõ:

```text
registry/policy unavailable -> not ready/fail closed;
audit write unavailable -> reject protected mutation nếu audit bắt buộc;
rate-limit storage unavailable -> fail closed cho protected scope hoặc policy đã document;
metrics unavailable -> không làm lộ data, không làm MCP request unbounded;
server draining -> readiness 503 và request mới bị từ chối.
```

Không chuyển degraded failure thành HTTP 200 với body thành công giả.

## 6. Backup, restore và disaster recovery

### 6.1 Backup scope

Runbook phải chỉ rõ backup các thành phần cần thiết:

```text
mcp_tools;
mcp_tool_capabilities;
mcp_tool_policies;
mcp_registry_head/revisions;
mcp_approval_requests theo retention;
mcp_audit_events;
mcp rate-limit state nếu cần continuity;
application migration/version metadata.
```

Backup phải bảo vệ credential/secret. Không commit dump chứa password, JWT, Authorization hoặc skill content.

### 6.2 Restore procedure

Test trên database disposable hoặc isolated restore target:

```text
restore backup;
verify migration/schema version;
verify audit integrity;
rebuild/reconcile live registry;
verify revision không rollback ngoài policy;
verify disabled/removed state không resurrect;
verify approval chưa hết hạn không bị dùng sai;
readyz chỉ PASS sau verification;
```

Nếu restore làm registry revision lùi, phải có policy rõ: fail closed, require operator acknowledgement hoặc tạo monotonic recovery revision. Không âm thầm accept stale control-plane state.

### 6.3 Failure injection

Tối thiểu test:

```text
backup thiếu bảng/cột bắt buộc;
audit digest corrupt;
registry head mismatch;
policy row malformed;
handler mapping không tồn tại;
restore giữa mutation chưa commit;
rate-limit state unavailable;
```

Mỗi failure phải cho stable not-ready/error và không expose SQL/path/credential.

## 7. Deployment và rollback smoke

Chạy production-like local smoke không dùng credential thật:

```text
apply migrations;
start server với config hợp lệ;
readyz PASS;
admin v1 authenticated mutation PASS;
agent MCP tools/list/tools/call PASS;
trigger drain/shutdown;
backup/restore isolated control-plane state;
restart và reconcile;
readyz PASS sau recovery.
```

Rollback phải kiểm tra:

```text
binary cũ không đọc schema mới nếu chưa tương thích -> rollout bị chặn;
migration backward compatibility được document;
traffic drain trước rollback;
no partial admin mutation;
audit ghi rollback/recovery event;
operator test channel vẫn disabled trong production;
```

Không chạy rollback destructive trên production data trong validation local.

## 8. Test targets

Tạo hoặc mở rộng các target tương đương:

```text
tests/mcp_admin_versioning.rs
tests/mcp_audit_integrity.rs
tests/mcp_audit_export.rs
tests/mcp_operations.rs
tests/mcp_disaster_recovery.rs
```

Coverage tối thiểu:

```text
admin API v1 compatibility;
unsupported version/media type;
audit pagination/export/redaction;
audit integrity tamper detection;
retention authorization/approval;
metrics bounded labels;
alert/degraded readiness behavior;
backup/restore/reconciliation;
revision monotonicity after recovery;
rate-limit backend failure policy;
production-like migration/startup/rollback smoke;
Phase 3 HTTP/stdio regression.
```

Unit test không đủ cho acceptance. API/versioning, audit export, restore và readiness phải có runtime boundary evidence.

## 9. Validation bắt buộc

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib modules::mcp --no-fail-fast -- --test-threads=1
cargo test --test mcp_admin_auth --test mcp_admin_tools --test mcp_policy --no-fail-fast -- --test-threads=1
cargo test --test mcp_audit --test mcp_audit_integrity --test mcp_audit_export --no-fail-fast -- --test-threads=1
cargo test --test mcp_persistence --test mcp_reconciliation --test mcp_operations --no-fail-fast -- --test-threads=1
cargo test --test mcp_disaster_recovery --test mcp_admin_versioning --no-fail-fast -- --test-threads=1
cargo test --test mcp_http --test mcp_http_auth --test mcp_http_isolation --test mcp_http_notifications --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_compat --test mcp_http_shutdown --test mcp_http_security --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

Report phải tách:

```text
passed;
failed;
ignored + reason;
blocked + dependency;
warnings;
backup/restore fixture;
working tree/HEAD/release commit;
remote exact-SHA CI.
```

## 10. Report Revision 4

Sau implementation/verification tạo:

```text
docs/mcp-tool/phase-4/revision-4-rp.md
```

Báo cáo phải ghi:

```text
R3 acceptance result;
admin API version contract;
audit retention/export/integrity;
metrics/alerting/degraded modes;
backup/restore/DR evidence;
rate-limit failure behavior;
production-like deployment/rollback smoke;
Phase 3 regression;
full validation;
passed/failed/ignored/blocked;
working tree/HEAD/release evidence;
remote exact-SHA CI hoặc NOT RUN.
```

## 11. Acceptance Revision 4

Chỉ kết luận:

```text
MCP Phase 4 / Revision 4: PASS local
```

khi có evidence runtime mới cho:

```text
admin API versioning/compatibility;
audit bounded export và integrity verification;
retention/access/approval policy;
metrics/alerts không lộ secret;
degraded dependencies fail closed đúng contract;
backup/restore/reconciliation giữ state an toàn;
rate-limit backend failure behavior;
production-like startup/shutdown/rollback smoke;
Phase 3 HTTP/stdio regression PASS;
full cargo test --all-targets PASS;
git diff --check PASS.
```

Nếu R4 chỉ có documentation hoặc unit tests, dùng:

```text
MCP Phase 4 / Revision 4: PARTIAL local
```

Không claim external distributed rate-limit platform nếu implementation vẫn là MariaDB fixed-window. Remote exact-SHA CI ghi `NOT RUN` nếu chưa chạy.
