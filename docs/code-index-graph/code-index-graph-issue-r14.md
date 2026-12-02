# Hướng dẫn hoàn tất Candidate Lifecycle, Dynamic Reason và Trace Limits — R14

> R14 được xây dựng từ báo cáo:
>
> [`docs/code-index-graph-issue-r13-rp.md`](code-index-graph-issue-r13-rp.md)
>
> R13 đã xác nhận Candidate API cơ bản, ambiguous evidence, regression và operational baseline. R13 vẫn `PARTIAL` vì chưa có bằng chứng đầy đủ cho candidate lifecycle, cross-project negative riêng, dynamic dispatch reason API và trace limits qua Graph API thật.

## 1. Trạng thái sau R13

### Đã đạt

```text
Candidate API production path: PASS
Ambiguous candidates >= 2: PASS nền
Rank/evidence: PASS nền
Ambiguous exact filter: PASS nền
R9/R12 regression: PASS
Worker/reconciliation baseline: PASS
Project 10 state: stopped/ready
```

### Còn thiếu

```text
Candidate lifecycle re-index/source-change/delete/recreate: PARTIAL
Candidate cross-project negative riêng: PARTIAL
Dynamic dispatch reason API: PARTIAL
Trace max_depth: PENDING
Trace max_nodes: PENDING
Trace max_edges: PENDING
Trace max_files: PENDING
Trace timeout: PENDING
Migration ignored test: chưa được tính PASS nếu chưa chạy isolated
```

R14 không mở rộng semantic resolver mới. R14 chỉ đóng các acceptance gate còn thiếu bằng integration evidence thật.

## 2. Mục tiêu R14

R14 phải chứng minh:

```text
1. Candidate lifecycle không duplicate/orphan.
2. Source change thay candidate đúng.
3. Target delete/recreate không auto-link sai.
4. Candidate API không cross-project bằng negative test riêng.
5. Dynamic dispatch trả đúng status/reason qua API.
6. Trace production API enforce đủ năm limits.
7. Migration test ignored được chạy isolated hoặc được phân loại rõ.
8. Full regression không lỗi.
```

## 3. Quy tắc nghiệm thu

### 3.1. Production path

Mọi test semantic phải đi qua:

```text
fixture source
  -> FileService/parser
  -> index repository
  -> reconciliation service
  -> router/API
```

Không insert trực tiếp candidate/edge để giả lập kết quả cuối.

### 3.2. Không tính code path là PASS

Trace có bounds trong code chưa đủ. Mỗi limit phải có:

```text
request
observed response
truncated=true
truncation_reason đúng
bound invariant
```

### 3.3. Tách fixture và project 10

```text
fixture project -> candidate lifecycle/dynamic/trace acceptance
project 10      -> operational smoke/version/checksum/worker safety
```

Không dùng project 10 để tạo expected trace graph nếu exact edges không đủ deterministic.

---

# 4. P0 — Candidate lifecycle đầy đủ

## 4.1. Re-index cùng source

Tạo ambiguous fixture qua production path, ghi:

```text
edge_id
candidate ids/count
rank/reason
resolution status
source checksum
```

Chạy re-index cùng source/checksum.

Expected:

```text
candidate count không tăng;
không duplicate candidate;
rank/reason ổn định;
không orphan candidate;
source/graph version hợp lệ.
```

Kiểm tra orphan bằng repository query phù hợp với từng `edge_type`. Không dùng một foreign key join sai bảng cho mọi relation.

## 4.2. Source change

Sửa source để:

```text
- bỏ một candidate;
- thêm một candidate;
- đổi import/binding;
```

Chạy index/reconcile lại.

Expected:

```text
candidate cũ của edge nguồn bị replace;
candidate mới được ghi;
không orphan;
checksum source mới được ghi;
status/reason cập nhật.
```

## 4.3. Target delete

```text
1. Tạo ambiguous candidates.
2. Xóa target qua FileService/service chính thức.
3. Xử lý delete index job.
4. Chạy reconciliation.
```

Expected:

