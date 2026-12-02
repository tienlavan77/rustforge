# Hướng dẫn hoàn tất Trace Limits và Candidate Lifecycle — R13

> R13 được xây dựng từ báo cáo:
>
> [`docs/code-index-graph-issue-r12-rp.md`](code-index-graph-issue-r12-rp.md)
>
> R12 đã đạt Candidate API integration, full validation, regression và project 10 smoke. R12 vẫn `PARTIAL` vì còn thiếu:
>
> - Candidate lifecycle delete/re-index.
> - Candidate cross-project negative test riêng.
> - Dynamic dispatch `resolution_reason=dynamic_dispatch` API assertion.
> - Production graph fixture cho `max_depth`, `max_nodes`, `max_edges`, `max_files`, `timeout`.

## 1. Trạng thái R12

### Đã đạt

```text
Candidate API >= 2 candidates: PASS
Candidate rank/evidence: PASS một phần
Ambiguous exact filter: PASS
Full validation: PASS, 0 failed
R11 regression: PASS
Project 10 final smoke: PASS
Worker/reconciliation: PASS
Index version: 29
Graph version: 5
Metadata: ready
```

### Chưa đạt

```text
Candidate lifecycle: PENDING
Candidate cross-project negative test riêng: PENDING
Dynamic dispatch reason API: PARTIAL
Trace max_depth: PENDING
Trace max_nodes: PENDING
Trace max_edges: PENDING
Trace max_files: PENDING
Trace timeout: PENDING
```

R13 không cần mở rộng semantic resolver mới. Mục tiêu là tạo integration evidence qua production path và đóng các gate còn thiếu.

## 2. Mục tiêu R13

R13 phải chứng minh:

```text
1. Candidate không duplicate/orphan sau re-index.
2. Candidate thay đổi đúng khi source/target đổi.
3. Candidate của project A không đọc được từ project B.
4. Dynamic dispatch trả đúng resolution_reason.
5. Trace production API thật sự enforce từng limit.
6. Full validation không regression.
7. Chỉ rebuild project 10 nếu production code thay đổi.
```

## 3. Quy tắc test R13

### 3.1. Dùng production path

Test phải đi qua:

```text
fixture source
  -> FileService/parser
  -> index repository
  -> reconciliation service
  -> router/API
```

Không insert trực tiếp edge/candidate để giả lập kết quả. Có thể seed project fixture và source file qua FileService/test helper chính thức.

### 3.2. Tách fixture và project 10

```text
fixture project -> semantic/candidate/trace acceptance
project 10      -> operational smoke/version/checksum/worker safety
```

Không dùng tỷ lệ resolved của project 10 để đánh giá trace limits hoặc semantic fixture.

### 3.3. Không tính code path là PASS

Trace implementation tồn tại chưa đủ. Mỗi limit phải có request và response thực tế:

```text
input
+ observed response
+ truncated reason
+ bound invariant
```

---

# 4. P0 — Candidate lifecycle delete/re-index

## 4.1. Test re-index cùng source

Tạo ambiguous fixture và ghi baseline:

```text
edge_id
candidate ids
candidate count
rank/reason
resolution status
source checksum
```

Re-index cùng checksum/revision.

Expected:

```text
candidate count không tăng;
không có duplicate candidate;
rank/reason ổn định;
không có orphan candidate;
edge status không đổi ngoài version hợp lệ.
```

Test query orphan:

```sql
SELECT COUNT(*)
FROM code_index_edge_candidates c
LEFT JOIN code_index_calls e ON e.id = c.edge_id
WHERE e.id IS NULL;
```

Nếu candidate hỗ trợ nhiều edge type, query phải xử lý đúng type thay vì join sai bảng.

## 4.2. Test source thay đổi

Sửa fixture để:

```text
- bỏ một target candidate;
- thêm một target candidate;
- đổi import/binding;
```

Chạy file update/re-index/reconcile.

Expected:

```text
candidate cũ của edge nguồn bị replace;
candidate mới được ghi;
không orphan;
source checksum mới được ghi;
resolution status cập nhật.
```

Không chỉ update `code_index_files`; phải kiểm tra candidates/edges thực tế.

## 4.3. Test target delete

```text
1. Tạo ambiguous candidates.
2. Xóa target file qua FileService/service chính thức.
3. Xử lý delete job.
4. Chạy reconciliation.
```

Expected:

```text
target path/symbol/checksum snapshot cũ được giữ;
edge chuyển stale/unresolved phù hợp;
candidate target bị đánh dấu hoặc thay thế đúng;
reverse dependent được enqueue;
không tự nối sang symbol cùng tên khác.
```

## 4.4. Test target recreate

Sau khi xóa target, tạo lại file cùng path/tên nhưng checksum mới.

