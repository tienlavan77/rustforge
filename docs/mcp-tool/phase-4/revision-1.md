# ForgeRust MCP Tool — Phase 4 / Revision 1
## Kế hoạch capability policy, persistent admin control plane và operations

> Ngày: 2026-12-05
>
> Nguồn: `docs/mcp-tool/phase-3/revision-8-rp.md` và `docs/mcp-tool/plan.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Tiền đề và phạm vi

MCP Phase 3 đã đạt:

```text
MCP Phase 3: PASS local — release-ready
```

Phase 4 bắt đầu từ nền tảng HTTP/stdio, session isolation, dynamic `ToolRegistry`, trusted authentication và bounded runtime đã có. Không viết lại transport hoặc skill domain. Mục tiêu Revision 1 là thiết kế và triển khai control plane bền vững, policy capability và operational evidence.

Phase 4 phải giữ nguyên các boundary đã nghiệm thu:

```text
control plane != agent data plane;
agent không tự đăng ký, enable, disable hoặc remove tool;
project/session context do server bind;
project A không thấy project B;
project_id = None chỉ là global-only;
global skill dùng GlobalSkillSourceLoader;
project skill dùng FileService(project_id);
handler không bị xóa khi invocation đang chạy;
resource và request đều bounded;
secret không xuất hiện trong result, log hoặc audit detail.
```

## 2. Mục tiêu Revision 1

Bắt buộc hoàn thành hoặc ghi rõ blocker cho các nhóm sau:

1. Chọn persistence model cho tool registry và policy.
2. Thiết kế schema migration có revision/optimistic concurrency.
3. Xây authenticated admin API tách khỏi MCP agent routes.
4. Định nghĩa capability policy và effective authorization.
5. Thêm approval policy cho mutation nhạy cảm.
6. Ghi audit evidence append-only, redacted và truy vấn được.
7. Bổ sung metrics/health/readiness và rate-limit contract.
8. Kiểm thử restart/recovery, concurrency, denial và isolation.
9. Chạy full regression sau implementation và tạo `revision-1-rp.md`.

Không làm trong Revision 1:

```text
arbitrary shell/filesystem/network tool;
agent-facing registry mutation;
đổi MCP JSON-RPC/tool schema đã freeze;
đổi project/global source semantics;
LLM search, embedding hoặc cross-language search;
watcher/incremental skill ingest;
đưa secret hoặc skill content vào audit/metrics;
triển khai rate-limit platform phân tán ngoài contract đã chọn;
đổi membership/authentication policy hiện có mà không có decision riêng.
```

## 3. Kiến trúc control plane

### 3.1 Boundary bắt buộc

Luồng mutation phải có dạng:

```text
authenticated admin request
  -> admin authentication + authorization
  -> capability/approval policy
  -> persistent transaction
  -> registry revision/event
  -> live ToolRegistry projection
  -> affected session notification
  -> redacted audit record
```

Agent data plane chỉ được:

```text
tools/list;
tools/call các tool đang enabled và được policy cấp;
nhận tools/list_changed;
nhận typed denial/error.
```

Không route admin API qua `tools/call`, không đặt admin token vào agent context, không dùng HTTP body để override principal/project binding. Admin route phải có namespace rõ ràng, ví dụ:

```text
/api/mcp/admin/tools
/api/mcp/admin/policies
/api/mcp/admin/audit
```

Chọn một route contract duy nhất và ghi vào report; không duy trì hai implementation song song.

### 3.2 Persistence là source of truth

`ToolRegistry` runtime trở thành projection/cache của persistent state. Sau restart phải:

```text
đọc registry/policy state từ database;
validate manifest/schema/handler mapping;
khôi phục revision monotonic;
không tự enable record chưa được policy cho phép;
không resurrect tool đã removed;
replay hoặc rebuild live projection trước khi nhận MCP request.
```

Nếu database unavailable, server phải fail closed theo readiness policy đã freeze; không dùng registry rỗng hoặc stale state như thể đã ready.

## 4. Schema và migration

Thiết kế migration idempotent và rollback-aware. Tên bảng có thể theo convention hiện tại, nhưng tối thiểu phải biểu diễn:

```text
mcp_tools
  id, name, version, description, input_schema, schema_hash,
  handler, status, created_at, updated_at, removed_at

