# Hướng dẫn xử lý Code Index và Code Graph — R5

> R5 được xây dựng từ:
>
> - [`docs/code-index-graph-issue-r4.md`](code-index-graph-issue-r4.md) — yêu cầu triển khai R4.
> - [`docs/code-index-graph-issue-r4-rp.md`](code-index-graph-issue-r4-rp.md) — báo cáo kết quả R4.
>
> R4 đã có durable reconciliation consumer và snapshot/version metadata foundation. R5 tập trung hoàn thiện release gate: compare-and-publish, concurrency safety, semantic resolution, bounded retry, reverse invalidation và full acceptance tests.

## 1. Trạng thái sau R4

### Đã có

- Durable reconciliation consumer.
- `ReconciliationJob` model.
- Claim pending/expired lease.
- Max attempts và lease cleanup.
- Worker gọi reconciliation consumer.
- `base_index_version`.
- `base_graph_version`.
- `resolver_version`.
- Tách `index_version` và `graph_version`.
- Migration R4 đã chạy trên MariaDB hiện tại.
- Library, file service và worker watcher tests đang pass.

### Chưa đạt release gate

```text
Compare-and-publish có điều kiện đầy đủ
Concurrency test chống batch cũ ghi đè
Deadlock/lock wait retry bounded
Ambiguous candidate persistence
Rust semantic resolver đầy đủ
Reverse invalidation rename/export/signature
Graph API trace/impact/callees/dependencies/tests
Migration up/down test database riêng
Full test suite
```

R5 chỉ được gọi là hoàn tất khi các phần trên có implementation và test chứng minh behavior.

---

# 2. Mục tiêu R5

R5 phải chuyển hệ thống từ:

```text
Durable reconciliation consumer + version metadata foundation
```

lên:

```text
Concurrency-safe, semantically verifiable graph foundation
```

Mục tiêu cụ thể:

1. Batch reconciliation cũ không ghi đè batch mới.
2. Graph version chỉ publish sau transaction hợp lệ.
3. Deadlock và lock wait timeout được retry có giới hạn.
4. Rust resolver không resolve sai khi trùng tên.
5. Ambiguous candidate được lưu và truy xuất.
6. Target change/delete/rename queue re-resolve đúng dependents.
7. Graph API trả status, evidence, checksum và version.
8. Full validation được phân loại và xử lý rõ.

---

# 3. P0 — Hoàn thiện compare-and-publish

R4 report xác nhận phần này chưa hoàn thành. Đây là blocker quan trọng nhất của R5.

## 3.1. Snapshot khi claim job

Khi claim reconciliation job, phải cố định:

```text
project_id
job_id
base_index_version
base_graph_version
resolver_version
```

Resolver chỉ được đọc facts thuộc snapshot đã claim.

## 3.2. Publish có điều kiện optimistic locking

Khi batch hoàn tất, phải publish bằng điều kiện version:

```sql
UPDATE code_index_metadata
SET graph_version = ?,
    resolver_version = ?,
    updated_at = CURRENT_TIMESTAMP(6)
WHERE project_id = ?
  AND index_version = ?
  AND graph_version = ?
```

Trong đó hai version cuối là `base_index_version` và `base_graph_version` của batch.

Nếu affected rows bằng `0`:

```text
batch stale
  -> rollback transaction
  -> không complete như success
  -> enqueue retry với snapshot mới
```

Không được ghi graph result của batch cũ vào metadata hiện tại.

## 3.3. Atomic edge replacement

Graph edge replacement và publish metadata phải cùng transaction hoặc có cơ chế staging rõ ràng:

```text
staging graph result
  -> validate snapshot
  -> replace/publish edges
  -> update graph metadata
  -> commit
```

Nếu commit lỗi:

```text
edge mới không được nhìn thấy một phần
metadata graph version không được tăng
```

## 3.4. Idempotency

Reconcile cùng:

```text
project_id + base_index_version + resolver_version
```

nhiều lần phải cho cùng logical edge set, không duplicate edge/candidate.

Nếu không có facts mới, không tăng graph version vô hạn.

---

# 4. P0 — Test concurrency

## 4.1. Batch cũ không được ghi đè batch mới

Test scenario:

