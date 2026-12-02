# Hướng dẫn xử lý và nghiệm thu cuối Code Index/Code Graph — R10

> R10 được xây dựng từ báo cáo R9:
>
> [`docs/code-index-graph-issue-r9-rp.md`](code-index-graph-issue-r9-rp.md)
>
> R9 đã đạt exact semantic import/call cơ bản, dependency projection, full validation và project 10 final rebuild. R10 tập trung đóng các gate còn thiếu để có thể đánh giá Code Graph ở mức nghiệm thu hoàn chỉnh.

## 1. Trạng thái sau R9

### Đã đạt

```text
- Rust local/imported/qualified exact trên fixture.
- Dependency projection trên fixture.
- Bounded retry implementation cho file projection.
- Full cargo validation: PASS, 0 failed.
- Project 10 final rebuild: PASS.
- Worker/reconciliation xử lý tới terminal state.
- Graph version/index version cập nhật hợp lệ.
- Project scope/API authentication PASS.
- Source safety PASS.
```

### Còn thiếu

```text
- Injected file-worker tests cho MariaDB 1205/1213.
- Retry exhaustion và receipt attempt evidence.
- Ambiguous candidate API với >= 2 candidate/rank/reason.
- Dynamic dispatch expected status/reason.
- Trace limits bằng graph fixture lớn.
```

Trạng thái tổng thể:

```text
R9 = PARTIAL
R10 = close remaining acceptance gates
```

## 2. Mục tiêu R10

R10 phải tạo bằng chứng deterministic cho toàn bộ gate còn thiếu:

1. File worker retry đúng với lỗi `1205` và `1213`.
2. Retry exhaustion chuyển job failed đúng contract và giữ receipt.
3. Ambiguous candidate được persist và trả qua API.
4. Dynamic dispatch được đánh dấu `ambiguous` hoặc `unresolved` với reason.
5. Trace limits trả `truncated` đúng lý do.
6. Full validation vẫn pass sau test mới.
7. Không cần rebuild project 10 thêm nếu không có code path production thay đổi ảnh hưởng index/graph; nếu có thay đổi production, phải chạy smoke lại.

---

# 3. P0 — Injected file-worker retry tests

R9 mới có implementation retry nhưng chưa có test riêng chứng minh từng mã lỗi và exhaustion.

## 3.1. Tạo test seam

Tạo abstraction để inject lỗi database tại boundary transaction file projection, không sửa logic production chỉ để test:

```text
IndexProjectionExecutor
  -> begin transaction
  -> replace projection
  -> commit
```

Test executor có thể trả lần lượt:

```text
1213, 1213, success
1205, 1205, success
1213 x max_attempts -> failed
```

Nếu sử dụng MariaDB thật, dùng test transaction/table riêng và trigger hoặc lock fixture deterministic. Không dùng sleep ngẫu nhiên làm bằng chứng retry.

## 3.2. Test deadlock `1213`

Expected:

```text
attempts tăng đúng
backoff được áp dụng
rollback trước khi sleep
connection được trả pool
projection chỉ commit một lần
job completed sau retry thành công
receipt ghi retry/error nếu contract hỗ trợ
```

## 3.3. Test lock timeout `1205`

Expected giống `1213`, nhưng phải xác nhận error classification không bị gộp sai với lỗi permanent.

## 3.4. Test exhaustion

Khi tất cả attempts đều lỗi transient:

```text
job = failed
attempts = max_attempts
receipt có error cuối
không retry thêm
projection mới không commit một phần
projection cũ vẫn an toàn
```

## 3.5. Test permanent error

Các lỗi sau không được retry vô hạn:

```text
parser error
invalid source
foreign key error
unsupported language
schema error
```

Expected:

```text
job failed hoặc skipped đúng contract
attempts không tăng như transient retry
receipt giải thích reason
```

---

# 4. P0 — Ambiguous candidate persistence và API

R9 chưa có fixture chứng minh candidate count từ hai target trở lên.

## 4.1. Fixture bắt buộc

Tạo hai target có cùng method/function name:

```rust
pub struct FirstRepository;
pub struct SecondRepository;

impl FirstRepository {
    pub fn find(&self) {}
}

impl SecondRepository {
    pub fn find(&self) {}
}
```

Tạo call không đủ type evidence hoặc glob import để resolver có ít nhất hai candidate.

Expected:

```text
resolution_status = ambiguous
target_symbol_id = NULL
candidate count >= 2
rank không trùng
reason giải thích được
```