```text
target_path_snapshot được giữ;
target_symbol_key_snapshot được giữ;
target_sha256_snapshot được giữ;
edge chuyển stale/unresolved;
candidate cũ không được trả như exact;
affected source/reconcile job được enqueue.
```

## 4.4. Target recreate

Tạo lại target cùng path/name nhưng checksum mới.

Expected:

```text
edge cũ không tự resolved chỉ vì path/name trùng;
phải chạy re-resolution;
checksum target mới được ghi;
status mới dựa trên evidence hiện tại.
```

## 4.5. Lifecycle API

Sau từng trạng thái gọi:

```http
GET /api/projects/{id}/graph/candidates/{relation}/{edge_id}
```

Kiểm tra:

```text
HTTP status đúng;
candidate count đúng;
snapshot đúng;
status/reason/version đúng;
candidate cũ không còn sau replace.
```

## 4.6. Lifecycle acceptance tests

Tạo test riêng:

```text
tests/r14_candidate_lifecycle.rs
```

Tối thiểu:

```text
candidate_reindex_same_source_is_idempotent
candidate_source_change_replaces_rows
candidate_target_delete_preserves_snapshot
candidate_target_recreate_requires_reresolution
candidate_lifecycle_has_no_orphans
```

---

# 5. P0 — Candidate cross-project negative test

## 5.1. Kịch bản

```text
1. Tạo project A và project B.
2. Mỗi project có một ambiguous edge/candidate.
3. Lấy edge_id của B.
4. Gọi Candidate API trong route/context của A.
5. Gọi API đúng project B để đối chiếu.
```

Expected:

```text
A không đọc được candidate B;
A không lộ path/symbol/checksum B;
B đọc được candidate B;
project_id response khớp route.
```

Response có thể là `404` hoặc empty result theo contract hiện tại, nhưng không được leak dữ liệu.

## 5.2. Edge ID đoán được

Nếu ID là numeric/autoincrement, vẫn phải chặn:

```text
GET /api/projects/A/graph/candidates/calls/{edge_id_cua_B}
```

## 5.3. Project ID override

Nếu query/body chứa `project_id`:

```text
route/context project_id phải thắng;
query/body không được override scope.
```

Tạo test:

```text
candidate_api_cross_project_edge_id_isolated
candidate_api_route_scope_cannot_be_overridden
```

---

# 6. P0 — Dynamic dispatch reason API

## 6.1. Fixture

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

Index/reconcile qua production path.

## 6.2. Database assertion

Edge của `repo.find()` phải có:

```text
caller = call
status = ambiguous hoặc unresolved
resolution_reason = dynamic_dispatch hoặc missing_type_evidence
confidence = low nếu contract có confidence
target_symbol_id không tùy ý trỏ First/Second
```

Nếu resolver thu thập candidates:

```text
candidate count >= 2
```

Nếu chưa thu thập candidates, reason vẫn phải được ghi rõ; `target_id = NULL` đơn lẻ không đủ.

## 6.3. API assertion

Gọi:

```http
GET /api/projects/{id}/graph/callees
POST /api/projects/{id}/graph/trace
```

Expected:

```text
exact default không trả dynamic edge;
include_unresolved/include_ambiguous trả edge nếu contract hỗ trợ;
resolution_reason đúng;
confidence/status/version có mặt.
```

Tạo test:

```text
dynamic_dispatch_api_exposes_reason
 dynamic_dispatch_is_excluded_from_exact_results
```

## 6.4. Static receiver regression

Giữ đối chứng:

```rust
pub fn static_call(repo: &UserRepository) {
    repo.find();
}
```

Expected:

```text
typed static receiver = resolved
trait object receiver = ambiguous/unresolved
```

---

# 7. P0 — Production Graph API trace fixture

## 7.1. Fixture nhiều file

Tạo source fixture:

```text
tests/fixtures/graph/trace_r14/
├── src/root.rs
├── src/node_1.rs
├── src/node_2.rs
├── src/node_3.rs
├── src/node_4.rs
├── src/branch_1.rs
├── src/branch_2.rs
└── src/branch_3.rs
```