```text
1. Batch A claim index_version=10, graph_version=20.
2. Source đổi, batch B claim index_version=11.
3. Batch B publish thành công.
4. Batch A hoàn tất sau đó và cố publish.
```

Expected:

```text
Batch B = success
Batch A = stale/retry
code_index_metadata.graph_version không lùi
Graph không chứa kết quả cũ của A
```

## 4.2. Hai worker claim cùng job

Test với hai worker concurrent:

```text
- chỉ một worker claim được job;
- worker còn lại không xử lý duplicate;
- lease hết hạn mới cho phép worker khác recovery.
```

## 4.3. Crash giữa edge write và publish

Mô phỏng process chết ở các điểm:

```text
sau staging
sau edge replacement
trước metadata update
sau metadata update trước commit
```

Expected:

```text
sau restart graph không ở trạng thái nửa cũ/nửa mới;
job có thể retry;
metadata và edge version không mâu thuẫn.
```

## 4.4. Version monotonicity

Bổ sung invariant:

```text
graph_version mới >= graph_version cũ
index_version không giảm
```

Test phải fail nếu version bị lùi.

---

# 5. P0 — Bounded deadlock và lock-wait retry

R4 report xác nhận retry chưa triển khai đầy đủ.

## 5.1. Chỉ retry transient database errors

Retry tối đa các lỗi:

```text
ER_LOCK_DEADLOCK
ER_LOCK_WAIT_TIMEOUT
```

Không retry vô hạn hoặc retry parser/validation/foreign-key lỗi.

## 5.2. Backoff và jitter

Gợi ý contract:

```text
attempt 1 -> 100ms
attempt 2 -> 250ms
attempt 3 -> 500ms
attempt 4 -> failed
```

Có jitter khi nhiều worker cùng retry.

## 5.3. Transaction cleanup

Trước khi backoff:

```text
- rollback transaction lỗi;
- trả connection về pool;
- không giữ lock;
- không sleep bên trong transaction.
```

## 5.4. Retry observability

Mỗi retry phải ghi:

```text
project_id
job_id
attempt
error code
backoff
resolver/index phase
```

Sau max attempts:

```text
job = failed
receipt ghi error cuối cùng
không retry vô hạn
```

## 5.5. Tests

- Deadlock giả lập retry đúng số lần.
- Lock timeout retry đúng số lần.
- Parser error không retry.
- Foreign key error không retry.
- Không giữ transaction trong thời gian backoff.
- Job failed có thể được xem và xử lý theo operator policy.

---

# 6. P0 — Rust semantic resolver và ambiguous candidates

## 6.1. Symbol identity

Phải phân biệt:

```text
src/a.rs::find
src/repository.rs::UserRepository::find
src/repository.rs::Repository::find
```

Yêu cầu:

- parent type/trait/impl được lưu.
- method không chỉ dùng tên ngắn.
- module path được lưu.
- signature hash được dùng khi cần.
- scope được giữ qua re-index.

## 6.2. Module/import resolution

Phải test:

```rust
use crate::foo::Bar;
use super::foo::Bar;
use self::foo::Bar;
use crate::foo::{Bar, Baz};
use crate::foo::Bar as LocalBar;
use crate::foo::*;
```

Phải hỗ trợ module convention:

```text
foo.rs
foo/mod.rs
nested modules
```

## 6.3. Binding/method resolution

Với:

```rust
fn run(repo: &UserRepository) {
    repo.find();
}
```

phải giữ được:

```text
caller = run
receiver = repo
receiver_type = UserRepository
method = find
```

Nếu type không đủ:

```text
status = ambiguous hoặc unresolved
reason = missing_type_evidence/dynamic_dispatch
```

## 6.4. Resolution order

```text
1. Local symbol trong scope.
2. Parameter/local binding.
3. Imported alias.
4. Qualified module path.
5. Receiver type + method.
6. Unique candidate trong module phù hợp.
7. Nhiều candidate -> ambiguous.
8. Không có candidate -> unresolved.
```

Không được fallback chọn symbol đầu tiên cùng tên.

## 6.5. Candidate persistence

Khi nhiều target phù hợp:

```text
edge.status = ambiguous
edge.target_symbol_id = NULL
candidate rows = toàn bộ target phù hợp
```

Bảng đề xuất:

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

## 6.6. Evidence contract

