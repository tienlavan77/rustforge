# Nghiệm thu và hướng dẫn sửa Code Index/Code Graph — R6

> R6 được xây dựng từ:
>
> - [`docs/code-index-graph-issue-r5.md`](code-index-graph-issue-r5.md) — yêu cầu R5.
> - [`docs/code-index-graph-issue-r5-rp.md`](code-index-graph-issue-r5-rp.md) — báo cáo triển khai R5.
>
> R5 đã có compare-and-publish foundation và sửa full validation của AppSettings test. R6 tập trung nghiệm thu behavior thực tế, không chỉ kiểm tra code path.

## 1. Kết luận nghiệm thu R5

### 1.1. Đã đạt ở mức foundation

```text
[PASS/FOUNDATION]
- Reconciliation job có base_index_version.
- Reconciliation job có base_graph_version.
- Publish có điều kiện project/index/graph version.
- Batch snapshot cũ bị từ chối.
- graph_version không được lùi.
- Reconciliation consumer đọc durable queue.
- Worker gọi reconciliation consumer.
- Job deduplication phân biệt requested_index_version.
- tests/appsettings_api.rs đã tạo Admin token đúng contract.
- cargo fmt --check PASS.
- cargo check --all-targets PASS.
- cargo test --lib PASS.
- cargo test --test appsettings_api PASS.
- cargo test --test file_service PASS.
- cargo test --test worker_watcher PASS.
```

### 1.2. Chưa đủ điều kiện nghiệm thu production

```text
[PENDING]
- Hai batch concurrent A/B có integration test thật.
- Crash consistency giữa edge replacement và metadata publish.
- Deadlock/lock wait retry bounded.
- Ambiguous candidate persistence.
- Rust semantic resolver đầy đủ.
- Reverse invalidation cho rename/delete/export/signature.
- Graph API semantic đầy đủ.
- Migration up/down trên database riêng.
- Full cargo test --all-targets sau toàn bộ integration suite.
```

### 1.3. Trạng thái chính xác

```text
R5 compare-and-publish foundation: implemented
R5 reconciliation consumer: implemented/foundation
R5 full validation correction: implemented
R5 trustworthy semantic graph: not accepted
R5 production-ready graph: not accepted
```

Không được dùng từ `completed` hoặc `production-ready` cho toàn bộ Code Graph khi các mục pending chưa có test nghiệm thu.

---

# 2. Mục tiêu R6

R6 có hai nhiệm vụ:

```text
1. Nghiệm thu độc lập các behavior R5 đã báo cáo.
2. Sửa các phần còn pending để đạt release gate.
```

Nguyên tắc nghiệm thu:

```text
Code path có tồn tại != behavior đã được chứng minh
Test unit pass != concurrency đã an toàn
Target ID tồn tại != semantic resolution đúng
Queue có bảng != queue recovery đã hoạt động
```

Mọi claim R6 phải có:

```text
implementation path
integration test
expected result
observed result
```

---

# 3. P0 — Chạy full validation trước khi sửa tiếp

## 3.1. Commands bắt buộc

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets
```

Nếu test cần database:

```text
- ghi rõ database được dùng;
- chạy migration hiện tại;
- ghi project fixture;
- ghi test pass/fail/skip;
- không gọi PARTIAL là PASS.
```

## 3.2. Phân loại failure

Mỗi failure phải được phân loại:

```text
code regression
fixture/data issue
authentication contract issue
database/environment issue
known unsupported behavior
```

Không bỏ qua failure bằng cách disable test hoặc nới expectation không có lý do.

## 3.3. Validation report

R6 report phải ghi số test thực tế:

```text
cargo test --all-targets
  passed: N
  failed: N
  ignored: N
