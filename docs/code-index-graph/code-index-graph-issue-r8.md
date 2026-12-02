# Hướng dẫn chỉnh sửa và nghiệm thu Code Index/Code Graph — R8

> R8 được xây dựng từ báo cáo nghiệm thu:
>
> [`docs/code-index-graph-issue-r7-rp.md`](code-index-graph-issue-r7-rp.md)
>
> R7 đã chứng minh rebuild và worker pipeline thực tế hoạt động trên project 10, nhưng kết quả tổng thể vẫn là `PARTIAL`. R8 tập trung sửa các lỗi còn lại và nghiệm thu semantic graph bằng fixture deterministic, không chỉ dựa vào dữ liệu lớn của project 10.

## 1. Kết luận R7 làm baseline cho R8

### Đã đạt

```text
- Rebuild project 10 qua CLI chính thức.
- Worker project 10 start/stop được.
- Index jobs được xử lý.
- Reconciliation job được xử lý.
- Index version cập nhật.
- Graph version không lùi.
- Project scope hoạt động.
- Graph API authentication/scope hoạt động.
- Source project 10 không bị mutation.
```

### Chưa đạt

```text
- Còn 3 failed index jobs.
- Hai deadlock MariaDB 1213 chưa được retry bởi index worker.
- Calls/imports/references exact trên project 10 bằng 0.
- Dependencies bằng 0.
- Ambiguous candidate chưa được nghiệm thu thực tế.
- Trace limits chưa được chạm trong project 10.
```

Trạng thái R8 ban đầu:

```text
Operational worker/index pipeline: foundation pass
Semantic graph: not accepted
Production-ready: not accepted
```

## 2. Mục tiêu R8

R8 phải đạt các mục tiêu sau:

```text
1. Index worker retry bounded cho deadlock/lock wait timeout.
2. Failed jobs cũ được phân loại và xử lý đúng, không xóa audit.
3. Rust resolver tạo exact edge cho import/qualified/local call cơ bản.
4. Ambiguous candidate được tạo và lưu bằng fixture rõ ràng.
5. Dependency candidate có dữ liệu kiểm chứng được.
6. Trace limits được test bằng fixture graph đủ lớn.
7. Project 10 được rebuild lại sau khi sửa.
8. Kết quả R8 phân biệt rõ production data và deterministic fixture.
```

---

# 3. P0 — Sửa bounded retry cho file index worker

R7 phát hiện hai failed jobs do MariaDB error `1213` trong file projection. Reconciliation đã có retry riêng nhưng file indexing chưa được bảo vệ tương đương.

## 3.1. Retry đúng boundary

Retry phải bao quanh transaction của file projection, không bao quanh toàn bộ worker loop.

Luồng:

```text
process index job
  -> begin transaction
  -> replace file projection
  -> commit

nếu deadlock/lock timeout:
  -> rollback transaction
  -> release connection/lock
  -> backoff
  -> transaction mới
  -> retry
```

Không sleep khi transaction hoặc database connection vẫn đang giữ lock.

## 3.2. Chỉ retry lỗi transient

Retry tối đa:

```text
MariaDB 1205 = lock wait timeout
MariaDB 1213 = deadlock
```

Không retry vô hạn:

```text
parser error
invalid UTF-8
invalid Rust source
foreign key error
schema error
unsupported language
path policy error
```

Các lỗi permanent phải chuyển job thành `failed` hoặc `skipped` theo contract hiện tại.

## 3.3. Retry policy

Dùng policy bounded, ví dụ:

```text
attempt 1 -> 100ms
attempt 2 -> 250ms
attempt 3 -> 500ms
attempt 4 -> failed
```

Có jitter khi nhiều worker cùng retry.

Mỗi retry phải ghi log/receipt:

```text
project_id
job_id
path
attempt
error_code
backoff_ms
```

## 3.4. Không tạo duplicate projection

Retry cùng source revision phải:

```text
- không tạo duplicate file row;
- không tạo duplicate symbol row;
- không tạo duplicate edge;
- không tăng index version sai;
- không làm mất projection cũ nếu retry cuối cùng thất bại.
```

Nếu transaction cuối cùng thất bại, projection cũ phải còn nguyên.

## 3.5. Test bắt buộc

Tạo test hoặc test seam để kiểm tra:

1. Error `1213` retry đúng số lần.
2. Error `1205` retry đúng số lần.
3. Parser error không retry.
4. Foreign key error không retry.
5. Connection không bị giữ trong backoff.
6. Job vượt `max_attempts` chuyển `failed`.
7. Receipt ghi attempt và error cuối.
8. Projection cũ không bị xóa khi mọi retry thất bại.

---

# 4. P0 — Xử lý ba failed jobs hiện có

Không xóa trực tiếp các row failed bằng SQL và không đổi status giả thành `completed`.

