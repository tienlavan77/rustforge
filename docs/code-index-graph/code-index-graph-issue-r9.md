# Hướng dẫn hoàn thiện semantic graph và nghiệm thu cuối — R9

> R9 được xây dựng từ kết quả R8 trong:
>
> [`docs/code-index-graph-issue-r8-rp.md`](code-index-graph-issue-r8-rp.md)
>
> R8 đã đạt reliability và operational smoke trên project 10, nhưng còn `PARTIAL` vì thiếu deterministic semantic fixtures, file-worker retry tests, dependency projection và trace-limit tests.

## 1. Trạng thái baseline R8

### Đã đạt

```text
- cargo fmt --check PASS
- cargo check --all-targets PASS
- cargo test --all-targets PASS
- Project 10 rebuild PASS
- Worker project 10 start/process/shutdown PASS
- Reconciliation publish PASS
- Index/graph version hợp lệ
- Không có failed index/reconciliation job mới trong smoke window
- Project scope và API authentication PASS
- Không có source mutation ngoài code thay đổi có chủ đích
```

### Còn pending

```text
- Deterministic Rust fixture.
- Exact Rust import/call/method resolution.
- Ambiguous candidate persistence/API.
- Dependency candidate/projection.
- Trace limits: depth/nodes/edges/files/timeout.
- Injected file-worker retry tests cho 1205/1213.
```

R9 không bắt đầu bằng rebuild project 10. R9 bắt đầu bằng fixture nhỏ và test deterministic để có expected result chính xác.

## 2. Mục tiêu R9

R9 phải chuyển semantic graph từ:

```text
Operationally running but semantic evidence chưa đủ
```

sang:

```text
Deterministically verified semantic graph foundation
```

Mục tiêu:

1. Rust exact resolver pass fixture.
2. Ambiguous candidates được lưu và trả qua API.
3. Dependency projection có fixture và evidence.
4. Trace limits được kiểm chứng bằng graph lớn.
5. File projection retry có integration/injected tests.
6. Full validation pass không có failure chưa phân loại.
7. Rebuild project 10 lần cuối xác nhận regression không xuất hiện.

---

# 3. P0 — Tạo deterministic Rust fixture

## 3.1. Cấu trúc fixture

Tạo fixture độc lập:

```text
tests/fixtures/graph/rust/r9_semantic/
├── src/
│   ├── lib.rs
│   ├── repository.rs
│   ├── service.rs
│   ├── functions.rs
│   ├── ambiguous.rs
│   └── dynamic.rs
└── expected.json
```

Fixture phải nhỏ, deterministic và không phụ thuộc source thật của project 10.

## 3.2. Local function call

```rust
pub fn helper() {}

pub fn run() {
    helper();
}
```

Expected:

```text
caller = run
target = helper
status = resolved
confidence = high
```

## 3.3. Imported function call

`service.rs`:

```rust
use crate::functions::load;

pub fn run() {
    load();
}
```

Expected:

```text
service.rs imports functions.rs
service.rs::run calls functions.rs::load
status = resolved
```

## 3.4. Alias import

```rust
use crate::repository::UserRepository as Repo;

pub fn run(repo: &Repo) {
    repo.find();
}
```

Expected:

```text
local alias Repo -> UserRepository
receiver = repo
receiver_type = UserRepository
method = find
target = repository.rs::UserRepository::find
status = resolved
```

## 3.5. Qualified call

```rust
pub fn run() {
    crate::functions::load();
}
```

Expected:

```text
qualified module path được resolve đúng
không chỉ rút target về tên load
```

## 3.6. Ambiguous call

Tạo nhiều candidate cùng tên:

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

Tạo call không đủ type evidence hoặc glob import.

Expected:

```text
status = ambiguous hoặc unresolved
target_symbol_id = NULL
candidate rows >= 2 nếu resolver nhận diện được candidates
không chọn candidate đầu tiên
```