Expected:

```text
edge cũ không tự resolved chỉ vì path/name trùng;
phải qua re-resolution;
checksum target mới được ghi;
status mới phản ánh evidence hiện tại.
```

## 4.5. Test lifecycle API

Sau mỗi trạng thái gọi:

```http
GET /api/projects/{id}/graph/candidates/{relation}/{edge_id}
```

Kiểm tra:

```text
HTTP status đúng;
count đúng;
snapshot đúng;
status/reason/version đúng;
không trả candidate cũ sau replace.
```

---

# 5. P0 — Candidate cross-project negative test

R12 chỉ có scope test nền. R13 phải có test riêng cho Candidate API.

## 5.1. Kịch bản

```text
1. Tạo project A và project B.
2. Mỗi project có ambiguous edge/candidate.
3. Lấy edge_id/candidate của project B.
4. Gọi Candidate API trong context project A.
5. Gọi API đúng project B để đối chiếu.
```

Expected:

```text
A không đọc được candidate B;
A không lộ target path/symbol/checksum B;
B đọc được candidate B;
project_id trong response đúng route.
```

Response cross-scope phải theo contract hiện tại:

```text
404 hoặc empty result
```

Không trả `403` nếu API contract không dùng authorization error cho resource không tồn tại; điều quan trọng là không leak dữ liệu.

## 5.2. Test edge ID đoán được

Nếu edge ID là numeric/autoincrement:

```text
project A dùng edge_id của B
```

vẫn không được trả candidate B.

## 5.3. Test project ID override

Nếu request có body/query `project_id`:

```text
route project_id phải thắng;
body/query không được override scope;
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

Index/reconcile bằng production path.

## 6.2. Database assertion

Tìm edge chứa call trong `call`:

```text
status = ambiguous hoặc unresolved
resolution_reason = dynamic_dispatch hoặc missing_type_evidence
caller = call
target_symbol_id không tùy ý trỏ First/Second
```

Nếu resolver lưu candidates:

```text
candidate count >= 2
```

Nếu chưa lưu candidates cho dynamic dispatch:

```text
reason vẫn phải là dynamic_dispatch/missing_type_evidence
```

## 6.3. API assertion

Gọi:

```http
GET /api/projects/{id}/graph/callees
POST /api/projects/{id}/graph/trace
```

Expected:

```text
exact default không trả dynamic edge;
opt-in unresolved/ambiguous trả edge nếu API hỗ trợ;
resolution_reason đúng;
confidence đúng;
checksum/version có mặt khi contract yêu cầu.
```

## 6.4. Static receiver regression

Giữ test đối chứng:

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

# 7. P0 — Tạo production Graph API trace fixture

R12 chưa tạo fixture đủ lớn. R13 phải tạo fixture thông qua production graph builder/repository.

## 7.1. Fixture graph

Tạo source fixture nhiều file:

```text
tests/fixtures/graph/trace_r13/
├── src/root.rs
├── src/node_1.rs
├── src/node_2.rs
├── src/node_3.rs
├── src/node_4.rs
├── src/branch_1.rs
├── src/branch_2.rs
└── src/branch_3.rs
```

Graph expected:

```text
root -> node_1 -> node_2 -> node_3 -> node_4
root -> branch_1
root -> branch_2
root -> branch_3
```

Các edge cần là `resolved` để trace exact mặc định đi qua được.

## 7.2. Không mock trace response

Test phải:

```text
index fixture
reconcile fixture
gọi router/API thật
parse JSON response
assert nodes/edges/truncated/reason
```

Không tạo trực tiếp JSON expected rồi trả từ mock handler.

## 7.3. Test max_depth

Request root với depth nhỏ:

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

Assert không có node vượt depth.

## 7.4. Test max_nodes

Request:

```text
max_nodes = 2
```

Expected:

```text
nodes <= 2
truncated = true
reason = max_nodes
không duplicate node
```

## 7.5. Test max_edges

Request:

```text
max_edges = 2
```

Expected:

```text
edges <= 2
truncated = true
reason = max_edges
```

## 7.6. Test max_files

Request:

```text
max_files = 2
```

Expected:

```text
files <= 2
truncated = true
reason = max_files
```

## 7.7. Test timeout

Không dùng timeout quá thấp phụ thuộc tốc độ máy. Dùng:

```text
controlled traversal delay/test seam
hoặc timeout fixture ổn định trong CI
```

Expected:

```json
{
  "truncated": true,
  "truncation_reason": "timeout"
}
```

## 7.8. Trace invariants

Mọi test phải kiểm tra:

```text
nodes <= max_nodes
edges <= max_edges
files <= max_files
depth <= max_depth
node/edge không duplicate
không cross-project
ambiguous/stale/unresolved không exact mặc định
```

---

# 8. P1 — Full validation và regression

Chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast
```

