# Hướng dẫn triển khai Code Index/Code Graph — R16

> Mục tiêu: đóng bốn nhóm ưu tiên sau R15: semantic correctness, graph trace acceptance, Context Engine parity và cross-language semantic resolution.
>
> Trạng thái đầu vào: R15 `PARTIAL`. R16 là kế hoạch triển khai và nghiệm thu; không coi bất kỳ gate nào là `PASS` nếu chưa có output test/API thực tế.

## 1. Bối cảnh và mục tiêu R16

ForgeRust đã có nền tảng index/graph gồm:

```text
FileService
  -> parser registry
  -> transactional file/symbol index
  -> durable index jobs
  -> graph reconciliation
  -> graph version/publication evidence
  -> watcher/worker
  -> index/graph API
```

R16 không xây lại watcher hoặc schema nền. R16 tập trung vào bốn ưu tiên:

```text
P0. Semantic correctness và candidate lifecycle
P0. Graph trace production acceptance
P1. Context Engine parity với NodeForge
P1. Cross-language semantic resolution
```

Mục tiêu cuối:

```text
source checksum hiện tại
  -> parser facts
  -> project-scoped candidates
  -> deterministic resolution
  -> published graph
  -> bounded graph trace
  -> checksum/version-verified context pack
```

Index/graph chỉ là evidence dẫn đường. FileService và source checksum vẫn là source of truth; graph stale hoặc candidate không được dùng để cấp quyền mutation.

---

# 2. Baseline R15 phải giữ nguyên

Trước khi sửa production code, chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast
```

Các bằng chứng nền hiện có:

```text
r14_candidate_lifecycle              PASS
r12_candidate_api_returns_scoped...  PASS
r9_semantic_fixture_acceptance        PASS
worker_watcher                        PASS
reconciliation crash recovery         PASS
migration isolated                    cần database cô lập; không tính ignored là PASS
```

R15 còn thiếu evidence cho:

```text
candidate source/target lifecycle sâu
resolution_reason=dynamic_dispatch qua API
trace max_depth/max_nodes/max_edges/max_files/timeout qua production API
```

Không dùng project lớn hoặc dữ liệu lịch sử để thay thế fixture deterministic.

---

# 3. Quy tắc chung R16

## 3.1. Production path bắt buộc

Test acceptance phải đi qua đường dẫn thật:

```text
fixture source
  -> FileService
  -> parser registry
  -> index job/index worker
  -> index repository
  -> graph reconciliation
  -> router/API
  -> response và database evidence
```

Không insert trực tiếp edge, candidate, context pack hoặc trace response để giả lập kết quả.

## 3.2. Project scope bắt buộc

Mọi thao tác index/graph/context phải giữ `project_id` cố định:

```text
worker A không đọc/ghi projection của project B
candidate target chỉ resolve trong cùng project
trace không được đi qua edge khác project
context path phải nằm trong project root
```

## 3.3. Revision và publication invariant

Một edge chỉ được coi là exact/resolved khi đồng thời thỏa:

```text
edge project_id đúng
source index version hiện hành
published graph version hiện hành
resolver version phù hợp
source/target checksum còn khớp
edge không stale/ambiguous/unresolved/unsupported
```

Nếu một điều kiện không thỏa, response phải hạ trạng thái về stale hoặc loại khỏi exact result theo contract API.

## 3.4. Không đoán target

Khi có nhiều target hoặc thiếu type/binding evidence:

```text
target_symbol_id = NULL nếu không xác định duy nhất
status = ambiguous/unresolved/unsupported
resolution_reason phải giải thích được nguyên nhân
```

Không chọn target đầu tiên, target gần tên nhất hoặc implementation duy nhất chỉ vì nó tình cờ tồn tại.

---

# 4. P0 — Semantic correctness và candidate lifecycle

## 4.1. Chuẩn hóa resolution contract

Chốt một DTO/DB vocabulary duy nhất trước khi thêm test:

```text
resolution_status:
  resolved | unresolved | ambiguous | stale | unsupported