Expected graph:

```text
root -> node_1 -> node_2 -> node_3 -> node_4
root -> branch_1
root -> branch_2
root -> branch_3
```

Tất cả edge dùng cho exact trace phải được `resolved`.

## 7.2. Production path bắt buộc

Test phải:

```text
index fixture
reconcile fixture
khởi tạo router/service thật
gọi Graph API thật
parse response
assert nodes/edges/truncated/reason
```

Không mock handler response.

## 7.3. `max_depth`

```text
request max_depth = 1
```

Expected:

```json
{
  "truncated": true,
  "truncation_reason": "max_depth"
}
```

Assert không có node vượt depth.

## 7.4. `max_nodes`

```text
request max_nodes = 2
```

Expected:

```text
nodes <= 2
truncated = true
reason = max_nodes
không duplicate node
```

## 7.5. `max_edges`

```text
request max_edges = 2
```

Expected:

```text
edges <= 2
truncated = true
reason = max_edges
```

## 7.6. `max_files`

```text
request max_files = 2
```

Expected:

```text
files <= 2
truncated = true
reason = max_files
```

## 7.7. Controlled timeout

Không dùng timeout cực nhỏ phụ thuộc tốc độ máy. Dùng:

```text
controlled traversal delay/test seam
hoặc threshold ổn định trong CI
```

Expected:

```json
{
  "truncated": true,
  "truncation_reason": "timeout"
}
```

Nếu implementation không thể tạo timeout deterministic, phải bổ sung cancellation/clock seam trước khi viết test.

## 7.8. Trace invariants

Mỗi test kiểm tra:

```text
nodes <= max_nodes
edges <= max_edges
files <= max_files
depth <= max_depth
node/edge không duplicate
không cross-project
ambiguous/stale/unresolved không exact mặc định
```

Tạo test:

```text
trace_max_depth_production_api
trace_max_nodes_production_api
trace_max_edges_production_api
trace_max_files_production_api
trace_timeout_production_api
```

---

# 8. P1 — Migration ignored test

R13 ghi migration test còn `ignored`. R14 phải xử lý rõ:

## 8.1. Chạy isolated

Dùng MariaDB test riêng:

```text
migration up
verify schema/foreign keys
seed minimal data
migration down tới revision cần kiểm tra
verify state
migration up lại
verify data legacy/metadata
```

## 8.2. Report

Không tính ignored là PASS. Ghi:

```text
migration test executed: yes/no
passed/failed
DB instance
revision range
```

Nếu không thể chạy do environment:

```text
trạng thái = BLOCKED hoặc PARTIAL
lý do rõ ràng
```

---

# 9. Full validation và regression

Chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast
```

Chạy riêng:

```bash
cargo test --test r12_candidate_api
cargo test --test r13_candidate_lifecycle
cargo test --test r14_candidate_lifecycle
cargo test --test r14_dynamic_dispatch
cargo test --test r14_trace_limits
cargo test --test graph_reconciliation
cargo test --test projects_api
cargo test --test worker_watcher
```

Nếu test migration được ignored trong suite:

```text
chạy riêng bằng MariaDB test;
ghi output;
không tính ignored là PASS.
```

Report phải có:

```text
passed
failed
ignored
candidate lifecycle tests
dynamic dispatch tests
trace tests
migration test
```

---

# 10. Có cần rebuild project 10 không?

## Không cần rebuild nếu chỉ thay đổi

```text
- fixture/test;
- integration assertion;
- test seam không ảnh hưởng production behavior;
- migration test trên database riêng.
```

## Phải rebuild nếu thay đổi

```text
- candidate lifecycle production repository;
- dynamic dispatch production resolver/API;
- trace traversal/API production code;
- migration/schema dùng runtime;
- worker/reconciliation production path.
```

Nếu phải rebuild:

```text
1. Kiểm tra worker project 10.
2. Dừng worker nếu đang chạy.
3. Chạy rebuild chính thức.
4. Activate worker.
5. Theo dõi index/reconciliation queue.
6. Kiểm tra failed jobs mới.
7. Kiểm tra index/graph version và API.
8. Deactivate worker graceful.
```

Không xóa failed history cũ.

---

# 11. Bảng nghiệm thu R14

| Gate | Bằng chứng | Trạng thái |
|---|---|---|
| Candidate re-index same source | không duplicate/orphan | pending |
| Candidate source change | replace đúng | pending |
| Candidate target delete | snapshot/stale/re-resolve | pending |
| Candidate target recreate | không auto-link sai | pending |
| Candidate cross-project | negative API test | pending |
| Dynamic status/reason | DB/API assertion | pending |
| Dynamic exact filter | không exact mặc định | pending |
| Trace max_depth | production response | pending |
| Trace max_nodes | production response | pending |
| Trace max_edges | production response | pending |
| Trace max_files | production response | pending |
| Trace timeout | controlled response | pending |
| Migration up/down | isolated DB output | pending |
| Full validation | 0 failure chưa phân loại | pending |
| R13 regression | suite pass | pending |
| Project 10 | chỉ chạy nếu production code đổi | pending |

Chỉ chuyển `pending -> PASS` khi có output thực tế.

## 12. Definition of Done R14

### Candidate lifecycle

- Re-index cùng source idempotent.
- Source change thay candidate đúng.
- Target delete/recreate giữ snapshot và không auto-link sai.
- Không orphan/duplicate candidate.
- Cross-project negative test pass.

### Dynamic dispatch

- Trait object có status/reason đúng.
- API trả `dynamic_dispatch` hoặc reason contract đã chốt.
- Exact default không trả dynamic edge.
- Static typed receiver regression pass.

### Trace

- Production Graph API fixture được tạo qua parser/repository/reconciliation.
- Năm limit đều trả `truncated` đúng reason.
- Không vượt bound, duplicate hoặc cross-project.

### Validation

- Full validation pass.
- R13 regression pass.
- Migration test isolated pass hoặc limitation được phê duyệt.
- Nếu production code đổi, project 10 smoke pass.
- Source safety pass.

## 13. Release gate R14

### PASS

```text
Candidate lifecycle PASS
Candidate cross-project PASS
Dynamic status/reason PASS
Trace depth/nodes/edges/files/timeout PASS
Migration evidence PASS
Full validation PASS
R13 regression PASS
Project 10 smoke PASS nếu production code thay đổi
```

### PARTIAL

```text
Operational pipeline PASS nhưng còn một gate Candidate/Dynamic/Trace/Migration thiếu evidence.
```

### BLOCKED

```text
Có candidate orphan/duplicate nghiêm trọng, cross-project leak, dynamic false-positive, trace vượt limit, migration không an toàn, regression hoặc source mutation ngoài ý muốn.
```

## 14. Thứ tự thực hiện R14

```text
1. Candidate lifecycle re-index cùng source.
2. Candidate lifecycle source change.
3. Candidate target delete/recreate.
4. Candidate cross-project negative test.
5. Dynamic dispatch DB/API status-reason test.
6. Static receiver regression test.
7. Tạo production trace chain/fan-out fixture.
8. Test max_depth.
9. Test max_nodes.
10. Test max_edges.
11. Test max_files.
12. Test controlled timeout.
13. Chạy migration test isolated.
14. Chạy full validation và R13 regression.
15. Nếu production code đổi, rebuild project 10.
16. Cập nhật report và release decision.
```

## Kết luận

R13 đã giữ Candidate API và regression ổn định nhưng chưa đóng lifecycle, dynamic reason và trace limits. R14 phải hoàn tất các gate này bằng evidence production-path:

```text
candidate lifecycle + cross-project
  + dynamic dispatch status/reason
  + production Graph API trace limits
  + migration evidence
```

Không mở phase mới trước khi bảng nghiệm thu R14 có output thực tế và mọi gate được phân loại trung thực là `PASS`, `PARTIAL` hoặc `BLOCKED`.
