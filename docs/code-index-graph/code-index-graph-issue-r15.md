# Hướng dẫn đóng các gate còn thiếu Code Index/Code Graph — R15

> R15 được xây dựng từ báo cáo:
>
> [`docs/code-index-graph-issue-r14-rp.md`](code-index-graph-issue-r14-rp.md)
>
> R14 đã đạt candidate idempotency, cross-project isolation, migration isolated, full validation và regression. R14 vẫn `PARTIAL` vì còn thiếu:
>
> - Candidate source-change lifecycle.
> - Candidate target delete/recreate lifecycle.
> - Dynamic dispatch `resolution_reason` API assertion.
> - Production Graph API trace-limit fixture cho năm giới hạn.

R15 chỉ tập trung đóng bốn nhóm gate này. Không mở thêm semantic scope mới trước khi có kết quả nghiệm thu rõ ràng.

## 1. Baseline R14

### Đã đạt

```text
Candidate re-index same source: PASS
Candidate count/idempotency: PASS
Candidate cross-project: PASS
Migration isolated up/down: PASS
Full validation: PASS, 0 failed
R13 regression: PASS
Project 10 baseline vẫn ready/stopped
```

### Chưa đạt

```text
Candidate source change: PENDING
Candidate target delete/recreate: PENDING
Dynamic status/reason API: PARTIAL
Trace max_depth: PENDING
Trace max_nodes: PENDING
Trace max_edges: PENDING
Trace max_files: PENDING
Trace timeout: PENDING
```

## 2. Mục tiêu R15

R15 phải tạo evidence production-path cho:

```text
1. Candidate thay đổi đúng sau source change.
2. Target delete/recreate chuyển stale và re-resolve đúng.
3. Dynamic dispatch trả status/reason qua API.
4. Trace API thật trả truncated đúng từng limit.
5. Full validation không regression.
6. Chỉ rebuild project 10 nếu production code thay đổi.
```

## 3. Quy tắc thực hiện

### 3.1. Production path

Test bắt buộc đi qua:

```text
fixture source
  -> FileService
  -> parser
  -> index repository
  -> reconciliation service
  -> router/API
```

Không insert trực tiếp edge/candidate/truncated response để giả lập kết quả.

### 3.2. Fixture deterministic

Mỗi test phải có:

```text
source fixture
expected edge/candidate/status
expected checksum/version
observed API/DB output
```

### 3.3. Project 10 chỉ dùng operational smoke

Project 10 dùng để kiểm tra:

```text
rebuild
worker
queue
version
checksum
source safety
```

Không dùng project 10 để chứng minh trace limits hoặc expected semantic graph khi exact edges không đủ deterministic.

---

# 4. P0 — Candidate source-change lifecycle

## 4.1. Baseline ambiguous fixture

Tạo ambiguous source và index/reconcile qua production path. Ghi:

```text
edge_id
candidate count
candidate ids/rank/reason
source checksum
resolution status
index_version
graph_version
```

## 4.2. Bỏ một candidate

Thay source để một import/binding/candidate không còn tồn tại.

Chạy:

```text
FileService write/update
index job
worker/index projection
reconciliation job
```

Expected:

```text
candidate cũ bị xóa/thay thế;
candidate count giảm đúng;
không orphan candidate;
source checksum mới;
edge status/reason cập nhật;
API không trả candidate cũ.
```

## 4.3. Thêm một candidate

Thay source để candidate mới xuất hiện.

Expected:

```text
candidate count tăng đúng;
candidate mới có target path/symbol;
rank deterministic;
edge status ambiguous/resolved đúng evidence;
không duplicate candidate cũ.
```

## 4.4. Lifecycle query

Sau source change gọi:

```http
GET /api/projects/{id}/graph/candidates/{relation}/{edge_id}
```

Kiểm tra:

```text
HTTP status đúng
count đúng
rank/reason đúng
source checksum mới
index/graph version mới
candidate cũ không còn
```

## 4.5. Test bắt buộc

Tạo hoặc hoàn thiện:

```text
tests/r15_candidate_source_change.rs
```

Tests:

```text
candidate_source_change_removes_old_candidate
candidate_source_change_adds_new_candidate
candidate_source_change_has_no_orphans
candidate_api_returns_current_candidates_only
```

---

# 5. P0 — Candidate target delete/recreate lifecycle

## 5.1. Target delete

```text
1. Tạo source edge/candidate tới target.
2. Ghi target path/symbol/checksum snapshot.
3. Xóa target qua FileService/service chính thức.
4. Xử lý delete index job.
5. Chạy reconciliation.
```

Expected:

```text
target_path_snapshot vẫn tồn tại;
target_symbol_key_snapshot vẫn tồn tại;
target_sha256_snapshot là checksum cũ;
edge chuyển stale/unresolved;
candidate cũ không xuất hiện trong exact API;
affected source/reconciliation job được enqueue.
```

## 5.2. Target recreate cùng path/name

Tạo lại target cùng path/name nhưng nội dung/checksum mới.

Expected:

```text
edge cũ không tự resolved chỉ vì path/name trùng;
phải qua reconciliation mới;
target_sha256 mới được ghi;
status dựa trên binding/evidence hiện tại.
```

## 5.3. Target change signature/export

Thay đổi target:

```text
- đổi symbol name;
- đổi signature;
- bỏ export;
- thay module path.
```

Expected:

```text
reverse dependents được queue;
edge stale trước khi resolve mới;
importer/caller/reference/test được re-resolve;
không tự trỏ sang symbol gần tên.
```

## 5.4. Tests

Tạo:

```text
tests/r15_candidate_target_lifecycle.rs
```

Tests:

```text
candidate_target_delete_preserves_snapshot
candidate_target_recreate_requires_reconciliation
candidate_signature_change_invalidates_dependents
candidate_target_delete_has_no_exact_edge
```

---

# 6. P0 — Dynamic dispatch reason API

## 6.1. Fixture trait object

```rust
pub trait Repository {
    fn find(&self);
}

pub struct FirstRepository;
pub struct SecondRepository;

impl Repository for FirstRepository {
    fn find(&self) {}
}

impl Repository for SecondRepository {
    fn find(&self) {}
}

pub fn call(repo: &dyn Repository) {
    repo.find();
}
```

Index/reconcile bằng production path.

## 6.2. Database assertion

Edge của `repo.find()` phải có:

```text
caller = call
status = ambiguous hoặc unresolved
resolution_reason = dynamic_dispatch hoặc missing_type_evidence
confidence = low nếu có
target_symbol_id không trỏ tùy ý implementation
```

Nếu có candidate:

```text
candidate count >= 2
```

## 6.3. API assertion

Gọi:

```http
GET /api/projects/{id}/graph/callees
POST /api/projects/{id}/graph/trace
```

với filter opt-in phù hợp.

Expected:

```text
exact default không trả dynamic edge;
include_unresolved/include_ambiguous trả edge nếu contract hỗ trợ;
resolution_reason đúng;
status/confidence/version/checksum có mặt.
```

Tạo:

```text
tests/r15_dynamic_dispatch_api.rs
```

Tests:

```text
dynamic_dispatch_api_exposes_reason
dynamic_dispatch_excluded_from_exact_results
static_typed_receiver_remains_resolved
```

Nếu API hiện không trả `resolution_reason`, phải bổ sung DTO/query trước khi test. Không sửa assertion để bỏ qua reason.

---

# 7. P0 — Production Graph API trace fixture

## 7.1. Tạo graph nhiều file

Fixture:

```text
tests/fixtures/graph/trace_r15/
├── src/root.rs
├── src/node_1.rs
├── src/node_2.rs
├── src/node_3.rs
├── src/node_4.rs
├── src/branch_1.rs
├── src/branch_2.rs
└── src/branch_3.rs
```

Expected exact graph:

```text
root -> node_1 -> node_2 -> node_3 -> node_4
root -> branch_1
root -> branch_2
root -> branch_3
```

Tất cả outgoing edge dùng cho trace phải được production resolver đánh dấu `resolved`.

## 7.2. Production API path

Test phải:

```text
index fixture
reconcile fixture
start router/service thật
gọi API trace thật
parse response
assert nodes/edges/truncated/reason
```

Không mock handler hoặc trả JSON giả.

## 7.3. max_depth

```text
max_depth = 1
```

Expected:

```json
{
  "truncated": true,
  "truncation_reason": "max_depth"
}
```

Không trả node vượt depth.

## 7.4. max_nodes

```text
max_nodes = 2
```

Expected:

```text
nodes <= 2
truncated = true
reason = max_nodes
node không duplicate
```

## 7.5. max_edges

```text
max_edges = 2
```

Expected:

```text
edges <= 2
truncated = true
reason = max_edges
```

## 7.6. max_files

```text
max_files = 2
```

Expected:

```text
files <= 2
truncated = true
reason = max_files
```

## 7.7. timeout

Dùng controlled traversal delay hoặc clock/cancellation seam. Không dùng timeout cực nhỏ phụ thuộc tốc độ máy.

Expected:

```json
{
  "truncated": true,
  "truncation_reason": "timeout"
}
```

Nếu API không thể tạo timeout deterministic, phải bổ sung seam trước khi đóng gate.

## 7.8. Trace invariants

Mỗi response phải bảo đảm:

```text
nodes <= max_nodes
edges <= max_edges
files <= max_files
depth <= max_depth
không duplicate node/edge
không cross-project
ambiguous/stale/unresolved không exact mặc định
```

Tests:

```text
trace_max_depth_production_api
trace_max_nodes_production_api
trace_max_edges_production_api
trace_max_files_production_api
trace_timeout_production_api
```

---

# 8. P1 — Migration và full validation

R14 đã pass migration isolated, vẫn giữ regression sau test mới.