resolution_reason:
  exact_match
  dynamic_dispatch
  missing_type_evidence
  multiple_matching_targets
  target_deleted
  target_checksum_changed
  target_signature_changed
  unsupported_language
  cross_project_target
  stale_index
```

API không dùng đồng thời `reason` và `resolution_reason` cho cùng một ý nghĩa. Nếu API compatibility bắt buộc giữ `reason`, phải document alias và test cả hai chỉ khi thật sự cần.

Mỗi relation response nên có tối thiểu:

```json
{
  "status": "resolved",
  "resolution_reason": "exact_match",
  "confidence": "high",
  "source_file_id": 10,
  "target_file_id": 11,
  "target_symbol_id": 22,
  "source_checksum": "sha256:...",
  "target_checksum": "sha256:...",
  "index_version": 12,
  "graph_version": 7,
  "resolver_version": "r16"
}
```

## 4.2. Dynamic dispatch

Fixture tối thiểu:

```rust
trait Repository {
    fn find(&self);
}

struct SqlRepository;
struct MemoryRepository;

impl Repository for SqlRepository {
    fn find(&self) {}
}

impl Repository for MemoryRepository {
    fn find(&self) {}
}

fn load(repo: &dyn Repository) {
    repo.find();
}
```

Yêu cầu parser/resolver:

```text
receiver là &dyn Repository
không resolve repo.find() tới SqlRepository hoặc MemoryRepository
status = ambiguous/unresolved/unsupported
resolution_reason = dynamic_dispatch
hoặc missing_type_evidence nếu contract chọn mức bảo thủ hơn
```

Nếu lưu candidates, tất cả candidate phải thuộc cùng project và phải có reason/rank deterministic. Static typed receiver vẫn phải resolve bình thường:

```rust
fn load(repo: &SqlRepository) {
    repo.find();
}
```

## 4.3. Source candidate lifecycle

Tạo fixture có source edge ambiguous tới hai target. Ghi baseline:

```text
edge_id
candidate IDs
candidate count
candidate target path/symbol snapshots
source checksum
index_version
published graph_version
```

Sau đó qua FileService thay source để:

1. Xóa một candidate.
2. Thêm candidate mới.
3. Re-index và reconcile.
4. Gọi candidate API.

Expected:

```text
candidate cũ không còn nếu source không còn phát hiện nó
candidate mới xuất hiện đúng một lần
không orphan candidate
rank/reason deterministic
API chỉ trả candidate của source revision hiện tại
index/graph version tăng đúng
```

## 4.4. Target delete/recreate/change

### Target delete

```text
1. Index source và target.
2. Resolve edge.
3. Xóa target bằng FileService.
4. Xử lý delete job.
5. Reconcile.
```

Expected:

```text
target_path_snapshot vẫn giữ để audit
target_symbol_key_snapshot vẫn giữ
target_sha256_snapshot giữ checksum cũ
edge không còn exact resolved
edge stale/unresolved theo contract
không còn exact target ID trỏ target đã xóa
candidate API không trả target như current exact candidate
```

### Target recreate

Tạo lại cùng path/name nhưng nội dung có checksum mới.

Expected:

```text
edge cũ không tự resolved chỉ vì path/name trùng
phải có reconciliation mới
target checksum mới được ghi
resolution dựa trên symbol/binding hiện tại
```

### Target signature/export change

Kiểm tra các thay đổi:

```text
đổi symbol name
đổi signature
xóa export
đổi module path
```

Expected:

```text
reverse dependents được invalidate/queue
edge stale trước khi resolve lại
không target nhầm symbol gần tên
candidate cũ được cập nhật hoặc loại bỏ
```

### Ambiguous candidate invalidation

Đặc biệt kiểm tra edge đang ambiguous, tức là chưa có `target_file_id`/`target_symbol_id` cố định nhưng có rows trong candidate evidence. Khi một candidate target bị sửa/xóa:

```text
edge hoặc candidate phải được đánh dấu stale/reconcile
không được giữ candidate cũ như current evidence
```

## 4.5. Files và tests

Production files cần xem xét:

```text
src/modules/code_index/model.rs
src/modules/code_index/graph_resolver.rs
src/modules/code_index/graph_reconciliation.rs
src/modules/code_index/index_repository.rs
src/modules/projects/graph_handler.rs
```

Test files:

```text
tests/r16_semantic_contract.rs
tests/r16_candidate_source_change.rs
tests/r16_candidate_target_lifecycle.rs
tests/r16_dynamic_dispatch_api.rs
```

Các test bắt buộc:

```text
dynamic_dispatch_never_false_resolves
dynamic_dispatch_exposes_resolution_reason
static_typed_receiver_regression
source_change_removes_old_candidates
source_change_adds_current_candidates
source_change_has_no_orphans
target_delete_preserves_snapshots
target_recreate_requires_reconciliation
target_signature_change_invalidates_dependents
ambiguous_candidate_target_delete_reconciles
cross_project_target_is_rejected
```

## 4.6. Gate P0

`PASS` chỉ khi:

```text
dynamic dispatch không false-positive
API trả reason thống nhất
candidate source lifecycle pass
candidate target lifecycle pass
không orphan/duplicate candidate
cross-project negative test pass
R14 regression pass
```

---

# 5. P0 — Graph trace production acceptance

## 5.1. Fixture graph

Tạo fixture deterministic, ví dụ:

```text
tests/fixtures/graph/trace_r16/
├── src/root.rs
├── src/node_1.rs
├── src/node_2.rs
├── src/node_3.rs
├── src/node_4.rs
├── src/branch_1.rs
├── src/branch_2.rs
└── src/branch_3.rs
```

Graph mong muốn:

```text
root -> node_1 -> node_2 -> node_3 -> node_4
root -> branch_1
root -> branch_2
root -> branch_3
```

Tất cả edge dùng cho trace phải được index/reconcile qua production path và có trạng thái `resolved` hiện hành.

## 5.2. Trace contract

Chốt response:

```json
{
  "nodes": [],
  "edges": [],
  "files": [],
  "truncated": true,
  "truncation_reason": "max_depth",
  "index_version": 12,
  "graph_version": 7
}
```

Tên field phải thống nhất. Không dùng luân phiên `reason`, `truncation_reason`, `limit_reason` nếu không có compatibility contract.

Invariant mọi response:

```text
nodes <= max_nodes nếu giới hạn được truyền
edges <= max_edges nếu giới hạn được truyền
files <= max_files nếu giới hạn được truyền
depth <= max_depth nếu giới hạn được truyền
không duplicate node/edge
không cross-project
stale/ambiguous/unresolved không vào exact mặc định
```

## 5.3. Các gate giới hạn

### max_depth

```text
request: max_depth = 1
expected: không có node vượt depth 1
truncated = true
truncation_reason = max_depth
```

### max_nodes

```text
request: max_nodes = 2
expected: nodes <= 2
truncated = true
truncation_reason = max_nodes
```

### max_edges

```text
request: max_edges = 2
expected: edges <= 2
truncated = true
truncation_reason = max_edges
```

### max_files

```text
request: max_files = 2
expected: files <= 2
truncated = true
truncation_reason = max_files
```

### timeout

Không dùng timeout cực nhỏ phụ thuộc tốc độ máy. Chọn một trong hai seam deterministic:

```text
controlled traversal delay
hoặc injectable clock/deadline/cancellation token
```

Expected:

```text
truncated = true
truncation_reason = timeout
```

Timeout phải dừng traversal đúng cách, không để vượt bound trước khi kiểm tra deadline.

## 5.4. Production API test

Test phải:

```text
1. Tạo project fixture.
2. Ghi source qua FileService.
3. Chạy index/reconcile thật.
4. Khởi tạo router/service thật.
5. Gọi POST /api/projects/{id}/graph/trace.
6. Parse response.
7. Assert nodes/edges/files/depth/truncated/reason.
```

Không mock handler hoặc tự insert graph row để tạo trace.

## 5.5. Files và tests

Production files cần xem xét:

```text
src/modules/projects/graph_handler.rs
src/modules/code_index/graph_reconciliation.rs
src/modules/code_index/index_repository.rs
```

Test:

```text
tests/r16_trace_limits.rs
```

Các test:

```text
trace_max_depth_production_api
trace_max_nodes_production_api
trace_max_edges_production_api
trace_max_files_production_api
trace_timeout_production_api
trace_does_not_cross_project
trace_excludes_stale_edges_by_default
```

## 5.6. Gate P0 trace

`PASS` chỉ khi cả năm giới hạn có response production thật:

```text
max_depth   PASS
max_nodes   PASS
max_edges   PASS
max_files   PASS
timeout     PASS
```

Mỗi test phải lưu expected/actual response trong report R16.

---

# 6. P1 — Context Engine parity với NodeForge

## 6.1. Mục tiêu

NodeForge không chỉ index source; Context Engine còn dùng index để tạo context nhỏ, kiểm tra staleness và giới hạn token. ForgeRust cần một service tương đương, nhưng vẫn phải đi qua FileService và policy hiện có.

Đề xuất module:

```text
src/modules/code_index/context.rs
src/modules/code_index/context_model.rs
src/modules/code_index/context_service.rs
src/modules/code_index/context_handler.rs
```

Tên module có thể điều chỉnh theo architecture hiện tại, nhưng không đặt logic context trực tiếp trong parser hoặc graph repository.

## 6.2. ContextPack contract

Context pack tối thiểu:

```json
{
  "schema_version": "1.0.0",
  "project_id": 3,
  "index_version": 12,
  "root_path": "src/auth/service.rs",
  "files": [
    {
      "path": "src/auth/service.rs",
      "sha256": "sha256:...",
      "language": "rust",
      "symbols": [],
      "line_ranges": [],
      "summary": null,
      "dependencies": []
    }
  ],
  "token_estimate": 1200,
  "truncated": false
}
```

ContextPack không chứa source tùy tiện ngoài scope request. Nội dung source nếu cần phải được đọc qua FileService.

## 6.3. Retrieval flow

```text
1. Nhận project_id + path/symbol query.
2. Kiểm tra path policy và secret-path policy.
3. Đọc index metadata trong project scope.
4. Tìm file/symbol candidate.
5. Kiểm tra index version.
6. Đọc source qua FileService.
7. Tính/kiểm tra checksum hiện tại.
8. Nếu checksum lệch, trả ContextStale thay vì context cũ.
9. Mở rộng dependency/caller/test theo budget.
10. Tính token estimate.
11. Cắt context deterministic nếu vượt budget.
12. Trả ContextPack kèm version/checksum evidence.
```

## 6.4. Staleness contract

Context phải bị từ chối hoặc đánh dấu stale khi:

```text
index_version không còn published/current
file checksum khác index checksum
symbol content checksum khác source
edge dependency đã stale
project scope không khớp
```

Không tự động dùng graph stale để cho phép edit.

## 6.5. Secret-path và filesystem policy

Context layer phải kết hợp với FileService policy:

```text
không đọc path ngoài project root
không đọc protected metadata ngoài policy
không đưa secret path vào ContextPack
không bypass expected checksum
```

Các path secret nên được cấu hình rõ ràng, không hard-code rải rác trong handler.

## 6.6. Token budget

Chọn budget theo request hoặc role:

```text
default: 12_000
reviewer: 30_000
builder: 40_000
```

Cách tính ban đầu có thể là:

```text
token_estimate = ceil(character_count / 4)
```

Yêu cầu:

```text
output không vượt budget
truncation deterministic
giữ root file/symbol trước dependency phụ
ghi rõ truncated và reason
```

Chưa thêm embedding hoặc LLM summary trong R16. Summary vẫn lấy từ documentation source theo contract hiện tại.

## 6.7. API/CLI đề xuất

Read API:

```http
GET /api/projects/{id}/context?path=src/auth/service.rs
GET /api/projects/{id}/context?symbol=AuthService::login
```

Nếu cần mutation/rebuild context, phải qua Admin policy; read context không được bypass auth.

CLI chỉ gọi service dùng chung:

```bash
forgerust project context show \
  --project-id 3 \
  --path src/auth/service.rs \
  --max-tokens 12000