## 3.7. Dynamic/trait dispatch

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
reason = dynamic_dispatch/missing_type_evidence
không exact resolve tới implementation tùy ý
```

---

# 4. P0 — Hoàn thiện Rust resolver

## 4.1. Không lookup bằng symbol name đơn

Không được dùng query tương đương:

```sql
SELECT id
FROM code_index_symbols
WHERE project_id = ? AND name = ?
LIMIT 1
```

làm semantic resolution cuối cùng.

Resolver phải dùng context:

```text
current file
module path
scope
binding
import alias
receiver type
parent symbol
signature
```

## 4.2. Resolution order

Bắt buộc:

```text
1. Current lexical scope.
2. Local/parameter binding.
3. Imported alias.
4. Qualified module path.
5. Receiver type + method.
6. Unique candidate trong module phù hợp.
7. Multiple candidates -> ambiguous.
8. No candidate -> unresolved.
```

## 4.3. Symbol identity

Phải phân biệt:

```text
src/functions.rs::load
src/repository.rs::UserRepository::find
src/repository.rs::SecondRepository::find
```

Kiểm tra:

```text
parent_symbol_id
module_path
receiver_type
signature_hash
start_line/end_line
```

## 4.4. Caller resolution

Caller phải là function/method scope chứa call:

```text
service.rs::run
```

Không chọn caller chỉ dựa vào tên hoặc symbol gần nhất nếu có nested scope.

## 4.5. Unsupported behavior

Feature chưa hỗ trợ phải trả:

```text
unsupported
unresolved
ambiguous
```

với `resolution_reason`, không crash và không tạo exact edge giả.

---

# 5. P0 — Ambiguous candidate persistence

## 5.1. Candidate storage

Nếu chưa có, sử dụng bảng tương đương:

```text
code_index_edge_candidates
- id
- project_id
- edge_type
- edge_id
- target_symbol_id
- target_file_id
- candidate_reason
- rank
```

Khi ambiguous:

```text
edge.resolution_status = ambiguous
edge.target_symbol_id = NULL
candidate rows = toàn bộ target phù hợp
```

## 5.2. Candidate lifecycle

Khi source projection được thay thế:

```text
xóa candidates cũ của source edge
insert candidates mới
không để orphan candidate
```

Khi target bị xóa hoặc đổi:

```text
giữ target path/symbol/checksum snapshot
mark stale/unresolved
queue re-resolution
```

## 5.3. Candidate API

Kiểm tra:

```http
GET /api/projects/{id}/graph/candidates/{relation}/{edge_id}
```

Expected:

```text
project scope đúng
candidate count đúng
rank ổn định
target path/symbol đúng
reason có thể giải thích
checksum/version có mặt
```

## 5.4. Regression tests

- Hai target cùng tên không bị chọn bừa.
- Candidate list có ít nhất hai target khi ambiguous.
- `target_symbol_id` giữ `NULL` ở ambiguous.
- Re-index không tạo candidate duplicate.
- Project A không đọc candidate project B.

---

# 6. P0 — Dependency candidate và projection

R8 ghi nhận `dependencies = 0`. R9 phải xác định và sửa pipeline.

## 6.1. Xác định điểm mất dependency

Kiểm tra theo thứ tự:

```text
1. Parser có tạo dependency candidate không?
2. ParseResult có giữ candidate không?
3. Index repository có insert dependency không?
4. Resolver có target file không?
5. API có query dependency không?
6. Fixture có relation dependency rõ không?
```

Không kết luận dependency không tồn tại chỉ vì project 10 hiện có count bằng 0.

## 6.2. Dependency fixture

Tạo:

```text
tests/fixtures/graph/rust/r9_dependency/
├── src/main.rs
├── src/config.rs
└── expected.json
```

Expected:

```text
src/main.rs -> src/config.rs
kind = import_dependency/module_dependency
status = resolved
source/target checksum có mặt
```

Dependency target file phải được lưu ngay cả khi symbol target chưa resolve.

## 6.3. Test dependency API

```http
GET /api/projects/{id}/graph/dependencies
```

Kiểm tra:

```text
source path đúng
target path đúng
kind đúng
status/checksum/version đúng
không lộ project khác
```

## 6.4. Test dependency invalidation

Khi `config.rs` đổi checksum:

```text
edge -> stale
reconciliation job -> được enqueue
edge -> resolved/unresolved sau re-resolve
```

---

# 7. P0 — Injected tests cho file-worker retry

R8 implementation retry nhưng chưa có test riêng chứng minh file worker behavior.

## 7.1. Test transient errors

Tạo test seam hoặc MariaDB integration test cho:

```text
1205 lock wait timeout
1213 deadlock
```

Expected:

```text
retry bounded
backoff/jitter
rollback trước sleep
connection được trả pool
retry thành công thì projection chỉ có một bản hợp lệ
```

## 7.2. Test permanent errors

Kiểm tra:

```text
parser error -> không retry
invalid source -> không retry
foreign key error -> không retry
unsupported language -> skip/fail đúng contract
```

## 7.3. Test exhaustion

Sau max attempts:

```text
job = failed
attempts đúng
receipt có error cuối
projection cũ còn nguyên nếu transaction mới chưa commit
không duplicate file/symbol/edge
```

## 7.4. Không dùng sleep ngẫu nhiên để chứng minh retry

Test phải kiểm tra state/attempt/receipt. Không chỉ kiểm tra process không crash.

---

# 8. P1 — Trace limits bằng graph fixture lớn

Project 10 chưa có exact outgoing edge đủ để chạm trace limits. Tạo fixture riêng.

## 8.1. Graph chain/fan-out

```text
root -> node_1 -> node_2 -> ... -> node_N
root -> branch_1..branch_N
```

## 8.2. Acceptance tests

Kiểm tra riêng:

```text
max_depth
max_nodes
max_edges
max_files
timeout
```

Expected:

```json
{
  "truncated": true,
  "truncation_reason": "max_depth"
}
```

Các reason hợp lệ:

```text
max_depth
max_nodes
max_edges
max_files
timeout
```

## 8.3. Trace correctness

Trace không được:

- trả duplicate node/edge;
- đi qua project khác;
- coi stale/ambiguous/unresolved là exact mặc định;
- scan vô hạn;
- bỏ qua checksum/version evidence.

Timeout test nên dùng test seam hoặc threshold đủ ổn định, tránh test flaky.

---

# 9. P1 — Chạy full validation

Sau khi fixture và retry tests hoàn tất:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast
```

