# Kế hoạch gỡ BLOCKER Code Index/Code Graph — R11

> R11 được xây dựng từ báo cáo `docs/code-index-graph-issue-r10-rp.md`.
>
> Sau nhiều vòng phối hợp, hệ thống vẫn ở `PARTIAL` không phải vì pipeline vận hành hỏng, mà vì bốn acceptance gate chưa có implementation/test evidence hoàn chỉnh:
>
> 1. File-worker retry chưa có injected test seam.
> 2. Ambiguous candidate chưa được resolver tạo ra.
> 3. Dynamic dispatch chưa có fixture/status contract.
> 4. Trace limits chưa có production integration fixture.
>
> R11 thay đổi cách làm: **dừng viết thêm roadmap tuần tự, tập trung đóng từng blocker bằng code và test thực tế**.

## 1. Nhận định nguyên nhân bị kẹt ở PARTIAL

### 1.1. Đã có quá nhiều foundation nhưng thiếu acceptance evidence

Các phần sau đã hoạt động:

```text
index worker
reconciliation worker
queue lease
compare-and-publish
project 10 rebuild
basic Rust exact resolution
dependency projection
full validation
```

Nhưng release gate vẫn không chuyển vì các test còn thiếu đều thuộc loại behavior khó:

```text
inject database error
persist multiple ambiguous targets
classify dynamic dispatch
force graph traversal truncation
```

### 1.2. Không nên tiếp tục rebuild project 10 để giải quyết semantic gate

Project 10 chỉ phù hợp cho:

```text
operational smoke
worker lifecycle
queue/reconciliation
version/checksum
project isolation
```

Project 10 không phù hợp để chứng minh:

```text
ambiguous candidate count >= 2
dynamic dispatch reason
trace max_depth/max_nodes/max_edges
```

Các gate này phải dùng fixture deterministic nhỏ.

### 1.3. Không nên đợi lỗi MariaDB thật để test retry

Deadlock thật không deterministic và khó chứng minh retry exhaustion. Cần tạo test seam ở boundary transaction. Đây không phải giả kết quả; đây là cách kiểm thử dependency failure có kiểm soát.

## 2. Mục tiêu R11

R11 chỉ tập trung hoàn thành bốn blocker:

```text
R11-A: file retry test seam
R11-B: ambiguous candidate persistence
R11-C: dynamic dispatch classification
R11-D: trace limit integration fixtures
```

Sau đó chạy full validation và cập nhật release decision:

```text
PASS    nếu cả bốn gate pass
PARTIAL nếu production code pass nhưng còn gate thiếu evidence
BLOCKED nếu có regression hoặc behavior sai
```

---

# 3. R11-A — Đóng file-worker retry gate

## 3.1. Tạo retry abstraction

Tách retry decision khỏi SQL transaction cụ thể:

```rust
pub trait IndexProjectionAttempt {
    async fn execute(&self) -> Result<(), CodeIndexError>;
}
```

Hoặc dùng một executor nội bộ tương đương để test có thể inject kết quả:

```text
1213 -> 1213 -> success
1205 -> 1205 -> success
1213 -> 1213 -> 1213 -> 1213 -> failed
parser_error -> failed immediately
```

Production vẫn dùng MySQL transaction thật. Test chỉ thay executor ở boundary retry, không mock toàn bộ repository.

## 3.2. Contract bắt buộc

```text
1205/1213:
  rollback
  release connection/lock
  backoff+jitter
  retry transaction mới

permanent error:
  không retry

max attempts:
  job failed
  receipt/error được ghi
  projection cũ không bị phá
```

## 3.3. Test tối thiểu

```text
tests/index_retry.rs
```

Các test:

```text
retry_1213_then_success
retry_1205_then_success
retry_exhaustion_preserves_old_projection
permanent_parser_error_does_not_retry
permanent_foreign_key_error_does_not_retry
receipt_records_final_failure
```

## 3.4. Acceptance

Gate chuyển `PASS` khi test chứng minh được:

```text
attempt count đúng
transient error được retry
permanent error không retry
projection không duplicate
projection cũ còn nguyên khi exhaustion
receipt có error cuối
```

Không cần cố tạo deadlock ngẫu nhiên trên project 10 để đạt gate này.

---

# 4. R11-B — Đóng ambiguous candidate gate

## 4.1. Vấn đề hiện tại

Fixture R9 có hai implementation nhưng resolver trả:

```text
resolved calls: 3
unresolved edges: 1
candidate rows: 0
```