```

## 6.8. Tests

```text
tests/r16_context_pack.rs
tests/r16_context_staleness.rs
tests/r16_context_security.rs
tests/r16_context_budget.rs
```

Bắt buộc:

```text
context_returns_current_checksum
context_rejects_stale_checksum
context_rejects_cross_project_path
context_filters_secret_paths
context_includes_symbol_line_ranges
context_expands_only_current_dependencies
context_respects_token_budget
context_truncation_is_deterministic
```

## 6.9. Gate P1 Context

`PASS` khi:

```text
ContextPack có schema/version/checksum
stale source không được trả như current
secret/path policy pass
budget pass
project scope pass
API/CLI đều gọi shared service
```

Nếu Context Engine chưa được yêu cầu trong release runtime hiện tại, có thể đánh dấu `DEFERRED`, nhưng phải ghi rõ lý do; không gọi parity `PASS` khi chưa có implementation/test.

---

# 7. P1 — Cross-language semantic resolution

## 7.1. Mục tiêu

Sau khi Rust semantic correctness ổn định, mở rộng resolution cho JS/TS/PHP/CSS theo từng capability, không đánh dấu toàn bộ ngôn ngữ hoàn thành chỉ vì parser extract được syntax facts.

Phân biệt rõ:

```text
syntax extraction
semantic candidate
resolved graph edge
```

## 7.2. JavaScript/TypeScript

### Path resolution

Hỗ trợ theo thứ tự deterministic:

```text
exact path
path + extension
path/index + extension
package/module export nếu có evidence
```

Extensions tối thiểu:

```text
.js .mjs .cjs .jsx
.ts .tsx
```

### Cần bổ sung

```text
extensionless import
index.js/index.ts resolution
tsconfig paths/aliases
re-export/export-all
named import binding
default import binding
namespace import binding
```

Không resolve package/external module nếu không có project-local file evidence; edge vẫn có thể lưu `unsupported` hoặc `unresolved` với reason phù hợp.

### Calls

Phân biệt:

```text
local function call
imported function call
member/method call
unknown receiver
```

Member call không được resolve chính xác nếu thiếu type/binding evidence.

## 7.3. PHP

Bổ sung theo từng bước:

```text
namespace declaration
use alias
fully qualified class/function name
require/include relative file
class method/static call
```

Target không resolve được phải giữ broken/evidence, không đoán theo basename.

## 7.4. CSS

CSS chủ yếu là dependency/import graph:

```text
@import relative path
url(...) nếu thuộc source scope và policy cho phép
```

Không biến asset URL hoặc external URL thành local resolved edge nếu không có file evidence.

## 7.5. Test fixtures

Tạo fixture theo ngôn ngữ:

```text
tests/fixtures/semantic_r16/
├── rust/
├── javascript/
├── typescript/
├── php/
└── css/
```

Mỗi fixture cần có:

```text
source files
expected symbols
expected candidate edges
expected resolved edges
expected broken/unsupported edges
expected checksum/version
```

Tests:

```text
tests/r16_rust_semantic.rs
tests/r16_javascript_semantic.rs
tests/r16_typescript_semantic.rs
tests/r16_php_semantic.rs
tests/r16_css_dependency.rs
```

## 7.6. Gate cross-language

Không dùng một nhãn `PASS` chung. Report riêng:

```text
Rust semantic resolution       PASS/PARTIAL
JavaScript path/binding        PASS/PARTIAL
TypeScript alias/re-export     PASS/PARTIAL
PHP namespace/include          PASS/PARTIAL
CSS dependency                 PASS/PARTIAL
```

Một capability chỉ `PASS` khi có:

```text
positive fixture
negative/ambiguous fixture
cross-project negative case
stale/checksum case
API hoặc repository evidence
```

---

# 8. Thứ tự triển khai R16

Không triển khai Context Engine hoặc mở rộng cross-language trước khi contract semantic ổn định.

```text
1. Chốt resolution_status/reason/confidence/API field.
2. Bổ sung dynamic dispatch detection và static receiver regression.
3. Sửa candidate invalidation cho source change và target lifecycle.
4. Thêm candidate lifecycle integration tests.
5. Tạo graph trace fixture nhiều file.
6. Bổ sung trace budget/timeout seam deterministic.
7. Thêm năm trace-limit production API tests.
8. Chạy R14/R15 regression và full validation.
9. Thiết kế ContextPack/context service contract.
10. Implement checksum/version/stale guard.
11. Implement secret-path và token budget.
12. Thêm Context API/CLI nếu release scope yêu cầu.
13. Mở rộng JS/TS path/binding resolution.
14. Mở rộng PHP namespace/include.
15. Hoàn thiện CSS dependency.
16. Chạy full validation và cập nhật R16 report.
```

---

# 9. Phân chia commit đề xuất

Các commit nên nhỏ, có thể review và rollback độc lập:

```text
1. test: add R16 resolution contract fixtures
2. fix: classify Rust dynamic dispatch safely
3. fix: invalidate stale ambiguous candidates
4. test: cover candidate source and target lifecycle
5. feat: add deterministic graph trace budget seam
6. test: cover production graph trace limits
7. feat: add checksum-verified context pack service
8. test: cover context staleness/security/budget
9. feat: resolve JavaScript and TypeScript local bindings
10. feat: resolve PHP namespace and include edges
11. test: cover cross-language semantic resolution
12. docs: publish R16 acceptance report
```

Không commit generated database, project data thật hoặc secrets.

---

# 10. Validation và operational smoke

## 10.1. Local validation

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast
```