```

Kèm danh sách test integration liên quan:

```text
compare_and_publish_old_batch_rejected
reconciliation_crash_recovery
bounded_deadlock_retry
ambiguous_candidate_persistence
rust_semantic_resolution
reverse_invalidation
migration_up_down
```

---

# 4. P0 — Nghiệm thu compare-and-publish bằng integration test

R5 báo cáo đã có implementation nhưng chưa có concurrency acceptance test. R6 phải kiểm tra behavior với database thật/test database.

## 4.1. Test batch A/B

Kịch bản:

```text
1. Tạo project fixture.
2. Tạo index_version = 10, graph_version = 20.
3. Claim batch A với base=(10,20).
4. Tạo source revision mới và index_version = 11.
5. Claim batch B với base=(11,20 hoặc version mới hợp lệ).
6. Publish batch B.
7. Publish batch A sau batch B.
```

Kết quả bắt buộc:

```text
Batch B = success
Batch A = stale/rejected/retryable
Metadata không lùi graph_version
Graph không chứa kết quả cũ của A
```

## 4.2. Kiểm tra atomicity

Mô phỏng lỗi tại các điểm:

```text
sau staging edge
sau delete edge cũ
sau insert edge mới
trước metadata update
sau metadata update trước commit
```

Kết quả bắt buộc:

```text
transaction rollback khi lỗi;
không có edge mới một phần;
metadata không báo graph version đã publish nếu commit thất bại;
edge và metadata không mâu thuẫn.
```

Nếu hiện tại edge replacement và metadata update nằm ở transaction khác nhau, phải sửa boundary trước khi gọi R6 pass.

## 4.3. Version monotonicity

Tạo invariant test:

```text
new_graph_version >= old_graph_version
new_index_version >= old_index_version
```

Test phải fail nếu publish làm version lùi.

## 4.4. Idempotency

Chạy cùng batch hai lần:

```text
project_id + base_index_version + resolver_version
```

Expected:

```text
không duplicate edge;
không duplicate candidate;
status giống nhau;
checksum giống nhau;
không tăng version vô hạn khi facts không đổi.
```

---

# 5. P0 — Nghiệm thu queue consumer và crash recovery

## 5.1. Hai consumer cùng claim

Tạo hai worker concurrent trên cùng project/job.

Expected:

```text
chỉ một worker claim job;
worker còn lại không xử lý duplicate;
lease được ghi đúng;
complete/fail chỉ tác động job đã claim.
```

## 5.2. Process chết khi đang processing

Mô phỏng:

```text
1. Worker claim job.
2. Worker chết trước complete.
3. Lease hết hạn.
4. Worker mới claim lại.
5. Job hoàn tất hoặc chuyển failed đúng attempts.
```

Expected:

```text
không mất job;
không claim trước khi lease hết hạn;
attempts tăng đúng;
job vượt max_attempts chuyển failed.
```

## 5.3. Reconciliation consumer restart

Mô phỏng process restart sau:

```text
claim reconciliation job
index facts load
edge resolution
metadata publish
```

Expected:

```text
job có thể retry hoặc đã completed rõ ràng;
không để job processing vĩnh viễn;
không tạo graph duplicate;
không làm graph_version lùi.
```

## 5.4. Scope isolation

Tạo job cho project A và B, chạy worker A.

Expected:

```text
worker A chỉ claim job A;
không đọc facts B;
không cập nhật metadata B;
không ghi receipt B.
```

---

# 6. P0 — Bounded deadlock/lock wait retry

R5 report chưa đạt phần này. R6 phải implement và test.

## 6.1. Retry policy

Chỉ retry lỗi transient:

```text
ER_LOCK_DEADLOCK
ER_LOCK_WAIT_TIMEOUT
```

Gợi ý:

```text
attempt 1: 100ms
attempt 2: 250ms
attempt 3: 500ms
attempt 4: failed
```

Có jitter khi chạy nhiều worker.

## 6.2. Transaction cleanup

Trước khi backoff:

```text
rollback transaction;
release connection/lock;
không sleep trong transaction;
retry bằng transaction mới.
```

## 6.3. Không retry lỗi permanent

Không retry vô hạn:

```text
parser error
invalid source
foreign key error
permission error
unsupported language
schema error
```

Các lỗi này phải chuyển job về `failed` hoặc `skipped` theo contract.

## 6.4. Test bằng injected error

Nếu khó tạo deadlock deterministic, thêm test seam để inject database error. Không đánh dấu retry pass chỉ bằng test unit của một helper backoff; cần kiểm tra job state và transaction lifecycle.

Expected:

```text
retry count đúng;
backoff có giới hạn;
job failed sau max attempts;
receipt có error cuối;
không mất job;
không giữ connection trong sleep.
```

---

# 7. P0 — Rust semantic resolver

## 7.1. Symbol identity và hierarchy

Phải phân biệt:

```text
src/a.rs::find
src/repository.rs::UserRepository::find
src/repository.rs::Repository::find
```

Kiểm tra:

- `parent_symbol_id` đúng.
- `impl` nối tới type/trait.
- Method không dùng name ngắn làm identity.
- Module path được lưu.
- Signature hash được cập nhật khi signature đổi.

## 7.2. Import/module fixtures

Bắt buộc:

```rust
use crate::foo::Bar;
use super::foo::Bar;
use self::foo::Bar;
use crate::foo::{Bar, Baz};
use crate::foo::Bar as LocalBar;
use crate::foo::*;
```

Module layout:

```text
src/lib.rs
src/foo.rs
src/foo/mod.rs
src/foo/bar.rs
```

## 7.3. Method/receiver fixtures

```rust
fn run(repo: &UserRepository) {
    repo.find();
}
```

Expected:

```text
caller = run
receiver = repo
receiver_type = UserRepository
method = find
status = resolved nếu target duy nhất
```

Trait/dynamic dispatch phải là:

```text
ambiguous hoặc unresolved
reason = dynamic_dispatch/missing_type_evidence
```

## 7.4. Resolver không được chọn first match

Thêm regression test có hai symbol cùng name. Expected:

```text
status = ambiguous hoặc unresolved
candidate list chứa target phù hợp
target_symbol_id không trỏ bừa một symbol
```

---

# 8. P0 — Ambiguous candidate persistence và evidence

## 8.1. Candidate table

Nếu chưa có, tạo bảng tương đương:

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
edge.status = ambiguous
edge.target_symbol_id = NULL
candidate rows = toàn bộ candidate
```