Bổ sung:

```bash
cargo test --test graph_reconciliation
cargo test --test worker_watcher
cargo test --test file_service
cargo test --test projects_api
cargo test --test appsettings_api
```

R9 report phải ghi số thực tế:

```text
passed
failed
ignored
fixture tests
integration tests
```

Nếu còn failure:

```text
- ghi path/test;
- expected/actual;
- root cause;
- workaround/fix;
- release gate không được gọi PASS.
```

---

# 10. P1 — Rebuild project 10 lần cuối

Chỉ thực hiện sau khi semantic fixture, dependency, trace và retry tests pass.

## 10.1. Baseline

Ghi:

```text
project status
worker status
index_version
graph_version
index jobs pending/processing/failed
reconciliation jobs pending/processing/failed
files/symbols/scopes/bindings
resolved/ambiguous/unresolved/stale
```

## 10.2. Quy trình

```text
1. Dừng worker project 10 nếu đang chạy.
2. Xác nhận worker đã dừng.
3. Chạy project index rebuild --project-id 10.
4. Activate worker project 10.
5. Theo dõi index jobs tới terminal.
6. Theo dõi reconciliation jobs tới terminal.
7. Kiểm tra failed jobs mới.
8. Kiểm tra checksum/version/API.
9. Deactivate worker graceful.
10. So sánh baseline/post-rebuild.
```

Không xóa ba failed jobs lịch sử của R7/R8. Chỉ đánh giá failed jobs phát sinh trong lần R9.

## 10.3. Tiêu chí project 10 pass

```text
- rebuild command return code 0;
- không failed job mới chưa giải thích;
- reconciliation failed = 0;
- index/graph version không lùi;
- worker không cross-project;
- API phản ánh graph version mới;
- source project không bị mutation.
```

Project 10 không bắt buộc đạt tỷ lệ exact cao như deterministic fixture. Semantic correctness phải dựa vào expected fixture.

---

# 11. Bảng nghiệm thu R9

