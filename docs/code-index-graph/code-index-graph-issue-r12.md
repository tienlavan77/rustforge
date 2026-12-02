# Hướng dẫn hoàn tất Candidate API, Dynamic Dispatch và Trace Limits — R12

> R12 được xây dựng từ báo cáo:
>
> [`docs/code-index-graph-issue-r11-rp.md`](code-index-graph-issue-r11-rp.md)
>
> R11 đã đạt file retry, full validation, regression và project 10 smoke. R11 vẫn `PARTIAL` vì còn thiếu integration evidence cho:
>
> - Candidate API và candidate lifecycle.
> - Dynamic dispatch status/reason.
> - Trace limits qua production Graph API.

R12 chỉ tập trung đóng ba gate còn thiếu này. Không mở thêm scope semantic resolver nếu không cần để pass acceptance.

## 1. Trạng thái baseline R11

### Đã đạt

```text
File retry 1205/1213: PASS
Retry exhaustion: PASS
Permanent error handling: PASS
Ambiguous candidates persist trong repository fixture: PASS một phần
Full validation: PASS, 0 failed
Regression R9: PASS
Project 10 smoke: PASS
Worker/reconciliation: PASS
Project scope/source safety: PASS
```

### Còn thiếu

```text
Candidate API integration test
Candidate re-index lifecycle test
Candidate cross-project isolation test
Dynamic dispatch resolution_reason API test
Dynamic dispatch exact-filter test
Trace max_depth test
Trace max_nodes test
Trace max_edges test
Trace max_files test
Trace timeout test
```

## 2. Mục tiêu R12

R12 phải chứng minh bằng integration tests chạy qua production repository/service/API:

```text
1. Ambiguous candidate persist và đọc được qua API.
2. Candidate lifecycle không duplicate/orphan sau re-index.
3. Candidate không cross-project.
4. Dynamic dispatch có status/reason đúng.
5. Dynamic edge không xuất hiện trong exact result mặc định.
6. Trace trả truncated đúng với từng limit.
7. Full validation không regression.
8. Chỉ rebuild project 10 nếu production code thay đổi.
```

## 3. Nguyên tắc thực hiện

### 3.1. Không mock response cuối

Các test R12 phải đi qua:

```text
fixture source
  -> parser
  -> index repository
  -> reconciliation service
  -> graph repository/API
```

Không hard-code JSON response để làm test pass.

### 3.2. Tách fixture semantic khỏi project 10

Project 10 dùng cho:

```text
worker/rebuild/reconciliation/version/source safety
```

Fixture nhỏ dùng cho:

```text
ambiguous candidates
dynamic dispatch
trace limits
```

### 3.3. Không hạ tiêu chuẩn exact

Không đổi unresolved/ambiguous thành resolved chỉ để API có dữ liệu. Exact default chỉ được trả edge:

```text
resolution_status = resolved
checksum/revision còn hiện tại
```

---

# 4. P0 — Candidate API integration test

## 4.1. Tạo test fixture có ambiguous edge

Dùng fixture R9/R11 đã tạo được:

```text
ambiguous edges: 1
candidate rows: 3
target_symbol_id: NULL
```

Test phải lấy đúng `edge_id` từ database sau reconciliation, không hard-code ID auto-increment.

## 4.2. Gọi Candidate API

```http
GET /api/projects/{project_id}/graph/candidates/{relation}/{edge_id}
```

Kiểm tra:

```text
HTTP 200
project_id đúng
edge_id đúng
candidate count = 3 hoặc >= 2
rank không trùng
rank ổn định giữa hai lần đọc
target_file_path đúng
target_symbol_key đúng
candidate_reason có giá trị
confidence/resolution metadata có giá trị
source/target checksum/version có giá trị nếu contract yêu cầu
```

Nếu API hiện dùng relation khác với `calls`, dùng relation thực tế trong response nhưng phải ghi rõ contract.

## 4.3. Exact API filtering

Gọi:

```http
GET /api/projects/{id}/graph/callers
GET /api/projects/{id}/graph/callees
POST /api/projects/{id}/graph/trace
```

với ambiguous edge.

Expected mặc định:

```text
ambiguous edge không xuất hiện như exact relation
```

Nếu API hỗ trợ opt-in:

```text
include_ambiguous=true
```

thì kiểm tra candidate/edge xuất hiện với status `ambiguous`, không biến thành `resolved`.

## 4.4. Cross-project isolation

Tạo project B có edge/candidate khác hoặc dùng fixture hai project.

Kiểm tra:

```text
API project A không trả candidate project B
edge_id của B không đọc được qua A
project_id trong query luôn bind từ route/context
```

Expected unauthorized/cross-scope response phải phù hợp contract hiện tại:

```text
404 hoặc empty result
```

Không để lộ candidate path/symbol/checksum của project khác.