mcp_tool_capabilities
  tool_id, capability

mcp_tool_policies
  policy_id, tool_id, scope, project_id, principal/role,
  effect, conditions, status, version, updated_at

mcp_registry_revisions
  revision, mutation_id, actor_id, operation, created_at

mcp_approval_requests
  approval_id, mutation_id, requested_by, approved_by,
  operation, status, expires_at, created_at

mcp_audit_events
  event_id, mutation_id, actor_id, action, resource_type,
  resource_id, outcome, reason_code, registry_revision,
  correlation_id, created_at
```

Các yêu cầu bắt buộc:

```text
unique(name, version);
unique(registry revision/mutation idempotency key);
foreign keys không trỏ nhầm project;
status transition được validate ở application và database transaction;
JSON schema và schema_hash được kiểm tra trước commit;
removed tool không bị reuse cùng identity nếu policy cấm;
secret/content/path không được lưu trong audit hoặc policy detail;
```

Không ghi `DATABASE_URL`, JWT, Authorization header, private key, absolute source path, skill body hoặc FileService handle vào bất kỳ cột nào.

### 4.1 Atomic mutation và optimistic concurrency

Mọi mutation phải yêu cầu `expected_revision` hoặc cơ chế tương đương:

```text
revision đúng -> transaction commit, tăng revision đúng một lần;
revision cũ -> conflict, không đổi dữ liệu, không emit event;
retry cùng mutation_id -> trả kết quả idempotent, không tăng revision lần hai;
transaction rollback -> không đổi projection, không audit success, không notify;
```

Commit database phải xảy ra trước khi publish live event. Nếu publish thất bại sau commit, recovery/reconciliation phải có thể phát hiện và rebuild projection; không báo mutation thất bại nếu persistent state đã commit.

## 5. Lifecycle và capability policy

Giữ lifecycle hiện tại:

```text
Draft -> Published -> Enabled -> Draining -> Disabled -> Removed
```

Mỗi tool manifest phải khai báo capability tối thiểu:

```rust
enum ToolCapability {
    SkillSearch,
    SkillContentRead,
}
```

Policy evaluation phải là deny-by-default:

```text
tool tồn tại
&& status == Enabled
&& principal authenticated
&& principal role/policy cho phép capability
&& project scope khớp
&& session snapshot hợp lệ
&& request limits còn hiệu lực
```

Phase 4 Revision 1 chỉ cần hỗ trợ capability đã có cho skill tools. Có thể định nghĩa model mở rộng, nhưng không publish capability chưa có implementation và test.

Policy phải phân biệt:

```text
tool capability: tool được phép làm gì;
principal policy: ai được gọi;
project scope: được gọi ở project nào;
admin mutation policy: ai được thay đổi registry/policy;
approval requirement: mutation nào cần người thứ hai phê duyệt.
```

Skill content không tự cấp capability. Một `skills_load` result không thể cấp quyền gọi tool khác hoặc thay đổi session policy.

### 5.1 Default-deny matrix

Tối thiểu phải test:

```text
unauthenticated admin -> 401;
valid user không có admin role -> 403;
admin đúng project nhưng sai scope -> 403;
admin không có capability mutation -> 403;
agent gọi admin route -> reject;
agent gửi operation trong tools/call -> tool_not_found/invalid_request;
unknown capability -> deny;
removed/disabled tool -> stable typed error;
policy missing -> deny;
conflicting project binding -> reject.
```

## 6. Authenticated admin API

### 6.1 API contract

Chọn và document các endpoint tối thiểu:

```text
GET    /api/mcp/admin/tools
POST   /api/mcp/admin/tools
POST   /api/mcp/admin/tools/{name}/{version}/publish
POST   /api/mcp/admin/tools/{name}/{version}/enable
POST   /api/mcp/admin/tools/{name}/{version}/drain
POST   /api/mcp/admin/tools/{name}/{version}/disable
POST   /api/mcp/admin/tools/{name}/{version}/remove
GET    /api/mcp/admin/policies
PUT    /api/mcp/admin/policies/{policy_id}
GET    /api/mcp/admin/audit
```

Có thể dùng tên route khác nếu codebase đã có convention, nhưng phải có một contract duy nhất và không expose mutation qua agent transport.

Mutation request phải có:

```text
authenticated principal từ middleware;
correlation/request id;
expected_revision;
idempotency/mutation id;
operation-specific bounded payload;
reason code ngắn, không chứa secret/content.
```

Response chỉ trả metadata bounded:

```text
operation;
resource identity/name/version;
new registry revision;
status/outcome;
audit/mutation id;
```

Không trả input schema/content không cần thiết, Authorization, JWT claims nhạy cảm, SQL, filesystem path hoặc database detail.

### 6.2 Validation

Admin API phải reject:

```text
name/version/schema không hợp lệ;
handler không nằm trong allowlist compiled-in;
capability không được hỗ trợ;
transition sai lifecycle;
project ID không tồn tại hoặc không thuộc admin scope;
body/header vượt giới hạn;
expected_revision stale;
mutation id trùng với payload khác;
unknown field nếu policy yêu cầu strict schema.
```

Destructive operation `disable`, `drain` và `remove` phải có confirmation/approval policy. `--yes` hoặc request flag chỉ bỏ qua prompt ở CLI, không bypass authorization hay approval.

## 7. Approval policy

Định nghĩa policy tối thiểu:

```text
register/publish non-production manifest: one authorized admin;
enable tool: authorized admin + policy validation;
disable/drain production tool: authorized admin + explicit approval;
remove tool/policy: two-person approval hoặc equivalent protected workflow;
policy broadening/project scope expansion: explicit approval;
```

Approval phải:

```text
bind vào exact mutation payload/hash;
expire sau thời gian hữu hạn;
không được self-approve nếu policy cấm;
không dùng lại cho mutation khác;
được audit cả request, approval, rejection và expiry;
```

Nếu Revision 1 chưa đủ identity/provider để triển khai two-person approval, phải báo `BLOCKED` cho capability đó và để mutation tương ứng deny-by-default; không giả lập approval bằng boolean client gửi lên.

## 8. Audit evidence

Audit là evidence append-only cho control-plane actions, không phải nơi lưu payload tùy ý. Mỗi event tối thiểu có:

```text
unique event/mutation id;
actor stable identifier hoặc hashed/non-sensitive subject;
action và resource name/version;
old/new status nếu không nhạy cảm;
old/new registry revision;
outcome: accepted/rejected/committed/rolled_back;
reason_code;
correlation_id;
timestamp;
```

Không audit:

```text
Authorization/JWT/token;
password/private key/DB URL;
skill content/reference body;
absolute path hoặc raw SQL;
FileService/internal handles;
full unbounded request body.
```

Audit query phải:

```text
authenticated admin-only;
project/role scope enforced;
pagination bounded;
filter/order deterministic;
secret-safe response;
không cho client sửa/xóa event;
```

Test phải chứng minh mutation bị reject không tạo `committed/success` event và transaction rollback không để lại false positive audit.

## 9. Live registry reconciliation

Sau mỗi committed mutation:

```text
persistent revision N+1;
load/validate record;
update live ToolRegistry projection;
phát RegistryEvent đúng visibility;
HTTP/stdio session nhận list_changed theo contract;
old snapshot giữ nguyên cho tới refresh/stale policy;
```

Bổ sung startup reconciliation:

```text
live registry revision == persistent revision;
missing/invalid handler -> not ready hoặc disable fail-closed;
phantom runtime tool -> không publish;
registry revision gap -> rebuild projection;
concurrent admin mutations -> không mất update;
```

Không giữ database mutex hoặc registry mutex trong lúc await gửi SSE. Notification failure không được rollback transaction đã commit; phải có metric/audit outcome riêng và reconciliation path.

## 10. Metrics, health và rate limits

### 10.1 Metrics an toàn

Expose metric names/labels bounded và không có secret:

```text
mcp_admin_mutations_total{operation,outcome}
mcp_registry_revision
mcp_tool_calls_total{tool,version,outcome}
mcp_tool_call_duration_seconds{tool,version}
mcp_policy_denials_total{reason}
mcp_audit_events_total{action,outcome}
mcp_active_sessions
mcp_inflight_calls
mcp_sse_queue_drops_total
mcp_rate_limit_rejections_total{scope}
```

Không dùng raw session ID, JWT subject nhạy cảm, project path, query, skill slug/content hoặc Authorization làm label. Cardinality phải bounded.

### 10.2 Health/readiness

Giữ `/healthz` là liveness và `/readyz` là readiness. Readiness Phase 4 phải phản ánh:

```text
persistent registry loaded;
policy store available;
audit write path available nếu là dependency bắt buộc;
registry projection đồng bộ;
server không draining;
required configuration valid.
```

Health response không trả database URL, migration SQL, revision detail nhạy cảm hoặc credentials. Nếu audit backend degraded, chọn và document rõ `not ready` hoặc degraded mode; không âm thầm bỏ audit bắt buộc.

### 10.3 Rate limits và budgets

Revision 1 cần chốt bounded contract, không nhất thiết xây distributed limiter:

```text
admin mutations per principal/window;
admin audit queries per principal/window;
tool calls per session/principal/window;
in-flight calls;
SSE connections;
body/header/request timeout;
```

Limit key lấy từ trusted principal/session/project context, không từ field agent có thể giả mạo. Khi vượt giới hạn trả error ổn định (`429` HTTP hoặc typed MCP error), có `Retry-After` nếu phù hợp, không retry vô hạn.

## 11. CLI và migration operations

Bổ sung control-plane CLI read/write với cùng service layer như admin API:

```bash
forgerust mcp admin tools list --json
forgerust mcp admin tools register --manifest ./trusted-tool.json
forgerust mcp admin tools enable --name skills_discover --version 1 --expected-revision N
forgerust mcp admin tools drain --name skills_discover --version 1 --expected-revision N
forgerust mcp admin audit list --limit 50
forgerust mcp admin reconcile --dry-run
```

Rules:

```text
CLI không bypass policy/API service;
mutating command cần authenticated admin context;
interactive confirmation trước disable/remove;
`--yes` không bypass approval;
`--dry-run` không ghi database/audit success;
output mặc định redacted và bounded;
JSON output có schema ổn định.
```

Migrations phải chạy trước khi server nhận MCP traffic. Rollback procedure phải ghi rõ:

```text
stop/drain MCP;
backup/verify migration state;
rollback chỉ khi schema tương thích;
rebuild registry projection;
verify revision/health/readiness;
resume traffic;
```

Không thực hiện destructive migration hoặc data rewrite trong Revision 1 nếu chưa có backup/restore evidence.

## 12. Files và service boundaries dự kiến

Dùng convention hiện tại, điều chỉnh theo codebase thực tế:

```text
src/modules/mcp/admin.rs
src/modules/mcp/policy.rs
src/modules/mcp/audit.rs
src/modules/mcp/persistence.rs
src/modules/mcp/metrics.rs
src/modules/mcp/reconciliation.rs
src/modules/mcp/error.rs
src/bootstrap/startup.rs
migrations/<timestamp>_mcp_control_plane.sql
```

API handlers chỉ parse/authorize/serialize. Business rules dùng service chung:

```text
AdminService
ToolPolicyService
RegistryPersistence
AuditService
RegistryReconciler
RateLimitService
```

Không để handler tự sửa database rồi tự phát notification; mọi path API/CLI phải dùng cùng transaction/mutation service để giữ semantics đồng nhất.

## 13. Tests bắt buộc

Tạo hoặc mở rộng targets, không tạo test rỗng:

```text
tests/mcp_admin_auth.rs
tests/mcp_admin_tools.rs
tests/mcp_policy.rs
tests/mcp_audit.rs
tests/mcp_persistence.rs
tests/mcp_reconciliation.rs
tests/mcp_operations.rs
```

Coverage tối thiểu:

```text
migration applies/restarts/reconciles;
register/publish/enable/drain/disable/remove lifecycle;
expected_revision conflict;
idempotent mutation retry;
transaction rollback emits no success event;
admin auth/RBAC denial matrix;
agent cannot reach admin mutation;
project policy A/B/global isolation;
capability deny-by-default;
approval required/expired/replay/self-approval denial;
audit append-only and redaction;
committed mutation -> live registry -> notification;
startup projection mismatch -> fail closed/not ready;
metrics labels bounded and secret-free;
admin/tool/session rate limits;
health/readiness degraded/draining;
concurrent mutations do not lose revision/event;
restart preserves disabled/removed state;
CLI and HTTP produce same mutation semantics.
```

Dùng barrier/channel cho concurrency; không dùng sleep làm synchronization chính. Integration test phải đi qua authenticated HTTP/CLI boundary khi kiểm tra boundary; unit test không đủ để kết luận Phase 4 PASS.

## 14. Validation bắt buộc

Sau implementation chạy lại toàn bộ:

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
cargo test --test mcp_http --test mcp_http_compat --test mcp_http_shutdown --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --test skill_load --test skill_source --test skill_search --test skills_agent_workflow --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

Report phải tách chính xác:

```text
passed
failed
ignored
blocked
warnings
migration status
working tree clean/dirty
release commit available/not available
remote exact-SHA CI run/not run
```

Không dùng PASS của Phase 3 làm evidence mới cho Phase 4. Phase 3 regression phải chạy lại sau mọi thay đổi shared MCP/runtime.

## 15. Report Revision 1

Sau implementation/verification tạo:

```text
docs/mcp-tool/phase-4/revision-1-rp.md
```

Report phải gồm:

```text
persistent schema/migration result;
control-plane/data-plane separation;
admin authentication/authorization;
tool lifecycle and capability policy;
expected-revision/idempotency behavior;
approval policy and blocked capabilities;
audit evidence/redaction;
registry reconciliation/restart recovery;
metrics/health/readiness;
rate limits/timeouts;
CLI/API parity;
Phase 3 regression;
passed/failed/ignored/blocked;
working-tree/HEAD/release evidence;
remote exact-SHA CI hoặc NOT RUN;
Phase 4 next revision/handoff.
```

Không kết luận PASS nếu chỉ có migration compile hoặc unit tests. Phải có runtime boundary evidence cho admin API/CLI, persistence/restart, denial matrix, audit và live registry reconciliation.

## 16. Acceptance Revision 1

Chỉ kết luận:

```text
MCP Phase 4 / Revision 1: PASS local
```

khi đồng thời đạt:

```text
persistent registry/policy schema áp dụng và recovery được;
admin API/CLI authenticated, không đi qua agent data plane;
capability policy deny-by-default và project scope đúng;
optimistic concurrency/idempotency không mất revision;
approval policy không bị client bypass;
audit append-only, query bounded và secret-safe;
persistent mutation cập nhật live registry đúng thứ tự;
restart/reconciliation fail-closed khi state không hợp lệ;
metrics/health/readiness/rate limits có contract và test;
Phase 3 HTTP/stdio regression PASS;
full cargo test --all-targets PASS;
git diff --check PASS.
```

Nếu còn thiếu persistence runtime, admin boundary, audit evidence, policy denial hoặc reconciliation test, bắt buộc dùng:

```text
MCP Phase 4 / Revision 1: PARTIAL local
```

Nếu môi trường không có database/auth fixture cần thiết:

```text
blocked: <nêu chính xác fixture/dependency>
```

Không đổi `BLOCKED` thành `PASS` bằng cách bỏ qua test hoặc dùng mock nội bộ thay cho production boundary.

Remote exact-SHA CI ghi `NOT RUN` nếu chưa chạy. Không commit, push hoặc trigger remote CI nếu chưa được yêu cầu.

## 17. Handoff sau Revision 1

Sau khi R1 đạt PASS local, revision tiếp theo có thể tập trung vào:

```text
policy administration UX và delegated scopes;
approval workflow production hardening;
audit retention/export/integrity verification;
metrics backend và alerting;
distributed rate-limit behavior;
backup/restore and disaster recovery;
admin API compatibility/versioning;
```

Mọi revision sau vẫn phải giữ:

```text
control plane != data plane;
agent không tự mutate registry/policy;
trusted project/session isolation;
deny-by-default capability policy;
bounded resources;
append-only, secret-safe audit;
fail-closed startup/readiness.
```