Mỗi edge phải truy xuất được:

```text
source path/range
source checksum
target path/symbol
target checksum
resolution method
resolution reason
confidence
resolver version
index version
graph version
```

---

# 7. P1 — Reverse invalidation đầy đủ

## 7.1. Target checksum change

```text
1. Mark import/dependency edges tới target stale.
2. Mark call/reference edges liên quan stale khi symbol bị ảnh hưởng.
3. Lưu checksum cũ/mới.
4. Tìm affected source paths qua reverse indexes.
5. Enqueue reconcile job.
6. Resolve lại sau target projection mới commit.
```

## 7.2. Rename/delete

Phải lưu:

```text
target_path_snapshot
target_symbol_key_snapshot
target_sha256_snapshot
```

Sau đó:

```text
mark stale/unresolved
queue dependents
không trỏ sang symbol cùng tên mới một cách tự động
```

## 7.3. Export/signature change

Phải queue:

```text
importers
bindings
callers
references
tests
```

## 7.4. Resolver version change

Khi resolver version đổi, phải có khả năng:

```text
find edges created by old resolver version
queue re-resolution
publish new graph version
```

---

# 8. P1 — Graph API còn thiếu

R5 cần bổ sung các endpoint còn thiếu:

```http
GET /api/projects/{id}/graph/callees
GET /api/projects/{id}/graph/references
GET /api/projects/{id}/graph/dependencies
GET /api/projects/{id}/graph/tests
GET /api/projects/{id}/graph/impact
POST /api/projects/{id}/graph/trace
```

Mỗi response phải có khi phù hợp:

```text
source path
source symbol
target path
target symbol
relation
line/range
status
reason
confidence
source checksum
target checksum
index version
graph version
```

## 8.1. Exact relation mặc định

Mặc định chỉ trả:

```text
resolution_status = resolved
```

Các status sau phải opt-in:

```text
ambiguous
unresolved
stale
unsupported
```

## 8.2. Trace limits

Trace phải nhận:

```text
max_depth
max_nodes
max_edges
max_files
timeout
```

Khi cắt bớt:

```json
{
  "truncated": true,
  "truncation_reason": "max_nodes"
}
```

## 8.3. Impact grouping

Tách riêng:

```text
direct_importers
callers
references
tests
ambiguous_candidates
stale_edges
```

---

# 9. P1 — Migration, backfill và full validation

## 9.1. Migration up/down

Chạy trên database test riêng:

```text
1. up từ database mới.
2. verify tất cả bảng/index/foreign key.
3. seed index/edge/job mẫu.
4. down.
5. verify clean state.
```

Không chạy down trên database hiện tại nếu chưa có backup/phê duyệt.

## 9.2. Dữ liệu cũ

Edge cũ có `target_symbol_id` không được tự động coi là resolved. Phải:

```text
status = legacy/unresolved
  -> backfill bằng resolver version mới
  -> ghi evidence/checksum/version
```

## 9.3. Full validation

R5 phải chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets
```

Nếu `tests/appsettings_api.rs` còn fail vì thiếu Admin token:

- cập nhật test tạo/login Admin token;
- giữ test unauthorized/forbidden cho user không đủ quyền;
- không tắt auth để làm test pass;
- ghi rõ kết quả sau khi sửa.

Không tuyên bố full validation pass khi còn test failure chưa được phân loại/phê duyệt.

---

# 10. P1 — Fixture và acceptance matrix

## 10.1. Rust

```text
tests/fixtures/graph/rust/
  basic_calls
  aliases
  nested_modules
  impl_methods
  trait_dispatch
  ambiguous_symbols
  deleted_target
  renamed_target
```

## 10.2. TypeScript

```text
tests/fixtures/graph/typescript/
  named_import
  default_import
  namespace_import
  re_export
  tsconfig_alias
  dynamic_call
```

## 10.3. PHP/CSS

```text
tests/fixtures/graph/php/
  namespace_use
  psr4_class
  static_method
  dynamic_dispatch

tests/fixtures/graph/css/
  stylesheet_import
  asset_import
