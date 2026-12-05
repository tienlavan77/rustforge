# ForgeRust MCP Tool — Phase 4 / Revision 3
## Hướng dẫn nghiệm thu operations, reconciliation và full regression

> Ngày: 2026-12-05
>
> Nguồn: `docs/mcp-tool/phase-4/revision-2-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION / RELEASE VERIFICATION

## 1. Kết luận Revision 2

R2 đã hoàn tất các phần implementation trước đây bị thiếu:

```text
restart/reconciliation: implemented
Admin CLI dùng cùng authenticated HTTP control plane: implemented
concurrent mutation/idempotency/rollback: implemented
approval identity hai Admin users: implemented
MariaDB shared fixed-window rate limits: implemented
bounded admin metrics: implemented
read-only reconciliation endpoint: implemented
```

Các evidence targeted hiện đã PASS:

```text
persistent mutation trên MariaDB thật
revision guard
idempotency và payload conflict
rollback khi audit commit fail
restart/reconciliation
handler corruption -> readiness failure
approval self/expiry/replay/payload binding denial
shared rate-limit overflow -> 429 + Retry-After
admin metrics bounded labels
Admin HTTP/CLI service parity
```

Tuy nhiên report R2 ghi rõ full regression sau shared persistent-state changes chưa chạy. Vì vậy chưa được kết luận PASS toàn phase chỉ dựa trên targeted tests.

Trạng thái cần giữ cho tới khi chạy đủ validation:

```text
MCP Phase 4 / Revision 2: PARTIAL local
```

R3 là revision nghiệm thu và release evidence; không mở thêm feature lớn.

## 2. Mục tiêu Revision 3

Bắt buộc:

1. Rerun toàn bộ Phase 3 HTTP/stdio regression sau thay đổi persistence/state.
2. Rerun toàn bộ Phase 4 admin, persistence, reconciliation, operations và policy suites.
3. Chạy `cargo test --all-targets --no-fail-fast` với database fixture phù hợp.
4. Xác nhận migration sequence và restart recovery trên database disposable.
5. Xác nhận production configuration không bật test operator channel.
6. Xác nhận metrics/audit/rate-limit responses secret-safe.
7. Cập nhật một report R3 nhất quán, không trộn kết quả trước và sau follow-up implementation.

Không làm trong R3:

```text
không đổi MCP wire contract;
không thêm transport;
không thêm capability mới;
không mở agent-facing admin mutation;
không thay MariaDB limiter bằng external platform;
không dùng mock thay runtime HTTP/MariaDB boundary;
không commit/push/trigger remote CI nếu chưa được yêu cầu.
```

## 3. Kiểm tra migration và database isolation

Dùng database/schema disposable dành riêng cho test. Không phá hoặc xóa dữ liệu database đang phục vụ môi trường khác.

Chứng minh:

```text
migrations apply theo thứ tự;
`mcp_tools.schema_hash` chấp nhận giá trị format thực tế;
mcp_registry_head bootstrap đúng;
mcp_approval_requests migration tồn tại;
mcp_admin_operations migration tồn tại;
mcp metrics/rate-limit tables hoặc persistence path đúng;
re-run migration không tạo duplicate;
rollback/cleanup fixture không ảnh hưởng schema ngoài MCP control plane.
```

Nếu test cần environment variable database, report phải ghi tên fixture/configuration nhưng không ghi URL, password hoặc credential.

## 4. Runtime acceptance matrix

### 4.1 Admin control plane

Qua HTTP production router và production JWT/RBAC:

```text
admin list tools -> PASS;
register/publish/enable -> persistent commit + revision + audit;
stale expected_revision -> conflict, không success audit;
same mutation ID/payload -> idempotent receipt;
same mutation ID/payload khác -> conflict;
transaction/audit failure -> rollback, không live notification;
agent tools/call không thể gọi admin mutation;
```

### 4.2 Approval workflow

Dùng hai active Admin identities trong MariaDB fixture:

```text
requester tạo drain/disable/remove -> approval_required/pending;
requester tự approve -> reject;
admin thứ hai approve exact payload -> commit;
changed payload -> reject;
expired approval -> reject;
replayed approval sau commit -> reject;
approval mutation success và reject đều có audit outcome bounded.
```

Không đưa token, user credential hoặc raw claims vào test output/report.

### 4.3 Restart/reconciliation

```text
persist enabled/disabled/removed states;
record revision;
recreate AppState/process;
readyz chỉ PASS sau projection reconciliation;
revision không giảm/reset;
removed tool không resurrect;
invalid handler/capability -> not ready hoặc disabled fail-closed;
GET /api/mcp/admin/reconcile là read-only;
reconciliation lặp lại không tạo duplicate audit/notification.
```

### 4.4 Metrics và rate limit

```text
metrics endpoint authenticated và bounded;
labels là fixed allowlist;
không chứa Authorization/JWT/path/query/content/DB detail;
admin query/mutation overflow -> 429 + Retry-After;
tool/session scope overflow -> stable typed error;
rate-limit counter shared đúng giữa configured instances nếu contract tuyên bố shared MariaDB;
window/reset không bypass principal/project scope.
```

## 5. Phase 3 regression parity

Vì persistence và `AppState` dùng chung MCP runtime, phải rerun các target Phase 3 hiện có, tối thiểu:

```bash
cargo test --test mcp_http --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_session --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_auth --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_isolation --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_notifications --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_limits --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_compat --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_shutdown --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_sse_hardening --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_security --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_release --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_startup --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
```

Phải kiểm tra lại các invariant cũ:

```text
project A không thấy project B;
global-only chỉ thấy global;
trusted project binding không bị body override;
HTTP/stdio tool schema/order parity;
stale snapshot/list_changed;
SSE ownership/no replay;
shutdown/draining/503;
operator side-channel disabled in production;
```

Nếu bất kỳ target cũ nào fail sau shared state changes, R3 là `PARTIAL`, không dùng PASS cũ của R7/R8.

## 6. Full validation bắt buộc

Chạy sau khi tất cả follow-up implementation đã hoàn tất:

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
cargo test --test mcp_http --test mcp_http_session --test mcp_http_auth --test mcp_http_isolation --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_notifications --test mcp_http_limits --test mcp_http_compat --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_shutdown --test mcp_http_sse_hardening --test mcp_http_security --no-fail-fast -- --test-threads=1
cargo test --test mcp_http_release --test mcp_http_startup --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --test skill_load --test skill_source --test skill_search --test skills_agent_workflow --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

Report phải ghi riêng:

```text
passed;
failed;
ignored và lý do;
blocked và dependency;
non-blocking warnings;
database fixture/configuration;
working tree dirty/clean;
release commit available/not available;
remote exact-SHA CI run/not run.
```

Không gộp `ignored` vào `passed`, không gộp `blocked` vào `ignored`, và không claim full regression nếu command bị dừng giữa chừng.

## 7. Security and secret-safety review

R3 phải review wire response, audit row, metric output và test logs:

```text
Authorization/JWT/token không xuất hiện;
DB URL/password/private key không xuất hiện;
absolute source path không xuất hiện;
skill content/reference body không xuất hiện ngoài tool result hợp lệ;
raw SQL/internal handles không xuất hiện;
admin reason/payload hash bounded;
project/session identifiers không tạo unbounded metric cardinality.
```

Kiểm tra production:

```text
FORGERUST_MCP_OPERATOR_TEST bị vô hiệu khi APP_ENV=production;
admin API vẫn yêu cầu production JWT/RBAC;
agent data plane không có route/method mutation;
rate-limit key không lấy từ untrusted body;
approval không bị bypass bằng `approved=true`.
```

## 8. Report Revision 3

Sau khi validation hoàn tất, tạo:

```text
docs/mcp-tool/phase-4/revision-3-rp.md
```

Report phải giải quyết sự không nhất quán của R2 bằng cách tách rõ:

```text
initial R2 blocked state;
follow-up implementation state;
commands thực sự chạy sau follow-up;
Phase 3 regression result;
Phase 4 runtime result;
approval provider result;
metrics/rate-limit scope;
passed/failed/ignored/blocked;
working tree/HEAD/release evidence;
remote exact-SHA CI.
```

Không ghi `PASS` cho một mục nếu chỉ có code review hoặc targeted test cũ; dùng nhãn:

```text
PASS runtime
PASS targeted
PARTIAL
BLOCKED
NOT RUN
```

## 9. Acceptance Revision 3

Chỉ kết luận:

```text
MCP Phase 4 / Revision 3: PASS local
```

khi đồng thời có evidence mới sau follow-up implementation cho:

```text
full Phase 3 HTTP/stdio regression PASS;
full Phase 4 admin/persistence/policy/audit/operations regression PASS;
full cargo test --all-targets PASS;
restart/reconciliation runtime PASS;
approval identity workflow PASS hoặc destructive operations vẫn explicitly deny-by-default với BLOCKED scope;
shared MariaDB rate-limit behavior PASS đúng phạm vi, không claim external distributed backend;
metrics/readiness secret-safe và bounded;
production operator side-channel disabled;
git diff --check PASS.
```

Nếu full all-target regression chưa chạy, hoặc còn failure chưa giải quyết, kết luận bắt buộc:

```text
MCP Phase 4 / Revision 3: PARTIAL local
```

Remote exact-SHA CI ghi `NOT RUN` nếu chưa chạy. Không commit, push hoặc trigger remote CI nếu chưa được yêu cầu.

## 10. Handoff

Chỉ sau khi R3 đạt PASS local mới chuyển sang revision tiếp theo cho:

```text
admin API versioning/compatibility;
audit retention/export/integrity verification;
metrics dashboards/alerting;
backup/restore và disaster recovery;
policy delegation nâng cao;
operational runbook production.
```

Nếu R3 chỉ đạt targeted PASS nhưng full regression chưa có, tiếp tục sửa và nghiệm thu R3; không mở thêm feature Phase 4 mới.