## 8.2. Candidate lifecycle

Khi source projection được thay thế:

```text
xóa candidate cũ của source edge;
insert candidate mới;
không để candidate orphan;
```

Khi target bị xóa:

```text
giữ snapshot identity;
đánh dấu candidate stale/unresolved;
queue re-resolution.
```

## 8.3. Evidence query

API/repository phải lấy được:

```text
source path/range
source checksum
target path/symbol
target checksum
resolution method/reason
confidence
resolver version
index version
graph version
```

---

# 9. P1 — Reverse invalidation và re-resolve

## 9.1. Checksum change

Khi target checksum đổi:

```text
1. Mark import/dependency edges stale.
2. Mark calls/references liên quan stale nếu symbol contract đổi.
3. Lưu old/new checksum.
4. Tìm reverse dependents.
5. Enqueue reconcile jobs.
6. Re-resolve sau target projection mới commit.
```

## 9.2. Rename/delete

Phải giữ:

```text
target_path_snapshot
target_symbol_key_snapshot
target_sha256_snapshot
```

Không tự trỏ edge sang symbol mới cùng tên nếu không có binding evidence.

## 9.3. Export/signature change

Queue:

```text
importers
bindings
callers
references
tests
```

## 9.4. Resolver version change

Khi resolver version mới:

```text
find old resolver edges
queue re-resolution
publish graph version mới
```

## 9.5. Integration test

Một test phải chứng minh toàn bộ flow:

```text
target change
  -> stale edge
  -> dependent queue
  -> reconcile
  -> resolved/ambiguous/unresolved mới
```

Chỉ đánh dấu stale mà không re-resolve không đạt nghiệm thu.

---

# 10. P1 — Graph API semantic đầy đủ

Bổ sung và nghiệm thu:

```http
GET /api/projects/{id}/graph/callees
GET /api/projects/{id}/graph/references
GET /api/projects/{id}/graph/dependencies
GET /api/projects/{id}/graph/tests
GET /api/projects/{id}/graph/impact
POST /api/projects/{id}/graph/trace
```

Response phải có:

```text
source/target path
source/target symbol
relation
line/range
status
reason
confidence
source/target checksum
index_version
graph_version
```

## 10.1. Exact default

Mặc định chỉ trả:

```text
resolution_status = resolved
```

Các status khác phải opt-in:

```text
ambiguous
unresolved
stale
unsupported
```

## 10.2. Trace safety

Bắt buộc:

```text
max_depth
max_nodes
max_edges
max_files
timeout
```

Khi bị giới hạn:

```json
{
  "truncated": true,
  "truncation_reason": "max_nodes"
}
```

## 10.3. Cross-project API test

Tạo project A/B có symbol cùng tên. Gọi API của A.

Expected:

```text
chỉ trả graph A;
không lộ path/symbol/checksum B;
không resolve target B.
```

---

# 11. P1 — Migration up/down và dữ liệu cũ

## 11.1. Database mới

```text
migration up
verify tables/indexes/foreign keys
seed project/index/job/edge
verify queries
```

## 11.2. Database cũ

```text
load schema trước R4/R5
run migrations mới
verify dữ liệu cũ không mất
verify metadata default hợp lệ
```

## 11.3. Down migration

Chỉ chạy trên database test riêng:

```text
up -> verify -> down -> verify clean state
```

Không chạy down migration trên database hiện tại nếu chưa backup/phê duyệt.

## 11.4. Backfill edge cũ

Edge cũ có `target_symbol_id` không tự động thành `resolved`. Phải:

```text
legacy/unresolved
  -> reconcile bằng resolver version mới
  -> ghi evidence/checksum/version
```

---

# 12. P1 — Full validation sau sửa