Test riêng sau khi có file:

```bash
cargo test --test r16_semantic_contract
cargo test --test r16_candidate_source_change
cargo test --test r16_candidate_target_lifecycle
cargo test --test r16_dynamic_dispatch_api
cargo test --test r16_trace_limits
cargo test --test r16_context_pack
cargo test --test r16_context_staleness
cargo test --test r16_context_security
cargo test --test r16_context_budget
cargo test --test r16_rust_semantic
cargo test --test r16_javascript_semantic
cargo test --test r16_typescript_semantic
cargo test --test r16_php_semantic
cargo test --test r16_css_dependency
```

Migration up/down phải chạy trên database cô lập. Test `ignored` không được tính là pass nếu chưa chạy bằng `R6_ISOLATED_DATABASE_URL` hoặc cơ chế cô lập tương đương.

## 10.2. Project 10

Chỉ rebuild project 10 khi production code ảnh hưởng:

```text
resolver
repository
worker
trace API
context service
migration/schema
parser
```

Không cần rebuild nếu chỉ thay:

```text
fixture test
assertion test
report/documentation
isolated test harness không đổi behavior
```

Nếu rebuild:

```text
1. Kiểm tra worker hiện tại.
2. Dừng worker graceful nếu cần.
3. Chạy rebuild bằng CLI chính thức.
4. Theo dõi index/reconciliation jobs.
5. Kiểm tra failed jobs mới, không xóa history cũ.
6. Kiểm tra index/graph version và checksum.
7. Gọi API index/graph kiểm tra stale/exact filtering.
8. Deactivate worker graceful.
```