---

# 5. P0 — Candidate lifecycle sau re-index

## 5.1. Re-index source giữ nguyên ambiguity

```text
1. Index fixture source lần đầu.
2. Reconcile.
3. Ghi edge_id/candidate rows.
4. Re-index cùng checksum hoặc cùng source revision.
5. Reconcile lại.
```

Expected:

```text
không duplicate candidate
candidate count không tăng bất thường
rank/reason ổn định
edge identity theo contract không tạo orphan
```

## 5.2. Source đổi làm candidate thay đổi

Sửa source để:

```text
- bỏ một candidate;
- thêm một candidate;
- đổi import/binding;
```

Sau re-index/reconcile:

```text
candidate cũ của source edge bị xóa/thay thế đúng
candidate mới xuất hiện
không còn orphan rows
resolution status được cập nhật
```

## 5.3. Target delete/change

```text
1. Tạo ambiguous candidate.
2. Xóa hoặc đổi target file.
3. Index delete/change event.
4. Chạy reconciliation.
```

Expected:

```text
target snapshot cũ được giữ
edge/candidate chuyển stale/unresolved phù hợp
reverse dependent được queue
không tự nối sang symbol cùng tên khác
```

## 5.4. Lifecycle queries

Thêm test kiểm tra:

```sql
candidate rows của project/source edge trước và sau re-index
orphan candidates = 0
candidate project scope đúng
```

Dùng repository/service test, không chỉ kiểm tra HTTP status.

---

# 6. P0 — Dynamic dispatch status/reason

## 6.1. Fixture production path

Tạo fixture:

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

Index qua production parser/repository/reconciliation.

## 6.2. Expected database result

Edge của `repo.find()` phải có:

```text
status = ambiguous hoặc unresolved
reason = dynamic_dispatch hoặc missing_type_evidence
confidence = low nếu có
caller = call
target_symbol_id không trỏ bừa FirstRepository/SecondRepository
```

Nếu resolver tạo candidate list:

```text
candidate count >= 2
```

Nếu chưa tạo được candidates:

```text
status/reason vẫn phải rõ
```

Không coi `target_symbol_id = NULL` đơn lẻ là đủ evidence.

## 6.3. Dynamic API test

Gọi:

```http
GET /api/projects/{id}/graph/callees
POST /api/projects/{id}/graph/trace
```

Expected:

```text
exact default không trả dynamic edge
include_unresolved/include_ambiguous mới trả edge nếu contract hỗ trợ
resolution_reason được trả đúng
```

## 6.4. Dynamic dispatch regression

Đảm bảo fixture typed receiver tĩnh vẫn pass:

```rust
fn static_call(repo: &UserRepository) {
    repo.find();
}
```

Expected:

```text
static typed receiver -> resolved
trait object receiver -> ambiguous/unresolved
```

---

# 7. P0 — Production Graph API trace limits

R11 chưa có fixture production graph đủ lớn. R12 phải tạo qua graph builder/repository thật.

## 7.1. Fixture chain/fan-out

Tạo graph có dạng:

```text
root
  -> node_1
      -> node_2
          -> node_3
              -> node_4
  -> branch_1
  -> branch_2
  -> branch_3
```

Graph phải có exact resolved edges để trace đi qua được.

Không mock trực tiếp response trace.

## 7.2. `max_depth`

Request:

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

Không trả node ở depth vượt giới hạn.

## 7.3. `max_nodes`

Request số node nhỏ hơn graph.

Expected:

```text
node count <= max_nodes
truncated = true
truncation_reason = max_nodes
node không duplicate
```

## 7.4. `max_edges`

Expected:

```text
edge count <= max_edges
truncated = true
truncation_reason = max_edges
```

## 7.5. `max_files`

Tạo graph trải trên nhiều file.

Expected:

```text
file count <= max_files
truncated = true
truncation_reason = max_files
```

## 7.6. `timeout`

Không dùng timeout cực nhỏ phụ thuộc timing. Dùng một trong hai cách:

```text
- controlled delay/test seam trong traversal;
- fixture đủ lớn nhưng timeout threshold ổn định trong CI.
```

Expected:

```json
{
  "truncated": true,
  "truncation_reason": "timeout"
}
```

## 7.7. Trace invariants

Mọi response phải bảo đảm:

```text
nodes <= max_nodes
edges <= max_edges
files <= max_files
depth <= max_depth
không duplicate node/edge
không cross-project
ambiguous/stale/unresolved không exact mặc định
```

## 7.8. API authentication/scope

Kiểm tra:

```text
không token -> 401
Admin/user đúng policy -> response đúng
project A không đọc trace project B
```

---

# 8. P1 — Full validation và regression