Điều này an toàn vì không chọn sai, nhưng chưa đạt candidate persistence. Cần phân biệt:

```text
unresolved = không tạo được candidate
ambiguous = tạo được từ hai candidate trở lên nhưng không chọn target
```

## 4.2. Tạo ambiguity có thể resolve candidate

Không dùng call quá mơ hồ khiến parser không biết candidate nào. Fixture phải tạo một binding/module context đủ để resolver tìm được hai implementation, nhưng thiếu evidence để chọn một.

Ví dụ:

```rust
trait Repository {
    fn find(&self);
}

impl Repository for FirstRepository {
    fn find(&self) {}
}

impl Repository for SecondRepository {
    fn find(&self) {}
}

fn call(repo: &dyn Repository) {
    repo.find();
}
```

Expected:

```text
candidate count >= 2
status = ambiguous
target_symbol_id = NULL
reason = dynamic_dispatch hoặc multiple_implementations
```

Nếu trait dispatch chưa hỗ trợ candidate discovery, tạo fixture bằng glob/named binding mà resolver chắc chắn thu thập được hai symbol.

## 4.3. Candidate persistence

Khi ambiguous:

```text
edge.status = ambiguous
edge.target_symbol_id = NULL
code_index_edge_candidates có toàn bộ targets
rank deterministic
reason/method/confidence có giá trị
```

Re-index phải:

```text
xóa candidate cũ của source edge
insert candidate mới
không duplicate
```

## 4.4. Test/API

```text
tests/r11_ambiguous.rs
```

Kiểm tra:

```text
candidate count >= 2
rank khác nhau và ổn định
candidate target path/symbol đúng
edge không xuất hiện trong exact API mặc định
include_ambiguous=true trả candidates
project A không đọc candidate project B
```

Nếu hệ thống chưa có API opt-in, phải bổ sung API trước khi gọi gate hoàn tất.

---

# 5. R11-C — Đóng dynamic dispatch gate

## 5.1. Chốt contract

Với dynamic dispatch, không cần resolve implementation exact trong R11. Chỉ cần behavior an toàn và giải thích được:

```text
status = ambiguous hoặc unresolved
reason = dynamic_dispatch
confidence = low nếu có
candidate targets nếu resolver thu thập được
target_symbol_id không trỏ bừa implementation
```

## 5.2. Fixture

```rust
trait Repository {
    fn find(&self);
}

fn call(repo: &dyn Repository) {
    repo.find();
}
```

Test phải truy ra edge `repo.find()` và kiểm tra status/reason, không chỉ đếm `target_id = NULL`.

## 5.3. Không over-engineer

R11 không yêu cầu giải quyết toàn bộ trait solver hoặc dynamic dispatch. Chỉ yêu cầu:

```text
không false-positive
status đúng
reason đúng
API exact filter đúng
```

Đây là cách đóng acceptance gate thực tế mà không mở thêm scope vô hạn.

---

# 6. R11-D — Đóng trace limits gate

## 6.1. Dùng production graph builder

Không mock response cuối cùng. Tạo fixture qua parser/repository/graph builder production để test đúng đường đi thật.

Fixture graph:

```text
root -> node_1 -> node_2 -> node_3 -> node_4
root -> branch_1
root -> branch_2
root -> branch_3
```

## 6.2. Test từng giới hạn

```text
trace_max_depth_truncates
trace_max_nodes_truncates
trace_max_edges_truncates
trace_max_files_truncates
trace_timeout_truncates
```

Expected:

```json
{
  "truncated": true,
  "truncation_reason": "max_depth"
}
```

Các reason phải đúng với limit thực sự bị chạm.

## 6.3. Timeout không dùng timing flaky

Tạo timeout test seam hoặc resolver delay controlled. Không dùng timeout ngẫu nhiên `1ms` rồi coi test pass là bằng chứng đáng tin.

## 6.4. Invariants

Mọi trace response phải bảo đảm:

```text
nodes <= max_nodes
edges <= max_edges
files <= max_files
depth <= max_depth
không duplicate node/edge
không cross-project
truncated có reason khi bị cắt
```

---

# 7. Chạy validation sau khi đóng bốn gate