## 4.2. Candidate lifecycle

Khi source projection thay đổi:

```text
xóa candidates cũ của edge nguồn
insert candidates mới
không tạo orphan rows
```

Khi target bị xóa/đổi:

```text
giữ target path/symbol/checksum snapshot
mark stale hoặc unresolved
queue re-resolution
```

## 4.3. Candidate API

Kiểm tra:

```http
GET /api/projects/{id}/graph/candidates/{relation}/{edge_id}
```

Expected response:

```text
project_id đúng
edge_id đúng
candidate count >= 2
target path/symbol đúng
rank ổn định
reason/method/confidence/version/checksum có mặt
```

Kiểm tra cross-project:

```text
project A không đọc candidate edge của project B
```

## 4.4. Exact API behavior

Mặc định edge ambiguous không được xuất hiện trong exact callers/callees/trace. Chỉ xuất hiện khi request opt-in:

```text
include_ambiguous=true
```

---

# 5. P0 — Dynamic dispatch status/reason

R9 mới ghi dynamic dispatch là pending. Cần fixture và expected result rõ ràng.

## 5.1. Rust fixture

```rust
pub trait Repository {
    fn find(&self);
}

pub fn call(repo: &dyn Repository) {
    repo.find();
}
```

Expected:

```text
status = ambiguous hoặc unresolved
reason = dynamic_dispatch hoặc missing_type_evidence
confidence = low nếu có
 target_symbol_id không trỏ implementation tùy ý
```

## 5.2. Dynamic call không được exact

Kiểm tra các trường hợp:

```text
trait object
Box<dyn Trait>
function pointer chưa resolve
receiver type không rõ
glob binding nhiều candidate
```

Mỗi case phải có status/reason, không chỉ `target_id = NULL` không giải thích.

## 5.3. API behavior

Dynamic edge:

```text
- không nằm trong exact default;
- có thể xem khi include_unresolved/include_ambiguous;
- trả resolution_reason;
- không được dùng làm mutation evidence.
```

---

# 6. P0 — Trace limits bằng graph fixture lớn

R9 chưa chạm các limit. R10 phải tạo graph đủ lớn và kiểm tra từng limit độc lập.

## 6.1. Fixture chain/fan-out

Tạo graph:

```text
root -> node_1 -> node_2 -> ... -> node_N
root -> branch_1..branch_N
```

Có thể dùng production graph builder/repository, không mock response cuối cùng.

## 6.2. Test `max_depth`

Request depth nhỏ hơn graph thật.

Expected:

```json
{
  "truncated": true,
  "truncation_reason": "max_depth"
}
```

Không trả node vượt depth.

## 6.3. Test `max_nodes`

Expected:

```text
số node trả <= max_nodes
truncated = true
reason = max_nodes
không duplicate node
```

## 6.4. Test `max_edges`

Expected:

```text
số edge trả <= max_edges
truncated = true
reason = max_edges
```

## 6.5. Test `max_files`

Expected:

```text
số file trả <= max_files
truncated = true
reason = max_files
```

## 6.6. Test timeout

Không dùng timeout cực nhỏ gây flaky test. Dùng test seam hoặc fixture deterministic để buộc timeout.

Expected:

```json
{
  "truncated": true,
  "truncation_reason": "timeout"
}
```

Trace không được:

- scan vô hạn;
- đi qua project khác;
- trả stale/ambiguous/unresolved như exact mặc định;
- bỏ checksum/version evidence.

---

# 7. P1 — Regression và full validation