Chạy riêng test mới:

```bash
cargo test --test r12_candidate_api
cargo test --test r13_candidate_lifecycle
cargo test --test r13_dynamic_dispatch
cargo test --test r13_trace_limits
cargo test --test r9_semantic
cargo test --test graph_reconciliation
cargo test --test projects_api
cargo test --test worker_watcher
```

Nếu migration test `ignored`:

```text
chạy riêng với MariaDB test;
ghi output;
không tính ignored là PASS nếu chưa chạy.
```

Report phải ghi:

```text
passed
failed
ignored
candidate lifecycle tests
dynamic dispatch tests
trace limit tests
```

---

# 9. Có cần rebuild project 10 không?

## Không cần rebuild nếu chỉ thay đổi

```text
- test fixture;
- integration test;
- test assertion;
- test seam không thay production behavior.
```

## Phải rebuild nếu thay đổi

```text
- candidate lifecycle production repository;
- dynamic dispatch resolver production code;
- trace traversal/API production code;
- migration/schema;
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

# 10. Bảng nghiệm thu R13

| Gate | Bằng chứng | Trạng thái |
|---|---|---|
| Candidate re-index | không duplicate/orphan | pending |
| Candidate source change | replace đúng | pending |
| Candidate target delete | snapshot/stale/re-resolve | pending |
| Candidate target recreate | không auto-link sai | pending |
| Candidate cross-project | negative API test | pending |
| Dynamic reason | DB/API reason đúng | pending |
| Dynamic exact filter | không exact mặc định | pending |
| Trace max_depth | production fixture output | pending |
| Trace max_nodes | production fixture output | pending |
| Trace max_edges | production fixture output | pending |
| Trace max_files | production fixture output | pending |
| Trace timeout | controlled output | pending |
| Full validation | 0 failure chưa phân loại | pending |
| R12 regression | suite pass | pending |
| Project 10 | chỉ chạy nếu production code đổi | pending |

Chỉ chuyển sang `PASS` khi có output thực tế và response evidence.

## 11. Definition of Done R13

### Candidate lifecycle

- Re-index cùng source không duplicate.
- Source change thay candidate đúng.
- Target delete/recreate giữ snapshot và không auto-link sai.
- Không orphan candidate.
- Cross-project negative test pass.

### Dynamic dispatch

- Trait object có status/reason đúng.
- API trả `dynamic_dispatch` hoặc reason contract đã chốt.
- Exact default không trả dynamic edge.
- Static typed receiver regression pass.

### Trace

- Production Graph API fixture được tạo qua parser/repository/reconciliation.
- Năm limit đều có output `truncated` đúng reason.
- Không vượt bound, duplicate hoặc cross-project.

### Validation

- Full validation pass.
- R12 regression pass.
- Nếu production code đổi, project 10 smoke pass.
- Source safety pass.

## 12. Release gate R13

### PASS

```text
Candidate lifecycle PASS
Candidate cross-project PASS
Dynamic status/reason PASS
Trace depth/nodes/edges/files/timeout PASS
Full validation PASS
R12 regression PASS
Project 10 smoke PASS nếu production code thay đổi
```

### PARTIAL

```text
Operational pipeline PASS nhưng còn Candidate/Dynamic/Trace thiếu integration evidence.
```

### BLOCKED

```text
Có candidate orphan/duplicate nghiêm trọng, cross-project leak, dynamic edge false-positive, trace vượt limit, regression hoặc source mutation ngoài ý muốn.
```

## 13. Thứ tự thực hiện R13

```text
1. Candidate lifecycle re-index cùng source.
2. Candidate lifecycle source change.
3. Candidate target delete/recreate.
4. Candidate cross-project negative API test.
5. Dynamic dispatch DB/API reason test.
6. Static receiver regression test.
7. Tạo production trace chain/fan-out fixture.
8. Test max_depth.
9. Test max_nodes.
10. Test max_edges.
11. Test max_files.
12. Test controlled timeout.
13. Chạy full validation và R12 regression.
14. Nếu production code đổi, rebuild project 10.
15. Cập nhật report và release decision.
```

## Kết luận

R12 đã đạt Candidate API cơ bản nhưng chưa đóng lifecycle; dynamic dispatch chưa có reason API assertion; trace limits chưa có production fixture. R13 phải hoàn tất đúng ba nhóm còn thiếu:

```text
candidate lifecycle + cross-project
  + dynamic dispatch status/reason
  + production trace limits
```

Không mở thêm phase mới trước khi ba nhóm này có integration evidence và release gate được cập nhật thành `PASS` hoặc nêu rõ limitation còn lại.