## 4.1. Phân loại

R7 ghi nhận:

```text
src/shared/error/app_error.rs
  -> duplicate symbol key, đã sửa parser

src/modules/auth/mod.rs
  -> MariaDB deadlock 1213

src/app_state.rs
  -> MariaDB deadlock 1213
```

## 4.2. Cách xử lý

Sau khi retry implementation hoàn tất:

```text
1. Giữ nguyên failed receipt/job cũ để audit.
2. Tạo rebuild/re-index job mới qua CLI/service chính thức.
3. Worker xử lý revision mới.
4. Kiểm tra job mới completed.
5. Ghi liên kết hoặc note retry của job cũ nếu schema hỗ trợ.
6. Không sửa lịch sử job cũ.
```

Kết quả nghiệm thu cần phân biệt:

```text
historical failed jobs
current rebuild failed jobs
current rebuild completed jobs
```

R8 chỉ pass phần worker nếu không còn failed job **mới** chưa giải thích sau lần rebuild mới.

---

# 5. P0 — Tạo deterministic graph fixture

Không dùng riêng project 10 để đánh giá semantic graph vì project lớn có thể khiến kết quả khó phân tích. Cần tạo project fixture nhỏ, độc lập và có expected graph rõ ràng.

## 5.1. Rust fixture tối thiểu

```text
tests/fixtures/graph/rust/r8_basic/
├── src/
│   ├── lib.rs
│   ├── repository.rs
│   ├── service.rs
│   └── ambiguous.rs
└── expected.json
```

Ví dụ `repository.rs`:

```rust
pub struct UserRepository;

impl UserRepository {
    pub fn find(&self) {}
}
```

Ví dụ `service.rs`:

```rust
use crate::repository::UserRepository;

pub fn run(repo: &UserRepository) {
    repo.find();
}
```

Expected:

```text
service.rs imports repository.rs
service.rs::run calls repository.rs::UserRepository::find
caller = run
receiver_type = UserRepository
status = resolved
confidence = high
```

## 5.2. Qualified call fixture

```rust
crate::repository::load();
```

Expected:

```text
qualified module path được resolve đúng
không rút gọn target chỉ còn tên load nếu có nhiều candidate
```

## 5.3. Alias fixture

```rust
use crate::repository::UserRepository as Repo;

pub fn run(repo: &Repo) {
    repo.find();
}
```

Expected:

```text
local alias Repo được nối tới UserRepository
method find resolve đúng implementation
```

## 5.4. Ambiguous fixture

Tạo hai candidate cùng method name:

```rust
struct FirstRepository;
struct SecondRepository;

impl FirstRepository {
    fn find(&self) {}
}

impl SecondRepository {
    fn find(&self) {}
}
```

Tạo call thiếu type evidence hoặc glob import:

```rust
use crate::ambiguous::*;
find();
```

Expected:

```text
status = ambiguous hoặc unresolved
candidate rows >= 2 khi resolver xác định được candidates
target_symbol_id = NULL
không chọn candidate đầu tiên
```

## 5.5. Dynamic dispatch fixture

```rust
fn call(repo: &dyn Repository) {
    repo.find();
}
```

Expected:

```text
status = ambiguous hoặc unresolved
reason = dynamic_dispatch/missing_type_evidence
không tạo exact edge tới implementation tùy ý
```

---

# 6. P0 — Sửa Rust resolver để có exact edges cơ bản

## 6.1. Symbol hierarchy

Đảm bảo symbol key/metadata phân biệt:

```text
src/repository.rs::UserRepository::find
src/repository.rs::AdminRepository::find
src/service.rs::run
```

Kiểm tra:

```text
parent_symbol_id
module_path
receiver_type
signature_hash
start_line/end_line
```

## 6.2. Resolution order

Resolver phải dùng thứ tự:

```text
1. Current lexical scope.
2. Parameter/local binding.
3. Import alias.
4. Qualified module path.
5. Receiver type + method.
6. Unique candidate trong module.
7. Multiple candidates -> ambiguous.
8. No candidate -> unresolved.
```

Không được dùng:

```text
SELECT symbol WHERE name = ? LIMIT 1
```

làm semantic resolution cuối cùng.

## 6.3. Caller resolution

Caller phải được xác định bằng symbol range/scope chứa call:

```text
service.rs::run
```

Không chọn caller đầu tiên có line range gần nhất nếu có nested scope không rõ.

## 6.4. Expected minimum R8

R8 không cần resolve mọi Rust feature, nhưng phải pass tối thiểu:

```text
local function call
imported function call
qualified call
typed receiver method call
alias import
ambiguous call không chọn sai
```

Các feature chưa hỗ trợ phải trả `unsupported`, `ambiguous` hoặc `unresolved` có reason.

---

# 7. P1 — Dependency candidates

R7 ghi nhận `dependencies = 0`. R8 phải xác định rõ đây là:

```text
- parser chưa tạo candidate;
- repository không ghi candidate;
- resolver không resolve target;
- hoặc project 10 thật sự không có dependency relation được hỗ trợ.
```

## 7.1. Rust dependency

Tối thiểu import dependency phải được biểu diễn:

```text
source_file -> target_file
kind = import/module_dependency
status
source/target checksum
```

Không để dependency bị mất chỉ vì symbol target chưa resolve.

## 7.2. Test dependency fixture

Fixture phải kiểm tra:

```text
test file -> source file
kind = test_dependency hoặc covers
confidence/reason
```

Không tạo self-mapping nếu source file chưa được xác định.

## 7.3. API dependency test

Sau khi có fixture dependency, kiểm tra:

```http
GET /api/projects/{id}/graph/dependencies
```

Expected:

```text
trả target path đúng;
trả relation kind;
trả status/checksum/version;
không lộ project khác.
```

---

# 8. P1 — Ambiguous candidate persistence và evidence

## 8.1. Candidate lifecycle

Khi source projection thay đổi:

```text
xóa candidates cũ của source edge
insert candidates mới
không để orphan candidate
```

Khi target bị xóa:

```text
giữ target_path_snapshot
giữ target_symbol_key_snapshot
giữ target_sha256_snapshot
mark stale/unresolved
queue re-resolve
```

## 8.2. Candidate API

Kiểm tra endpoint:

```http
GET /api/projects/{id}/graph/candidates/{relation}/{edge_id}
```

Expected:

```text
project scope đúng
candidate rank ổn định
target path/symbol đúng
reason có thể giải thích
checksum/version có mặt
```

## 8.3. Exact filter

Mặc định:

```text
chỉ resolved/current revision
```

Opt-in mới trả:

```text
ambiguous
unresolved
stale
unsupported
```

---

# 9. P1 — Trace limits bằng fixture lớn

R7 chưa chạm được trace limit vì project 10 không có outgoing exact edge. R8 phải tạo fixture graph đủ lớn.

## 9.1. Fixture chain

Tạo chain hoặc fan-out:

```text
root -> node_1 -> node_2 -> ... -> node_N
root -> branch_1..branch_N
```

## 9.2. Acceptance tests

Kiểm tra:

```text
max_depth
max_nodes
max_edges
max_files
timeout
```

Expected khi đạt giới hạn:

```json
{
  "truncated": true,
  "truncation_reason": "max_depth|max_nodes|max_edges|max_files|timeout"
}
```

Trace không được:

- scan vô hạn;
- trả duplicate node/edge;
- đi qua project khác;
- trả stale edge như exact mặc định.

## 9.3. Timeout test

Dùng fixture/query deterministic, không phụ thuộc timing quá ngắn. Nếu cần, dùng test seam để inject timeout thay vì đặt timeout 1ms gây flaky test.

---

# 10. P1 — Rebuild lại project 10 sau khi sửa

Chỉ chạy sau khi unit/fixture/integration tests pass.

## 10.1. Baseline mới

Ghi:

```text
project status
worker status
index_version
graph_version
index jobs pending/processing/failed
reconciliation jobs pending/processing/failed
file/symbol/scope/binding counts
resolved/ambiguous/unresolved/stale counts
```

## 10.2. Rebuild an toàn

```text
1. Dừng worker project 10 nếu đang chạy.
2. Xác nhận worker đã dừng.
3. Chạy rebuild qua CLI chính thức.
4. Khởi động worker project 10.
5. Theo dõi index jobs tới terminal state.
6. Theo dõi reconciliation jobs tới terminal state.
7. Kiểm tra failed jobs mới.
8. Kiểm tra version/checksum/API.
9. Dừng worker graceful.
```

Không xóa failed history cũ. Phân biệt:

```text
failed history cũ
failed job mới của R8
```

## 10.3. Tiêu chí project 10

R8 project 10 pass operational nếu:

```text
- không có failed job mới chưa giải thích;
- deadlock mới được retry bounded hoặc ghi rõ failed sau max attempts;
- index/graph version không lùi;
- worker không cross-project;
- source không bị mutation;
- reconciliation terminal;
- API status phản ánh version mới.
```

Project 10 không bắt buộc phải có tỷ lệ resolved cao như fixture. Semantic correctness phải đánh giá bằng fixture deterministic.

---

# 11. Full validation R8

Chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast
```

Bổ sung nếu có:

```bash
cargo test --test graph_reconciliation
cargo test --test worker_watcher
cargo test --test file_service
cargo test --test projects_api
cargo test --test appsettings_api
```

R8 report phải ghi:

```text
passed
failed
ignored
fixture tests
integration tests
project 10 smoke result
```

Không coi warning dead-code là failure nếu không ảnh hưởng behavior, nhưng phải ghi lại. Không coi failed test là warning.

---

# 12. Bảng nghiệm thu R8

| Nhóm | Tiêu chí | Bằng chứng | Trạng thái |
|---|---|---|---|
| File retry | Error 1205/1213 retry bounded | injected/DB integration test | pending |
| Failed jobs | Job mới không fail không giải thích | project 10 rebuild | pending |
| Rust exact | Import/call/method basic resolved | deterministic fixture | pending |
| Ambiguous | Candidate list được lưu | fixture/API test | pending |
| Dependency | Dependency target được trả đúng | fixture/API test | pending |
| Trace | Limits tạo truncated result | large fixture | pending |
| Re-index | SHA/symbol/scope/binding cập nhật | project 10 smoke | pending |
| Reconcile | Jobs terminal và graph version tăng | queue/metadata query | pending |
| Scope | Không cross-project | integration/API test | pending |
| Source safety | Không source mutation | checksum/git check | pending |
| Full tests | Không failure chưa phân loại | cargo test all-targets | pending |

Chỉ chuyển `pending -> PASS` khi có output/test evidence thực tế.

## 13. Definition of Done R8

### Index worker

- Retry deadlock/lock wait có giới hạn.
- Permanent error không retry vô hạn.
- Failed history được giữ.
- Projection cũ an toàn khi retry thất bại.
- Không duplicate sau retry.

### Semantic resolver

- Rust basic imports/calls/methods exact trên fixture.
- Ambiguous candidate không chọn sai.
- Candidate list và evidence truy xuất được.
- Dynamic/unsupported behavior có status/reason.

### Dependencies/trace

- Dependency candidate có dữ liệu kiểm chứng.
- Test coverage không self-map giả.
- Trace limits được test bằng fixture đủ lớn.
- API trả checksum/status/version.

### Project 10

- Rebuild thật chạy qua CLI.
- Worker thật xử lý queue.
- Reconciliation thật hoàn tất.
- Không có failed job mới chưa giải thích.
- Version/checksum hợp lệ.
- Worker shutdown an toàn.

### Validation

- Full test suite pass hoặc mọi exception được phân loại/phê duyệt.
- Source mutation check pass.
- R8 report có baseline/post-rebuild và evidence.

## 14. Release gate R8

### PASS

Chỉ đánh dấu R8 `PASS` khi:

```text
- index retry tests pass;
- Rust semantic fixture exact tests pass;
- ambiguous candidate persistence pass;
- dependency/trace tests pass;
- project 10 rebuild không có failed job mới chưa giải thích;
- worker/reconciliation terminal;
- full validation pass;
- source không bị mutation ngoài thay đổi code có chủ đích.
```

### PARTIAL

Dùng `PARTIAL` nếu:

```text
- worker/index operational pass;
- fixture semantic pass một phần;
- còn dependency hoặc trace test chưa hoàn tất;
- còn failed jobs lịch sử nhưng job mới sạch;
- project 10 semantic coverage thấp nhưng fixture chính xác.
```

### BLOCKED

Dùng `BLOCKED` nếu:

```text
- worker không start;
- rebuild không tạo jobs;
- retry làm mất job hoặc duplicate projection;
- graph version lùi;
- cross-project access;
- source bị mutation ngoài ý muốn;
- failed job mới không thể giải thích;
- full test có regression chưa phân loại.
```

## 15. Thứ tự thực hiện R8

```text
1. Implement bounded retry cho file projection.
2. Viết tests 1205/1213, permanent error và transaction cleanup.
3. Tạo deterministic Rust graph fixture.
4. Sửa Rust resolver cho basic exact imports/calls/methods.
5. Tạo ambiguous candidate fixture và kiểm tra persistence/API.
6. Xác định và sửa dependency candidate pipeline.
7. Tạo large graph fixture để nghiệm thu trace limits.
8. Chạy full validation.
9. Rebuild lại project 10 qua CLI.
10. Chạy worker và reconciliation project 10.
11. Kiểm tra failed jobs mới, version, checksum và API.
12. Dừng worker graceful.
13. Ghi báo cáo R8 PASS/PARTIAL/BLOCKED.
```

## Kết luận

R7 đã chứng minh hệ thống có thể rebuild và chạy worker trên project 10, nhưng chưa chứng minh semantic graph chính xác. R8 phải sửa theo hai hướng song song:

```text
Production reliability
  -> bounded index retry
  -> failed job handling
  -> worker/reconciliation stability

Semantic correctness
  -> deterministic fixture
  -> Rust exact resolution
  -> ambiguous evidence
  -> dependency graph
  -> trace limits
```

Không dùng số lượng edge trên project 10 làm tiêu chí duy nhất. R8 chỉ có giá trị khi kết hợp:

```text
fixture expected graph
+ project 10 operational smoke
+ full validation
+ checksum/version evidence
```