---

# 11. Bảng release gate R16

| Gate | Bằng chứng bắt buộc | Trạng thái ban đầu |
|---|---|---|
| Resolution contract | DB/API field thống nhất | PENDING |
| Dynamic dispatch | Không false-positive, reason đúng | PENDING |
| Candidate source lifecycle | Add/remove/no orphan | PENDING |
| Candidate target lifecycle | Delete/recreate/signature change | PENDING |
| Ambiguous invalidation | Candidate stale/reconcile đúng | PENDING |
| Trace max_depth | Production API response | PENDING |
| Trace max_nodes | Production API response | PENDING |
| Trace max_edges | Production API response | PENDING |
| Trace max_files | Production API response | PENDING |
| Trace timeout | Controlled production response | PENDING |
| Context checksum guard | Stale source bị chặn | PENDING |
| Context security | Root/secret/project scope | PENDING |
| Context budget | Bound và truncation deterministic | PENDING |
| Rust semantic | Positive + negative fixtures | PENDING |
| JS/TS semantic | Path/binding/alias evidence | PENDING |
| PHP semantic | Namespace/include evidence | PENDING |
| CSS dependency | Local import evidence | PENDING |
| Full validation | Không có failure chưa phân loại | PENDING |
| Regression | R14/R15 suites pass | PENDING |
| Operational smoke | Chỉ khi production code đổi | PENDING |