Sau khi hoàn thành ba gate:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast
```

Chạy riêng các suite mới:

```bash
cargo test --test r9_semantic
cargo test --test r11_ambiguous
cargo test --test r12_candidate_api
cargo test --test r12_dynamic_dispatch
cargo test --test r12_trace_limits
cargo test --test graph_reconciliation
cargo test --test projects_api
cargo test --test worker_watcher
```

Nếu test migration bị ignored:

```text
chạy riêng bằng MariaDB test;
ghi kết quả thật;
không tính ignored là PASS.
```

R12 report phải ghi:

```text
passed
failed
ignored
candidate API tests
lifecycle tests
dynamic dispatch tests
trace limit tests
```

---

# 9. Có cần rebuild project 10 không?

## Không cần rebuild nếu chỉ thay đổi

```text
- test fixture;
- integration assertion;
- test seam không thay production behavior;
- test API không thay query logic.
```

## Phải rebuild nếu thay đổi

```text
- resolver production;
- candidate persistence/repository;
- Graph API query/filter logic;
- trace traversal production code;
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
7. Kiểm tra index/graph version.
8. Kiểm tra Graph API/checksum.
9. Deactivate worker graceful.
```

Không xóa failed history cũ của R7/R8/R9/R11.

---

# 10. Bảng nghiệm thu R12

| Gate | Bằng chứng bắt buộc | Trạng thái |
|---|---|---|
| Candidate API | API trả >=2 candidates | pending |
| Candidate rank/reason | rank/evidence ổn định | pending |
| Candidate lifecycle | re-index không orphan/duplicate | pending |
| Candidate scope | cross-project blocked | pending |
| Dynamic status | ambiguous/unresolved reason đúng | pending |
| Dynamic exact filter | không exact mặc định | pending |
| Trace max_depth | truncated đúng reason | pending |
| Trace max_nodes | truncated đúng reason | pending |
| Trace max_edges | truncated đúng reason | pending |
| Trace max_files | truncated đúng reason | pending |
| Trace timeout | controlled timeout evidence | pending |
| Regression | R11 suites pass | pending |
| Full validation | 0 failure chưa phân loại | pending |
| Project 10 | chỉ chạy nếu production code đổi | pending |

Chỉ chuyển `pending -> PASS` khi có output test/API thực tế.

## 11. Definition of Done R12

### Candidate

- Ambiguous edge persist ít nhất hai candidates.
- Candidate API trả path/symbol/rank/reason/evidence.
- Re-index không tạo duplicate/orphan.
- Target change/delete giữ snapshot và queue re-resolve.
- Cross-project candidate isolation pass.

### Dynamic dispatch

- Fixture trait object pass.
- Status/reason được lưu và trả qua API.
- Exact default không trả dynamic edge.
- Typed static receiver vẫn resolved chính xác.

### Trace

- Năm giới hạn đều có integration evidence.
- `truncated=true` đúng reason.
- Không vượt limit.
- Không duplicate/infinite/cross-project.

### Validation

- Full validation pass.
- R11 regression pass.
- Nếu production code đổi, project 10 smoke pass.
- Không source mutation ngoài code/test có chủ đích.

## 12. Release gate R12

### PASS

```text
Candidate API/lifecycle PASS
Dynamic dispatch PASS
Trace depth/nodes/edges/files/timeout PASS
Full validation PASS
R11 regression PASS
Project 10 smoke PASS nếu production code thay đổi
```

### PARTIAL

```text
Operational pipeline PASS nhưng còn một gate Candidate/Dynamic/Trace thiếu evidence.
```

### BLOCKED

```text
Có regression, cross-project leak, trace vượt limit, dynamic edge bị resolve sai exact, candidate orphan/duplicate nghiêm trọng, hoặc source mutation ngoài ý muốn.
```

## 13. Thứ tự thực hiện R12

```text
1. Viết Candidate API integration test.
2. Viết candidate lifecycle re-index/delete/change test.
3. Viết candidate cross-project isolation test.
4. Viết dynamic dispatch fixture/status/reason API test.
5. Viết static receiver regression test.
6. Tạo production graph chain/fan-out fixture.
7. Test max_depth.
8. Test max_nodes.
9. Test max_edges.
10. Test max_files.
11. Test controlled timeout.
12. Chạy full validation và R11 regression.
13. Nếu production code đổi, rebuild project 10.
14. Cập nhật report và release decision.
```

## Kết luận

R11 đã đóng file retry và chứng minh ambiguous candidates được persist, nhưng vẫn thiếu API/lifecycle evidence, dynamic dispatch reason và trace-limit integration evidence. R12 không mở rộng scope mới; chỉ hoàn tất ba gate còn thiếu bằng production-path tests:

```text
candidate API/lifecycle
  + dynamic dispatch status/reason
  + trace limits
```

Chỉ sau khi ba nhóm test này pass mới có cơ sở chuyển từ `PARTIAL` sang `PASS`.