Sau khi thêm test:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast
```

Bổ sung kiểm tra:

```bash
cargo test --test r9_semantic
cargo test --test graph_reconciliation
cargo test --test worker_watcher
cargo test --test projects_api
cargo test --test appsettings_api
```

R10 report phải ghi:

```text
passed
failed
ignored
new retry tests
ambiguous candidate tests
dynamic dispatch tests
trace limit tests
```

Nếu còn failure:

```text
- ghi path/test;
- expected/actual;
- root cause;
- code fix hoặc known limitation;
- không gọi release gate PASS.
```

---

# 8. Có cần rebuild lại project 10 không?

## Không cần rebuild nếu

Chỉ thêm:

```text
- test fixture;
- test seam không thay đổi production behavior;
- API test không đổi parser/resolver/indexer;
```

## Phải rebuild lại nếu

Có thay đổi:

```text
- index_repository.rs;
- Rust parser/resolver;
- graph reconciliation;
- edge schema/migration;
- worker retry production path;
- Graph API query logic ảnh hưởng dữ liệu index.
```

Khi phải rebuild:

```text
1. Kiểm tra worker project 10.
2. Dừng worker nếu đang chạy.
3. Chạy rebuild chính thức.
4. Activate worker.
5. Theo dõi index/reconciliation jobs.
6. Kiểm tra failed jobs mới.
7. Kiểm tra version/checksum/API.
8. Deactivate worker graceful.
```

Không xóa ba failed jobs lịch sử. Chỉ đánh giá failed jobs phát sinh trong lần mới.

---

# 9. Bảng nghiệm thu R10

| Nhóm | Tiêu chí | Bằng chứng | Trạng thái |
|---|---|---|---|
| File retry 1213 | retry bounded | injected/DB test | pending |
| File retry 1205 | retry bounded | injected/DB test | pending |
| Retry exhaustion | failed/receipt/projection đúng | integration test | pending |
| Permanent errors | không retry vô hạn | integration test | pending |
| Ambiguous | candidate count >= 2 | fixture/API test | pending |
| Dynamic dispatch | status/reason đúng | fixture/API test | pending |
| Trace depth | truncated đúng | large fixture | pending |
| Trace nodes | truncated đúng | large fixture | pending |
| Trace edges | truncated đúng | large fixture | pending |
| Trace files | truncated đúng | large fixture | pending |
| Trace timeout | timeout reason đúng | deterministic timeout test | pending |
| Full validation | 0 failure chưa phân loại | cargo test | pending |
| Regression | R9 tests vẫn pass | integration suite | pending |

Chỉ chuyển `pending` sang `PASS` khi có output thực tế.

---

# 10. Definition of Done R10

## Retry

- Error `1205` retry bounded.
- Error `1213` retry bounded.
- Rollback trước backoff.
- Không giữ connection/lock khi sleep.
- Retry exhaustion ghi failed/receipt đúng.
- Permanent error không retry vô hạn.

## Semantic graph

- Ambiguous candidate fixture có ít nhất hai candidate.
- Candidate API trả rank/reason/evidence.
- Dynamic dispatch có expected status/reason.
- Exact API không trả ambiguous/dynamic edge mặc định.

## Trace

- `max_depth` pass.
- `max_nodes` pass.
- `max_edges` pass.
- `max_files` pass.
- `timeout` pass.
- Không duplicate/cross-project/infinite traversal.

## Regression/operations

- Full validation pass.
- R9 fixture và acceptance tests vẫn pass.
- Nếu production code thay đổi, project 10 rebuild smoke pass.
- Không có source mutation ngoài code/test có chủ đích.

## Release gate

R10 chỉ được gọi `PASS` khi:

```text
- file retry tests pass;
- retry exhaustion pass;
- ambiguous candidate API pass;
- dynamic dispatch test pass;
- tất cả trace limit tests pass;
- full validation pass;
- không có regression R9;
- project 10 smoke pass nếu production code đã thay đổi.
```

Nếu chỉ các test operational pass nhưng còn thiếu semantic/trace tests, trạng thái là `PARTIAL`.

---

# 11. Thứ tự thực hiện R10

```text
1. Tạo test seam cho file projection retry.
2. Viết test MariaDB 1213.
3. Viết test MariaDB 1205.
4. Viết test retry exhaustion/permanent error.
5. Tạo ambiguous Rust fixture và candidate API test.
6. Tạo dynamic dispatch fixture/status test.
7. Tạo graph chain/fan-out fixture.
8. Test max_depth/max_nodes/max_edges/max_files/timeout.
9. Chạy full validation và regression R9.
10. Nếu production code thay đổi, rebuild project 10.
11. Chạy worker/reconciliation smoke và kiểm tra failed jobs mới.
12. Cập nhật bảng nghiệm thu.
13. Chỉ gọi R10 PASS khi mọi gate bắt buộc đạt.
```

## Kết luận

R9 đã đạt phần lớn operational và semantic cơ bản, nhưng còn thiếu bằng chứng ở các behavior khó nhất. R10 phải khóa các lỗ hổng nghiệm thu bằng test deterministic:

```text
retry behavior
  + ambiguous evidence
  + dynamic dispatch status
  + trace limits
  + full regression validation
```

Không rebuild project 10 lặp lại nếu chỉ thiếu test fixture. Chỉ rebuild lại khi production parser/indexer/retry/API code đã thay đổi. Điều này giúp phân biệt rõ:

```text
semantic correctness -> deterministic fixture
operational safety -> project 10 smoke
```