```

## 10.4. Acceptance tests

R5 phải có test chứng minh:

1. Same name khác module không resolve nhầm.
2. Alias import resolve đúng.
3. Glob import tạo ambiguous candidates.
4. Receiver type rõ resolve đúng method.
5. Dynamic dispatch không tạo exact edge.
6. Target checksum đổi tạo stale edge.
7. Rename/delete queue reverse dependents.
8. Reconcile cùng snapshot idempotent.
9. Batch cũ không ghi đè batch mới.
10. Deadlock retry bounded.
11. Worker crash recovery.
12. Queue consumer xử lý job sau restart.
13. Job vượt max attempts chuyển failed.
14. Không cross-project.
15. Test coverage không self-map giả.
16. API trả checksum/status/version.
17. Trace tôn trọng depth/node/timeout.
18. Migration up/down pass database riêng.
19. Full test suite pass.

---

# 11. P2 — Project 10 operational smoke test

## 11.1. Trước rebuild

```text
1. Xác nhận project 10 active.
2. Kiểm tra worker project 10.
3. Kiểm tra queue pending/processing/failed.
4. Ghi index_version và graph_version.
5. Kiểm tra database lock/connection.
```

## 11.2. Rebuild an toàn

```text
1. Dừng worker project 10 nếu clean rebuild cần lock ổn định.
2. Xác nhận worker đã dừng.
3. Tạo durable rebuild jobs.
4. Chạy batch giới hạn.
5. Theo dõi deadlock/retry/failed.
6. Chạy reconciliation consumer.
7. Kiểm tra receipt và graph version.
8. Bật lại worker.
9. Theo dõi queue sau restart.
```

## 11.3. Acceptance

Phải chứng minh:

- Không mất job.
- Không duplicate active processing.
- Không cross-project.
- Restart tiếp tục xử lý.
- Graph version không lùi.
- Deadlock retry không vô hạn.
- Receipt phản ánh đúng status.

---

# 12. Definition of Done R5

## Compare-and-publish

- Có base index/graph snapshot.
- Publish có optimistic condition.
- Batch stale bị rollback/retry.
- Edge và metadata atomic.
- Version không lùi.

## Semantic graph

- Rust module/import/binding/method fixtures pass.
- Ambiguous candidates được persist.
- Evidence/checksum/version truy xuất được.
- Không resolve exact chỉ bằng name.
- Dynamic dispatch được đánh dấu đúng.

## Reliability

- Reconciliation consumer recovery pass.
- Deadlock/lock wait retry bounded.
- Lease/max attempts hoạt động.
- Không duplicate active job.
- Reverse invalidation queue re-resolve hoạt động.

## API

- Có callees/references/dependencies/tests/impact/trace.
- Có exact filter.
- Trace có limits và truncated response.
- Response có path/symbol/checksum/status/version.

## Validation

- Migration up/down test pass database riêng.
- Full fixture matrix pass.
- Concurrent reconciliation test pass.
- Crash recovery test pass.
- `cargo test --all-targets` pass.
- Project 10 operational smoke test pass.

## Release gate

Không được gọi R5 là `production-ready` nếu thiếu:

```text
compare-and-publish
concurrency tests
bounded retry
semantic acceptance fixtures
full validation
```

---

# 13. Thứ tự triển khai R5

```text
1. Implement optimistic compare-and-publish.
2. Viết concurrency/idempotency/crash consistency tests.
3. Implement bounded deadlock/lock-wait retry.
4. Hoàn thiện Rust semantic resolver.
5. Persist ambiguous candidates và evidence.
6. Hoàn thiện reverse invalidation.
7. Bổ sung Graph API còn thiếu và trace limits.
8. Chạy migration up/down và backfill tests.
9. Sửa tests/appsettings_api.rs và chạy full validation.
10. Chạy Project 10 operational smoke test.
11. Đánh giá Definition of Done và release gate.
```

## Kết luận

R4 đã tạo durable reconciliation consumer và version metadata. R5 phải chứng minh các behavior khó hơn:

```text
batch concurrent không ghi đè
edge/metadata commit atomic
retry không vô hạn
resolver không chọn sai target
ambiguous có candidate evidence
stale được queue re-resolve
API trả graph có thể kiểm chứng
full tests và operational smoke test pass
```

Chỉ khi các điều kiện này đạt, Code Index/Graph mới đủ cơ sở để được gọi là **concurrency-safe semantic graph foundation** và tiếp tục tiến tới production-ready.