---

# 12. Definition of Done R16

## Semantic correctness

- Resolution contract chỉ có một tên field reason chính thức.
- Dynamic dispatch không false-positive.
- Static typed receiver vẫn resolve.
- Candidate source/target lifecycle không orphan/duplicate.
- Target delete/recreate giữ evidence và không auto-link sai.
- Cross-project resolution bị từ chối.

## Trace

- Production fixture có exact resolved edges.
- Năm giới hạn có response thực tế.
- Không vượt node/edge/file/depth bound.
- Timeout deterministic.
- Stale/ambiguous/unresolved không lọt vào exact mặc định.

## Context Engine

- ContextPack có schema, project, index version và checksum.
- Source stale bị phát hiện trước khi trả evidence.
- FileService/path/RBAC/secret policy được áp dụng.
- Token budget có giới hạn và truncation deterministic.
- Context service không query source hoặc graph ngoài project scope.

## Cross-language

- Mỗi ngôn ngữ có fixture positive và negative.
- Unsupported/ambiguous relation được giữ evidence rõ ràng.
- Không gọi parser extraction là semantic resolution.
- Mỗi capability được report riêng PASS/PARTIAL.

## Validation

- `cargo fmt --check` pass.
- `cargo check --all-targets` pass.
- Full test pass hoặc mọi failure đã phân loại.
- Migration isolated evidence rõ ràng.
- Project smoke pass nếu production path thay đổi.
- Không có source mutation ngoài fixture/plan.

