# ForgeRust MCP Tool — Phase 4 / Revision 2
## Hướng dẫn sửa persistent projection/mutation, hoàn tất admin parity và operational evidence

> Ngày: 2026-12-05
>
> Nguồn: `docs/mcp-tool/phase-4/revision-1-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Kết luận Revision 1

Revision 1 đã có foundation quan trọng:

```text
persistent schema/migrations                 PASS compile + migration presence
control-plane/data-plane separation          PASS
admin authentication/RBAC                    PASS
capability deny-by-default                   PASS
audit redaction/query bounds                 PASS
```

Nhưng Phase 4 chưa được nghiệm thu vì runtime mutation boundary vẫn bị chặn:

```text
mcp_admin_tools::admin_mutation_is_persistent_and_revision_guarded
-> 503 registry_unavailable khi persistent registry rows còn empty
```

Kết luận bắt buộc hiện tại:

```text
MCP Phase 4 / Revision 1: PARTIAL local
```

R2 phải sửa nguyên nhân transaction/projection trước khi mở rộng feature. Không được bypass readiness, pre-seed fixture âm thầm, bỏ test hoặc đổi `registry_unavailable` thành PASS giả.

## 2. Mục tiêu Revision 2

Thứ tự triển khai bắt buộc:

1. Sửa persistent projection/mutation transaction để admin mutation runtime hoạt động trên database sạch.
2. Bảo đảm mutation đầu tiên tạo registry head/revision hợp lệ và cập nhật live projection.
3. Thêm optimistic concurrency và idempotency runtime evidence.
4. Hoàn thiện restart/reconciliation.
5. Dùng chung mutation service cho Admin HTTP và CLI.
6. Giữ destructive operations deny-by-default khi chưa có approval identity thật.
7. Bổ sung metrics/rate-limit evidence trong phạm vi bounded local implementation.
8. Chạy lại Phase 3 regression và full all-targets sau shared persistence changes.

Không làm trong R2:

```text
không mở agent registry mutation;
không giả lập two-person approval bằng boolean/request field;
không đổi project/global isolation;
không đổi MCP HTTP/stdio wire contract;
không thêm arbitrary filesystem/shell/network tool;
không triển khai distributed backend nếu chưa có contract và fixture;
không dùng mock nội bộ thay cho MariaDB runtime boundary.
```

## 3. Sửa lỗi persistent projection/mutation

### 3.1 Reproduce trên database sạch

Tạo test fixture database/schema riêng và ghi rõ lifecycle:

```text
apply migrations;
verify mcp_registry_head initial state;
verify persistent tool rows empty hoặc bootstrap rows hợp lệ;
start production router/state;
authenticate admin;
POST register tool;
đọc response, registry revision và audit;
GET admin tools;
GET tools/list qua agent data plane;
```

Test phải chạy qua HTTP production boundary, không gọi trực tiếp repository/service để kết luận mutation PASS.

Trước khi sửa, ghi nguyên nhân cụ thể nếu có:

```text
registry head không được bootstrap;
projection loader coi empty registry là unavailable;
transaction dùng connection/pool khác state;
transaction commit sau khi projection/readiness check;
foreign key hoặc handler mapping reject bootstrap;
registry revision query trả NULL/row missing;
MariaDB isolation/locking làm mutation không thấy row vừa tạo;
```

Không nuốt lỗi SQL. Chuyển lỗi nội bộ thành typed error chỉ ở boundary, còn log nội bộ phải dùng error kind/correlation ID đã redacted.

### 3.2 Empty registry không đồng nghĩa unavailable

Phân biệt rõ:

```text
registry database unavailable      -> readiness false / 503 registry_unavailable
registry database reachable nhưng chưa có tool row -> registry available, empty snapshot hợp lệ
registry head missing               -> bootstrap transaction hoặc fail closed có lý do rõ
registry record malformed           -> reconciliation error / not ready
```

Nếu Phase 4 cần bootstrap các skill tools, bootstrap phải là migration/transaction có kiểm tra idempotent; không chèn rows mỗi lần request và không tạo revision giả ở startup.

### 3.3 Atomic mutation service

Tất cả HTTP/CLI mutation phải đi qua một service duy nhất:

```text
load current head + lock/check expected_revision
validate manifest/handler/capability/transition
insert/update tool and capability rows
increment registry head exactly once
insert audit event trong cùng transaction
commit
update live projection
publish RegistryEvent sau commit
```

Yêu cầu:

```text
transaction commit trước notification;
projection không được publish state chưa commit;
notification failure không rollback commit;
commit thành công nhưng projection update lỗi phải tạo reconciliation signal;
request không giữ database/registry mutex trong lúc await SSE send;
```

Nếu audit là bắt buộc cho mutation, audit success phải cùng transaction với registry mutation. Nếu audit backend không phải cùng database, phải document durability model và không claim atomic audit khi chưa có bằng chứng.

## 4. Revision guard và idempotency runtime

### 4.1 Expected revision

Test tối thiểu:

```text
head = N;
mutation A expected_revision=N -> commit revision N+1;
mutation B expected_revision=N -> 409/typed revision_conflict;
B không đổi tool/head/audit success/event;
mutation C expected_revision=N+1 -> commit revision N+2;
```

Kiểm tra cả hai admin sessions concurrent bằng barrier/channel, không dùng sleep làm synchronization chính.

Response conflict phải bounded:

```text
error code: registry_revision_conflict;
current revision metadata nếu policy cho phép;
không trả SQL/row dump/secret;
correlation ID.
```

### 4.2 Idempotency

Mỗi mutation request phải có mutation ID/idempotency key bounded và được bind với:

```text
actor;
operation;
resource identity;
request payload hash;
```

Test:

```text
retry cùng mutation ID + cùng payload -> cùng committed result, không tăng revision;
cùng mutation ID + payload khác -> conflict;
request timeout sau commit rồi retry -> không duplicate row/revision/audit/event;
concurrent duplicate mutation -> chỉ một commit;
```

Không dùng idempotency key do agent data plane tự gửi để cấp admin authority; key chỉ chống duplicate sau khi admin auth đã PASS.

## 5. Live projection và restart reconciliation

### 5.1 Commit-to-projection ordering

Integration test phải chứng minh:

```text
admin mutation commit;
GET admin tools thấy persistent state;
GET agent tools/list thấy live enabled snapshot theo policy;
đúng registry revision được trả;
SSE session nhận list_changed nếu public visibility thay đổi;
mutation bị reject không có list_changed;
```

Nếu tool register/publish chưa public visibility thì không phát `tools/list_changed`; vẫn phải có audit/persistent revision theo mutation contract.

### 5.2 Restart recovery

Test bằng server/state lifecycle thật:

```text
register/publish/enable tool;
record revision và audit ID;
stop/drain state sạch;
khởi tạo state/process mới cùng database;
chạy reconciliation;
GET /readyz chỉ PASS sau projection khôi phục;
tools/list phản ánh trạng thái persisted;
disable/remove state không bị resurrect;
revision không giảm hoặc reset;
```

Test failure cases:

```text
handler mapping không tồn tại -> fail closed/not ready;
capability không hỗ trợ -> fail closed hoặc tool disabled;
registry head gap/corrupt -> not ready, không tự đoán state;
projection stale -> rebuild trước accept traffic;
database unavailable -> stable not-ready, không dùng empty registry giả.
```

Reconciliation phải idempotent và không phát duplicate audit success hoặc duplicate notification chỉ vì restart.

## 6. Admin CLI service parity

Wire CLI control plane vào cùng `AdminService`/mutation service, không copy logic từ HTTP handler.

Tối thiểu implement/read-only verify:

```bash
forgerust mcp admin tools list --json
forgerust mcp admin tools register --manifest ./trusted-tool.json --expected-revision N
forgerust mcp admin tools publish --name <name> --version <version> --expected-revision N
forgerust mcp admin tools enable --name <name> --version <version> --expected-revision N
forgerust mcp admin audit list --limit 50
forgerust mcp admin reconcile --dry-run
```

Rules:

```text
CLI authentication lấy từ trusted operator context hiện có;
không nhận Authorization/token trong tool input của agent;
JSON và HTTP cùng error/status semantics;
`--dry-run` không ghi database/audit success;
manifest path chỉ được CLI admin đọc theo policy; không đưa path vào audit/result;
register/publish/enable phải qua capability/approval checks;
drain/disable/remove tiếp tục trả approval_required nếu provider chưa có.
```

Nếu admin CLI chưa có production authentication provider, phải ghi chính xác `BLOCKED` và không claim CLI/API parity PASS.

## 7. Approval identity workflow

Revision 1 đã chọn đúng hướng: destructive mutation hiện `approval_required` và deny-by-default. R2 chỉ triển khai approval thật nếu repository đã có identity/provider phù hợp.

Approval record phải bind exact request:

```text
mutation_id;
operation/resource/version;
payload hash;
requested_by;
approved_by;
approval expiry;
approval state;
```

Bắt buộc reject:

```text
self-approval nếu policy cấm;
expired approval;
approval cho mutation khác;
replay approval sau commit;
approval của principal không đủ role;
client boolean tự khai approved=true;
```

Nếu chưa có hai identity độc lập:

```text
approval provider: NOT AVAILABLE;
destructive mutation: BLOCKED / deny-by-default;
không mở `--approve` giả;
```

Không để thiếu approval ngăn các mutation an toàn đã được policy cho phép, nhưng phải bảo đảm mọi status transition được audit.

## 8. Metrics, readiness và bounded rate limits

### 8.1 Metrics evidence

Bổ sung hoặc xác minh các metric bounded:

```text
mcp_admin_mutations_total{operation,outcome}
mcp_registry_revision
mcp_policy_denials_total{reason}
mcp_audit_events_total{action,outcome}
mcp_rate_limit_rejections_total{scope}
mcp_active_sessions
mcp_inflight_calls
```

Test/review phải chứng minh label không chứa:

```text
JWT/Authorization;
raw session ID hoặc path;
skill content/query;
DB URL/SQL;
FileService handle.
```

Không dùng unbounded user input làm metric label.

### 8.2 Readiness

`/readyz` phải tách được:

```text
database unavailable;
registry empty but available;
projection not reconciled;
server draining;
audit dependency unavailable;
configuration invalid.
```

Mỗi trạng thái trả HTTP/status body ổn định, bounded và không lộ internal details. Startup/readiness test phải chạy qua TCP/router thật.

### 8.3 Local rate limits

Nếu distributed backend chưa có, triển khai bounded process-local limiter hoặc ghi rõ contract/deferred status. Tối thiểu test:

```text
admin mutation burst -> stable 429/typed rate_limit_exceeded;
audit query burst -> bounded rejection;
tool/session limit hiện tại vẫn giữ nguyên;
reset window không làm lộ principal data;
limit key lấy từ trusted principal/session/project context.
```

Không claim distributed rate limiting PASS khi chỉ có process-local implementation.

## 9. Regression bắt buộc

Sau khi sửa shared persistence/projection, chạy lại toàn bộ nhóm MCP Phase 3 và Phase 4:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib modules::mcp --no-fail-fast -- --test-threads=1
cargo test --test mcp_admin_auth --no-fail-fast -- --test-threads=1
cargo test --test mcp_admin_tools --no-fail-fast -- --test-threads=1
cargo test --test mcp_policy --no-fail-fast -- --test-threads=1
cargo test --test mcp_audit --no-fail-fast -- --test-threads=1
cargo test --test mcp_persistence --no-fail-fast -- --test-threads=1
cargo test --test mcp_reconciliation --no-fail-fast -- --test-threads=1
cargo test --test mcp_operations --no-fail-fast -- --test-threads=1
cargo test --test mcp_http --test mcp_http_auth --test mcp_http_isolation --test mcp_http_notifications --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_compat --test mcp_http_shutdown --test mcp_http_sse_hardening --test mcp_http_security --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --test skill_load --test skill_source --test skill_search --test skills_agent_workflow --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

Report phải phân biệt:

```text
passed;
failed;
ignored;
blocked;
warnings;
DB fixture/configuration used;
Vendor Agent SDK status;
Remote exact-SHA CI status;
working tree/HEAD/release commit.
```

Đặc biệt không copy `Phase 3 PASS` cũ làm evidence mới nếu shared HTTP/state code đã thay đổi.

## 10. Report Revision 2

Sau implementation/verification tạo:

```text
docs/mcp-tool/phase-4/revision-2-rp.md
```

Report phải ghi rõ:

```text
root cause của registry_unavailable;
empty registry vs database unavailable;
persistent mutation trên database sạch;
revision guard/idempotency;
commit/projection/notification ordering;
restart/reconciliation;
admin HTTP/CLI parity;
approval provider available hoặc BLOCKED;
metrics/readiness/rate-limit scope;
Phase 3 regression;
passed/failed/ignored/blocked;
working-tree/HEAD/release evidence;
remote exact-SHA CI hoặc NOT RUN.
```

## 11. Acceptance Revision 2

Chỉ kết luận:

```text
MCP Phase 4 / Revision 2: PASS local
```

khi đồng thời đạt:

```text
admin mutation thành công trên persistent database fixture sạch;
empty registry không bị nhầm thành unavailable;
revision tăng đúng một lần và stale revision bị reject;
idempotent retry không duplicate state/revision/audit/event;
commit trước projection/notification được chứng minh;
restart reconciliation khôi phục state và fail-closed khi state invalid;
HTTP/CLI dùng cùng mutation semantics hoặc parity được ghi bằng chứng;
destructive approval được triển khai thật hoặc vẫn deny-by-default và ghi BLOCKED;
metrics/readiness/rate-limit behavior có evidence đúng phạm vi;
Phase 3 HTTP/stdio regression PASS;
full cargo test --all-targets PASS;
git diff --check PASS.
```

Nếu runtime mutation hoặc restart recovery vẫn fail/chưa chạy, kết luận bắt buộc:

```text
MCP Phase 4 / Revision 2: PARTIAL local
```

Nếu approval identity, database fixture hoặc external dependency không có, ghi `BLOCKED` đúng mục; không nâng toàn phase lên PASS bằng cách bỏ qua test.

Remote exact-SHA CI ghi `NOT RUN` nếu chưa chạy. Không commit, push hoặc trigger remote CI nếu chưa được yêu cầu.