| Nhóm | Tiêu chí | Bằng chứng | Trạng thái |
|---|---|---|---|
| Rust exact | Local/imported/qualified call | expected fixture edge | pending |
| Receiver | Typed method resolve | expected fixture edge | pending |
| Ambiguous | Candidate list nhiều target | DB/API test | pending |
| Dynamic | Không tạo exact giả | fixture status/reason | pending |
| Dependency | Target file/kind/status đúng | fixture/API test | pending |
| File retry | 1205/1213 bounded | injected/DB test | pending |
| Retry exhaustion | Failed state/audit đúng | integration test | pending |
| Trace | Limits trả truncated đúng reason | large fixture | pending |
| Re-index | SHA/symbol/scope/binding cập nhật | project 10 smoke | pending |
| Reconcile | Job terminal/version hợp lệ | queue/metadata | pending |
| Scope | Không cross-project | integration/API | pending |
| Source safety | Không source mutation | checksum/git check | pending |
| Full validation | Không failure chưa phân loại | cargo test | pending |

Chỉ chuyển `pending -> PASS` khi có output/test evidence thực tế.

## 12. Definition of Done R9

### Semantic

- Rust exact fixture pass cho local/imported/qualified call.
- Typed receiver method resolve đúng.
- Ambiguous candidate persist và API trả đúng.
- Dynamic dispatch không bị đoán exact.
- Dependency fixture/API pass.
- Trace limits pass.

### Reliability

- File worker retry 1205/1213 có test.
- Permanent error không retry vô hạn.
- Retry exhaustion giữ audit và projection an toàn.
- Không duplicate sau retry.

### Operational

- Project 10 rebuild thật pass.
- Worker/reconciliation terminal.
- Không failed job mới chưa giải thích.
- Index/graph version không lùi.
- Source không bị mutation.

### Validation

- `cargo test --all-targets --no-fail-fast` pass.
- Migration/fixture/integration tests pass.
- R9 report ghi rõ PASS/PARTIAL/BLOCKED.

## 13. Release gate R9

### PASS

Chỉ gọi R9 `PASS` khi:

```text
- deterministic Rust semantic fixture pass;
- ambiguous candidate persistence pass;
- dependency projection pass;
- trace limits pass;
- file retry tests pass;
- full validation pass;
- project 10 final rebuild pass;
- không còn failed job mới chưa giải thích.
```

### PARTIAL

Dùng `PARTIAL` nếu:

```text
- operational pipeline pass;
- một hoặc nhiều semantic fixture còn pending;
- project 10 rebuild pass nhưng graph exact chưa đủ;
- còn limitation đã biết và có evidence.
```

### BLOCKED

Dùng `BLOCKED` nếu:

```text
- worker không start;
- rebuild không tạo jobs;
- retry làm mất/duplicate projection;
- graph version lùi;
- cross-project access;
- source mutation ngoài ý muốn;
- full test có regression chưa phân loại.
```

## 14. Thứ tự thực hiện R9

```text
1. Tạo deterministic Rust semantic fixture.
2. Sửa resolver cho local/imported/qualified/typed method.
3. Tạo ambiguous fixture và kiểm tra candidate persistence/API.
4. Xác định/sửa dependency candidate pipeline.
5. Thêm injected file-worker retry tests.
6. Tạo large graph fixture và test trace limits.
7. Chạy full validation.
8. Rebuild lại project 10 qua CLI.
9. Chạy worker/reconciliation project 10.
10. Kiểm tra failed jobs mới, checksum/version/API.
11. Dừng worker graceful.
12. Cập nhật bảng nghiệm thu.
13. Chỉ gọi PASS nếu toàn bộ release gate đạt.
```

## Kết luận

R8 đã chứng minh pipeline vận hành thực tế nhưng chưa chứng minh semantic graph. R9 cần kết hợp ba loại bằng chứng:

```text
Deterministic fixture
  -> chứng minh semantic correctness

Injected/integration tests
  -> chứng minh retry, queue và trace behavior

Project 10 smoke
  -> chứng minh vận hành trên dữ liệu thật
```

Không dùng riêng số lượng edge hoặc tỷ lệ resolved trên project 10 làm tiêu chí semantic. R9 chỉ đạt khi expected graph trên fixture, behavior worker và kết quả rebuild thực tế đều được kiểm chứng.