## 7.1. Test commands

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast
```

Bổ sung:

```bash
cargo test --test index_retry
cargo test --test r11_ambiguous
cargo test --test r11_dynamic_dispatch
cargo test --test r11_trace_limits
cargo test --test r9_semantic
cargo test --test graph_reconciliation
cargo test --test worker_watcher
```

## 7.2. Không để test bị ignored mà vẫn gọi PASS

Nếu test migration hoặc integration bị `ignored`:

```text
chạy riêng bằng database test;
ghi output;
không cộng vào PASS nếu chưa chạy.
```

## 7.3. Báo cáo phải có số thật

```text
passed: N
failed: N
ignored: N
new R11 tests: N
```

Mọi failure phải có expected/actual/root cause.

---

# 8. Có cần rebuild lại project 10 không?

## Không cần rebuild nếu chỉ thay đổi

```text
- test fixture;
- test seam không ảnh hưởng production path;
- assertion/API test không thay parser/indexer behavior.
```

## Bắt buộc rebuild nếu thay đổi

```text
- index_repository retry production code;
- Rust parser/resolver;
- graph reconciliation;
- edge schema/migration;
- Graph API query logic ảnh hưởng persisted graph.
```

Nếu phải rebuild:

```text
1. Kiểm tra worker project 10.
2. Dừng worker nếu đang chạy.
3. Chạy rebuild chính thức.
4. Activate worker.
5. Theo dõi index/reconciliation jobs.
6. Kiểm tra failed jobs mới.
7. Kiểm tra index/graph version.
8. Kiểm tra API/checksum.
9. Deactivate worker graceful.
```

Không xóa ba failed jobs lịch sử R7/R8/R9.

---

# 9. Bảng nghiệm thu R11

| Gate | Bằng chứng bắt buộc | Trạng thái |
|---|---|---|
| Retry 1213 | injected test + attempt/receipt | pending |
| Retry 1205 | injected test + attempt/receipt | pending |
| Retry exhaustion | failed state + old projection safe | pending |
| Permanent error | no infinite retry | pending |
| Ambiguous persistence | candidate count >= 2 | pending |
| Ambiguous API | rank/reason/evidence/cross-scope | pending |
| Dynamic dispatch | status/reason fixture | pending |
| Trace depth | truncated exact reason | pending |
| Trace nodes | truncated exact reason | pending |
| Trace edges | truncated exact reason | pending |
| Trace files | truncated exact reason | pending |
| Trace timeout | controlled timeout evidence | pending |
| Full validation | 0 failed/unclassified | pending |
| Regression R9 | existing suites pass | pending |
| Project 10 | only if production code changed | pending |

Chỉ chuyển sang `PASS` khi có output thực tế.

## 10. Definition of Done R11

R11 hoàn tất khi:

```text
- file retry 1205/1213 có test deterministic;
- exhaustion/permanent error có test;
- ambiguous edge persist >= 2 candidates;
- candidate API trả evidence đúng;
- dynamic dispatch trả status/reason đúng;
- năm trace limits có integration evidence;
- full test suite pass;
- không có regression R9;
- project 10 smoke pass nếu production code đã thay đổi;
- source không bị mutation ngoài code/test có chủ đích.
```

## 11. Release decision

### PASS

```text
Tất cả R11 gates pass và full validation không còn failure chưa phân loại.
```

### PARTIAL

```text
Operational pipeline pass nhưng còn ít nhất một gate retry/ambiguous/dynamic/trace thiếu evidence.
```

### BLOCKED

```text
Có regression, mất job, duplicate projection, cross-project access, graph version lùi hoặc source mutation ngoài ý muốn.
```

## 12. Thứ tự thực hiện

```text
1. Đóng file retry bằng test seam.
2. Đóng retry exhaustion/permanent error.
3. Tạo ambiguous fixture có candidate discovery thực sự.
4. Persist candidates và test API.
5. Tạo dynamic dispatch fixture/status.
6. Tạo graph chain/fan-out fixture.
7. Test năm trace limits.
8. Chạy full validation và regression R9.
9. Nếu production code thay đổi, rebuild project 10.
10. Cập nhật bảng nghiệm thu bằng kết quả thật.
11. Chỉ gọi PASS khi toàn bộ gate đạt.
```

## Kết luận

R10 vẫn `PARTIAL` vì còn thiếu test evidence, không phải vì operational pipeline thất bại. R11 phải chấm dứt vòng lặp tài liệu bằng cách triển khai trực tiếp bốn nhóm test còn thiếu:

```text
file retry
ambiguous candidates
dynamic dispatch
trace limits
```

Không tiếp tục thêm phase mới trước khi bốn gate này có test pass và release decision rõ ràng.