Chạy cuối phase:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets
```

Bổ sung:

```bash
cargo test --lib
cargo test --test file_service
cargo test --test worker_watcher
cargo test --test appsettings_api
```

R6 report phải ghi output thực tế, không chỉ ghi PASS theo kỳ vọng.

Nếu còn failure:

```text
- ghi test/path;
- ghi expected/actual;
- phân loại root cause;
- ghi workaround hoặc fix;
- không tuyên bố release gate pass.
```

---

# 13. Project 10 operational smoke test

## 13.1. Trước khi chạy

```text
1. Xác nhận project 10 tồn tại và active.
2. Kiểm tra worker project 10 đang chạy hay không.
3. Kiểm tra pending/processing/failed index jobs.
4. Kiểm tra pending/processing/failed reconciliation jobs.
5. Ghi index_version/graph_version.
6. Kiểm tra database lock và connection.
```

## 13.2. Rebuild an toàn

```text
1. Dừng worker project 10 nếu clean rebuild yêu cầu lock ổn định.
2. Xác nhận không còn process worker project 10.
3. Tạo durable rebuild jobs.
4. Chạy batch giới hạn.
5. Theo dõi deadlock/retry/failed jobs.
6. Chạy reconciliation consumer.
7. Kiểm tra receipt và version monotonicity.
8. Bật lại worker.
9. Theo dõi queue sau restart.
```

## 13.3. Tiêu chí pass

```text
- Không mất job.
- Không duplicate active processing.
- Không cross-project.
- Restart tiếp tục xử lý.
- graph_version không lùi.
- Deadlock retry bounded.
- Receipt phản ánh đúng trạng thái.
- Stale edges có queue re-resolve.
```

---

# 14. Bảng nghiệm thu R6

| Nhóm | Tiêu chí | Bằng chứng bắt buộc | Trạng thái ban đầu |
|---|---|---|---|
| Publish | Batch cũ bị từ chối | concurrency integration test | pending |
| Atomicity | Edge/metadata không lệch | crash consistency test | pending |
| Queue | Job recovery sau crash | worker integration test | pending |
| Retry | Deadlock retry bounded | injected DB error test | pending |
| Rust | Module/binding/method đúng | fixture expected edges | pending |
| Ambiguous | Candidate list được lưu | repository/API test | pending |
| Invalidation | Target đổi được re-resolve | end-to-end fixture | pending |
| API | Trace/status/version đúng | API integration test | pending |
| Migration | Up/down an toàn | isolated DB test | pending |
| Full validation | Không có failure chưa phân loại | `cargo test --all-targets` | pending |
| Project 10 | Rebuild không deadlock không kiểm soát | operational smoke test | pending |

Chỉ chuyển sang `PASS` khi có output/test evidence thực tế.

---

# 15. Definition of Done R6

## Concurrency

- Có integration test batch A/B.
- Batch cũ không ghi đè batch mới.
- Edge và metadata publish atomic.
- Version không lùi.
- Reconcile idempotent.

## Queue/reliability

- Consumer recovery sau restart.
- Lease/max attempts hoạt động.
- Không duplicate active job.
- Deadlock/lock wait retry bounded.
- Permanent error không retry vô hạn.

## Semantic graph

- Rust module/import/binding/method fixtures pass.
- Ambiguous candidates được persist.
- Evidence/checksum/version truy xuất được.
- Reverse invalidation có queue re-resolve.
- Rename/delete/export/signature được kiểm thử.

## API

- Có callers/callees/references/dependencies/tests/impact/trace.
- Exact relation mặc định chỉ là `resolved`.
- Trace có depth/node/edge/file/timeout limits.
- Response có path/symbol/status/checksum/version.
- Cross-project isolation pass.

## Validation/operations

- Migration up/down test database riêng pass.
- Full test suite pass hoặc exception được phê duyệt rõ.
- Project 10 smoke test pass.
- Receipt và metrics phản ánh đúng lifecycle.

## Release gate

Không gọi R6 là `production-ready` nếu thiếu một trong các phần:

```text
concurrency acceptance
atomic publish/crash consistency
bounded retry
semantic fixture acceptance
ambiguous evidence
reverse re-resolution
full validation
```

---

# 16. Thứ tự sửa R6

```text
1. Chạy full validation và ghi output thực tế.
2. Viết batch A/B concurrency test.
3. Kiểm tra atomic edge/metadata publish.
4. Viết queue crash-recovery test.
5. Implement bounded deadlock retry.
6. Hoàn thiện Rust semantic resolver.
7. Persist ambiguous candidates/evidence.
8. Hoàn thiện reverse invalidation và re-resolve.
9. Hoàn thiện Graph API/trace/impact.
10. Chạy migration up/down và backfill tests.
11. Chạy Project 10 operational smoke test.
12. Cập nhật bảng nghiệm thu bằng kết quả thực tế.
13. Chỉ phát hành khi release gate pass.
```

## Kết luận

R5 đã có foundation quan trọng, nhưng báo cáo R5 vẫn xác nhận các phần khó nhất chưa được nghiệm thu. R6 phải ưu tiên **bằng chứng behavior thực tế**:

```text
implementation path
  + integration test
  + concurrency/crash evidence
  + semantic fixture
  + operational result
```

Kết quả mong muốn của R6 là một Code Graph không chỉ có version metadata, mà còn:

```text
không ghi đè concurrent batch
không retry vô hạn
không chọn sai semantic target
lưu được ambiguous evidence
re-resolve được stale dependency
trả được graph projection kiểm chứng được
và có kết quả full validation rõ ràng
```