---

# 13. Release decision

## PASS

```text
P0 semantic correctness PASS
P0 graph trace PASS
Context Engine parity PASS hoặc được release scope chấp thuận DEFERRED có lý do
Cross-language capabilities có report riêng và không có false-positive nghiêm trọng
Full validation PASS
Regression PASS
```

## PARTIAL

```text
Index/worker/graph foundation hoạt động,
nhưng còn thiếu một hoặc nhiều integration evidence của semantic,
trace, context hoặc cross-language.
```

## BLOCKED

```text
Có false-positive resolution,
candidate orphan/duplicate,
cross-project leak,
trace vượt bound,
stale source được trả như current,
secret/path escape,
hoặc regression chưa được giải thích.
```

R16 chỉ được gọi `PASS` khi có report kết quả thực tế kèm:

```text
command
fixture
expected
actual
DB/API evidence
root cause của failure nếu có
release decision
```

Không dùng exit code của worker hoặc số lượng job completed để thay thế semantic/API acceptance.

## Kết luận

R16 nên triển khai theo thứ tự:

```text
semantic correctness
  -> trace acceptance
  -> Context Engine parity
  -> cross-language resolution
```

Thứ tự này bảo đảm lớp sau chỉ sử dụng graph đã có contract và revision guard rõ ràng. Mọi phần chưa có test production-path phải giữ `PENDING` hoặc `PARTIAL`, không nâng trạng thái chỉ dựa trên implementation tồn tại.