## 8.1. Chạy full validation

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast
```

## 8.2. Chạy test riêng

```bash
cargo test --test r14_candidate_lifecycle
cargo test --test r15_candidate_source_change
cargo test --test r15_candidate_target_lifecycle
cargo test --test r15_dynamic_dispatch_api
cargo test --test r15_trace_limits
cargo test --test graph_reconciliation
cargo test --test projects_api
cargo test --test worker_watcher
```

Nếu có migration test `ignored`:

```text
chạy isolated bằng MariaDB test;
ghi output thực tế;
không tính ignored là PASS.
```

## 8.3. Report bắt buộc

```text
passed
failed
ignored
candidate lifecycle tests
dynamic dispatch tests
trace limit tests
migration test
```

Mọi failure phải có:

```text
path/test
expected/actual
root cause
fix hoặc limitation
```

---

# 9. Có cần rebuild project 10 không?

## Không cần rebuild nếu chỉ thay đổi

```text
- test fixture;
- integration assertions;
- test seam không ảnh hưởng production behavior;
- isolated migration test.
```

## Phải rebuild nếu thay đổi

```text
- candidate lifecycle repository/production code;
- dynamic dispatch resolver/API production code;
- trace traversal/API production code;
- migration/schema runtime;
- worker/reconciliation production path.
```

Nếu phải rebuild:

```text
1. Kiểm tra worker project 10.
2. Dừng worker nếu đang chạy.
3. Chạy rebuild CLI chính thức.
4. Activate worker.
5. Theo dõi index/reconciliation queue.
6. Kiểm tra failed jobs mới.
7. Kiểm tra index/graph version/checksum/API.
8. Deactivate worker graceful.
```

Không xóa failed history cũ.

---

# 10. Bảng nghiệm thu R15

| Gate | Bằng chứng | Trạng thái |
|---|---|---|
| Candidate source change | current candidates/API | pending |
| Candidate target delete | snapshots/stale/re-resolve | pending |
| Candidate target recreate | no auto-link | pending |
| Candidate signature/export | reverse re-resolve | pending |
| Candidate cross-project | negative API | pending |
| Dynamic DB status/reason | fixture assertion | pending |
| Dynamic API status/reason | HTTP assertion | pending |
| Dynamic exact filter | excluded by default | pending |
| Trace max_depth | production response | pending |
| Trace max_nodes | production response | pending |
| Trace max_edges | production response | pending |
| Trace max_files | production response | pending |
| Trace timeout | controlled response | pending |
| Full validation | 0 failure unclassified | pending |
| R14 regression | suite pass | pending |
| Project 10 | only if production code changed | pending |

Chỉ chuyển sang `PASS` khi có output/API evidence thực tế.

## 11. Definition of Done R15

### Candidate lifecycle

- Source change thay candidate đúng.
- Target delete giữ snapshot và stale/unresolved.
- Target recreate không auto-link sai.
- Signature/export change queue reverse dependents.
- Không orphan/duplicate candidate.
- Cross-project negative test pass.

### Dynamic dispatch

- Trait object status/reason đúng trong DB.
- API trả đúng status/reason.
- Exact default không trả dynamic edge.
- Static typed receiver regression pass.

### Trace

- Production Graph API fixture được index/reconcile thật.
- Năm limit đều có response `truncated=true` đúng reason.
- Không vượt bound, duplicate hoặc cross-project.

### Validation

- Full validation pass.
- R14 regression pass.
- Migration evidence pass.
- Nếu production code đổi, project 10 smoke pass.
- Source safety pass.

## 12. Release gate R15

### PASS

```text
Candidate source/target lifecycle PASS
Candidate cross-project PASS
Dynamic DB/API reason PASS
Trace depth/nodes/edges/files/timeout PASS
Full validation PASS
R14 regression PASS
Project 10 smoke PASS nếu production code thay đổi
```

### PARTIAL

```text
Operational pipeline PASS nhưng còn lifecycle/dynamic/trace thiếu integration evidence.
```

### BLOCKED

```text
Có candidate orphan/duplicate, cross-project leak, dynamic false-positive, trace vượt limit, regression hoặc source mutation ngoài ý muốn.
```

## 13. Thứ tự thực hiện R15

```text
1. Candidate source-change test.
2. Candidate target delete test.
3. Candidate target recreate test.
4. Candidate signature/export invalidation test.
5. Candidate cross-project negative test.
6. Dynamic DB status/reason test.
7. Dynamic API status/reason test.
8. Static receiver regression.
9. Tạo production trace chain/fan-out fixture.
10. Test max_depth.
11. Test max_nodes.
12. Test max_edges.
13. Test max_files.
14. Test controlled timeout.
15. Chạy full validation và R14 regression.
16. Nếu production code đổi, rebuild project 10.
17. Cập nhật report và release decision.
```

## Kết luận

R14 đã đóng candidate idempotency/cross-project nền và migration isolated, nhưng chưa đủ lifecycle evidence; dynamic reason API và trace limits vẫn chưa được nghiệm thu qua production API. R15 phải đóng chính xác các gate còn lại:

```text
candidate source/target lifecycle
  + dynamic dispatch status/reason API
  + production Graph API trace limits
```

Không mở phase mới trước khi các gate này có output thực tế và được phân loại rõ `PASS`, `PARTIAL` hoặc `BLOCKED`.
