# Hướng dẫn xử lý Code Index và Code Graph — R4

> R4 được xây dựng từ:
>
> - [`docs/code-index-graph-issue-r3.md`](code-index-graph-issue-r3.md) — yêu cầu cấp cao.
> - [`docs/code-index-graph-issue-r3-rp.md`](code-index-graph-issue-r3-rp.md) — báo cáo triển khai R3.
>
> R3 đã hoàn thành durable queue và crash-recovery foundation cho index job. R4 tập trung vào các phần còn thiếu để đạt **trustworthy semantic graph** và tiến gần production readiness.

## 1. Trạng thái sau R3

### Đã có foundation

- Project-scoped index và graph.
- Checksum-aware indexing.
- Durable index jobs.
- Durable graph reconciliation jobs.
- Job lease, `locked_at` và `max_attempts`.
- Worker enqueue reconciliation sau file projection.
- Resolution metadata cơ bản.
- Reverse invalidation foundation.
- Parser facts cho Rust, JavaScript/TypeScript, PHP và CSS.
- Graph API foundation.
- Receipt và metrics foundation.

### Chưa hoàn tất

```text
Rust semantic resolver đầy đủ
Ambiguous candidate persistence
Concurrent reconciliation version protection
Reconciliation queue consumer độc lập
Bounded deadlock retry
Reverse invalidation đầy đủ cho rename/delete/export/signature
Graph API callees/references/dependencies/tests/impact/trace
Full fixture matrix
Migration up/down verification
Project 10 large rebuild smoke test
Full test suite không còn failure
```

R4 không được đánh dấu hoàn thành chỉ vì queue đã durable hoặc worker có lease recovery.

## 2. Mục tiêu R4

R4 phải đạt các mục tiêu sau:

```text
1. Semantic resolver có thể chứng minh target bằng scope/module/binding.
2. Ambiguous relation được lưu candidate list, không bị biến thành null không giải thích.
3. Reconciliation chạy từ durable queue, có snapshot/version protection.
4. Batch cũ không thể ghi đè graph mới.
5. Deadlock/lock wait timeout được retry bounded.
6. Rename/delete/export/signature change được re-resolve.
7. Graph API trả projection có checksum/status/version.
8. Fixture và integration tests chứng minh behavior.
9. Full validation được phân loại rõ, không che giấu failure.
```

---

# 3. P0 — Hoàn thiện reconciliation consumer

## 3.1. Tạo consumer độc lập

R3 mới có enqueue job. R4 phải có consumer đọc bảng reconciliation queue:

```text
code_graph_reconciliation_jobs
  -> claim pending/expired job
  -> load requested index version
  -> reconcile project/path scope
  -> publish result
  -> complete/fail job
```

Không coi `enqueue_job()` là đã có durable reconciliation nếu chưa có consumer thực sự xử lý job sau process restart.

Consumer cần có contract tương tự index worker:

```rust
pub async fn process_reconciliation_once(
    project_id: u64,
    pool: MySqlPool,
) -> Result<bool, AppError>;
```

## 3.2. Trạng thái queue

Phải hỗ trợ tối thiểu:

```text
pending
processing
completed
failed
```

Job `processing` quá lease phải quay lại retryable. Job vượt `max_attempts` phải chuyển `failed`, không retry vô hạn.

## 3.3. Deduplication chính xác

Deduplicate phải xét:

```text
project_id
scope_kind
path
requested_index_version
active status
```

Không được deduplicate hai job có version khác nhau nếu job mới cần reconcile source revision mới hơn.

## 3.4. Reconciliation receipt

Mỗi job phải ghi được:

```text
project_id
job_id
scope/path
requested_index_version
published_graph_version
resolved
ambiguous
unresolved
stale
unsupported
status
error_message
started_at
completed_at
```

---

# 4. P0 — Snapshot và compare-and-publish

R3 report xác nhận phần này chưa đạt. Đây là blocker trước khi chạy concurrency production.

## 4.1. Chụp snapshot trước reconcile

Khi claim job, ghi:

```text
base_index_version
base_graph_version
resolver_version
```

Graph resolver chỉ đọc facts thuộc snapshot đã chọn.

## 4.2. Publish có điều kiện

Khi reconcile hoàn tất, chỉ publish nếu metadata vẫn ở version dự kiến:

```sql
UPDATE code_index_metadata
SET graph_version = ?, updated_at = CURRENT_TIMESTAMP(6)
WHERE project_id = ?
  AND index_version = ?
  AND graph_version = ?
```

Nếu update không có row:

```text
batch stale -> rollback result -> enqueue retry
```

Không để batch cũ ghi đè graph mới.

## 4.3. Phân biệt index version và graph version

Không dùng một field cho hai ý nghĩa:

```text
index_version = version của file/symbol facts
 graph_version = version của resolved graph
```

Graph có thể đang `stale` nếu index version mới hơn graph version.

## 4.4. Idempotency

Reconcile cùng:

```text
project_id + base_index_version + resolver_version
```

phải cho cùng logical edge set. Không tạo duplicate hoặc tăng graph version vô hạn khi không có facts mới.

## 4.5. Test concurrency bắt buộc

Tạo test với hai reconciliation batch:

```text
Batch A đọc version 10
Batch B cập nhật version 11 và publish
Batch A cố publish kết quả cũ
```

Expected:

```text
Batch B thành công
Batch A bị từ chối/stale
Graph vẫn ở version 11
```

---

# 5. P0 — Hoàn thiện Rust semantic resolver

## 5.1. Symbol identity

Phải phân biệt được:

```text
src/a.rs::find
src/repository.rs::UserRepository::find
src/repository.rs::Repository::find
```

Yêu cầu:

- `parent_symbol_id` chính xác.
- `impl` nối được với type hoặc trait.
- Method không chỉ được định danh bằng `name`.
- Signature hash được lưu khi cần overload/identity.
- Scope/module không bị mất khi re-index.

## 5.2. Module và import

Phải test:

```rust
use crate::foo::Bar;
use super::foo::Bar;
use self::foo::Bar;
use crate::foo::{Bar, Baz};
use crate::foo::Bar as LocalBar;
use crate::foo::*;
```

`glob import` không được tự động thành exact target nếu có nhiều candidate.

## 5.3. Binding và method

Với:

```rust
fn run(repo: &UserRepository) {
    repo.find();
}
```

phải có facts:

```text
caller = run
receiver = repo
receiver_type = UserRepository
method = find
```

Nếu type không xác định:

```text
status = ambiguous hoặc unresolved
reason = missing_type_evidence/dynamic_dispatch
```

## 5.4. Resolver algorithm

Thứ tự bắt buộc:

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

Không được có fallback chọn symbol đầu tiên cùng tên.

---

# 6. P0 — Lưu ambiguous candidates và evidence

## 6.1. Candidate persistence

Nếu một relation có nhiều target phù hợp:

```text
edge.status = ambiguous
edge.target_symbol_id = NULL
candidate rows = toàn bộ target phù hợp
```

Cần tạo bảng hoặc cơ chế tương đương:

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

Không lưu candidate list dưới dạng text không có schema.

## 6.2. Evidence

Mỗi edge phải truy ra được:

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

Ví dụ method:

```text
import_alias
qualified_module_path
receiver_type
local_scope
unique_candidate
```

## 6.3. Confidence contract

```text
High:
  binding/module/type evidence duy nhất

Medium:
  candidate phù hợp nhưng thiếu một phần context

Low:
  heuristic hoặc dynamic context
```

`ambiguous`, `unresolved`, `stale`, `unsupported` không được coi là exact dù có confidence field.

---

# 7. P0 — Bounded deadlock retry

R3 report xác nhận deadlock retry chưa đạt.

## 7.1. Phân loại lỗi

Chỉ retry lỗi transient:

```text
ER_LOCK_DEADLOCK
ER_LOCK_WAIT_TIMEOUT
```

Không retry vô hạn các lỗi:

```text
parser error
invalid source
foreign key error
permission error
unsupported language
```

## 7.2. Backoff

Gợi ý:

```text
attempt 1 -> 100ms
attempt 2 -> 250ms
attempt 3 -> 500ms
attempt 4 -> failed
```

Thêm jitter khi nhiều worker đồng thời.

## 7.3. Receipt và log

Mỗi retry phải ghi:

```text
project_id
job_id
attempt
error code
backoff
```

Sau `max_attempts`, job phải chuyển `failed` và receipt phải có error cuối cùng.

## 7.4. Test

- Inject deadlock/lock timeout giả lập.
- Xác nhận retry đúng số lần.
- Xác nhận không retry parser error.
- Xác nhận không có transaction/connection bị giữ qua thời gian backoff.
- Xác nhận job không bị mất sau khi retry fail.

---

# 8. P1 — Reverse invalidation hoàn chỉnh

## 8.1. Target checksum change

Khi target file đổi checksum:

```text
1. Mark imports/dependencies tới target là stale.
2. Mark calls/references tới symbol bị ảnh hưởng là stale nếu cần.
3. Ghi target checksum cũ/mới.
4. Queue affected source paths.
5. Reconcile sau khi target facts mới commit.
```

## 8.2. Rename/delete

Khi target rename/delete:

```text
- giữ target_path_snapshot;
- giữ target_symbol_key_snapshot;
- giữ target_sha256_snapshot;
- mark stale/unresolved;
- enqueue dependents;
- không âm thầm trỏ sang symbol cùng tên khác.
```

## 8.3. Export/signature change

Phải queue:

```text
importers
bindings
callers
references
tests
```

Không chỉ đánh dấu file target đã đổi.

## 8.4. Parser/resolver version change

Khi `resolver_version` đổi, phải có khả năng queue re-resolution cho edges tạo bởi version cũ.

---

# 9. P1 — Hoàn thiện Graph API

R3 còn thiếu nhiều endpoint semantic. R4 cần triển khai theo thứ tự:

```http
GET /api/projects/{id}/graph/callees
GET /api/projects/{id}/graph/references
GET /api/projects/{id}/graph/dependencies
GET /api/projects/{id}/graph/tests
GET /api/projects/{id}/graph/impact
POST /api/projects/{id}/graph/trace
```

Mỗi relation response phải có:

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

## 9.1. Exact filter

Mặc định chỉ trả exact relation:

```text
resolution_status = resolved
```

Cho phép opt-in:

```text
include_ambiguous=true
include_unresolved=true
include_stale=true
min_confidence=high
```

## 9.2. Trace giới hạn

Trace bắt buộc nhận:

```text
max_depth
max_nodes
max_edges
max_files
timeout
```

Nếu cắt bớt:

```json
{
  "truncated": true,
  "truncation_reason": "max_nodes"
}
```

## 9.3. Impact grouping

Impact phải tách:

```text
direct_importers
callers
references
tests
ambiguous_candidates
stale_edges
```

Không gộp mọi relation thành một danh sách affected không giải thích.

---

# 10. P1 — Test mapping và coverage

## 10.1. Không self-map

Không ghi:

```text
test_file_id = source_file_id
```

nếu chưa có evidence source được test.

## 10.2. Evidence ưu tiên

```text
1. Explicit metadata/annotation.
2. Imported source module.
3. Symbol call trong test.
4. Module path.
5. Filename convention chỉ là candidate.
```

## 10.3. Test bắt buộc

- Test gọi symbol ở source A map tới A.
- Test gọi nhiều source tạo nhiều coverage relation.
- Test không có target hint không tạo self-edge.
- Target bị delete chuyển coverage edge stale.
- Project isolation được kiểm tra.

---

# 11. P1 — Fixture và integration acceptance

## 11.1. Rust fixtures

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

## 11.2. TypeScript fixtures

```text
tests/fixtures/graph/typescript/
  named_import
  default_import
  namespace_import
  re_export
  tsconfig_alias
  dynamic_call
```

## 11.3. PHP/CSS fixtures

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

## 11.4. R4 acceptance tests

Bắt buộc pass:

1. Same symbol name khác module không resolve nhầm.
2. Alias import resolve đúng.
3. Glob import tạo ambiguous candidate.
4. Receiver type rõ resolve đúng.
5. Dynamic dispatch không tạo exact edge.
6. Target checksum change tạo stale edge.
7. Rename/delete queue reverse dependents.
8. Reconcile cùng snapshot idempotent.
9. Batch cũ không ghi đè batch mới.
10. Deadlock retry bounded.
11. Worker crash recovery.
12. Không cross-project.
13. Test coverage không self-map giả.
14. API trả checksum/status/version.
15. Trace tôn trọng depth/node/timeout.
16. Migration up/down pass database riêng.
17. Reconciliation queue consumer tiếp tục xử lý sau process restart.
18. Job vượt max attempts chuyển failed.

---

# 12. P1 — Full validation và test authentication

## 12.1. Full validation bắt buộc

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets
```

Không ghi toàn bộ project pass khi `cargo test --all-targets` còn fail.

## 12.2. Sửa `tests/appsettings_api.rs`

R3 report ghi test này fail vì API yêu cầu Admin token nhưng test không cung cấp token.

Cần chọn một cách rõ ràng:

```text
- cập nhật test tạo/login Admin token;
- hoặc sửa test expectation nếu endpoint contract đã thay đổi;
- không tắt authentication chỉ để test pass.
```

Bắt buộc giữ test:

- user không có quyền bị `401/403` đúng contract;
- Admin hợp lệ nhận `201` hoặc status contract tương ứng.

R4 chỉ được coi validation pass khi failure này được sửa và toàn bộ test suite chạy thành công, hoặc được phân loại/chấp thuận rõ trong CI policy.

---

# 13. P1 — Migration và dữ liệu cũ

## 13.1. Test migration ba trạng thái

```text
1. Database mới.
2. Database đã có index cũ.
3. Database có edge cũ nhưng metadata chưa đầy đủ.
```

## 13.2. Backfill

Edge cũ có target ID không được tự động chuyển thành `resolved`. Phải chạy resolver version mới để xác nhận.

Nếu chưa xác nhận:

```text
status = legacy hoặc unresolved
```

## 13.3. Down migration

Chạy trong database test riêng:

```text
up -> verify schema/data -> down -> verify clean state
```

Không chạy down migration trên database đang dùng nếu chưa có backup và phê duyệt.

---

# 14. P2 — Project 10 operational smoke test

## 14.1. Trước khi rebuild

```text
1. Kiểm tra project 10 tồn tại/active.
2. Kiểm tra process worker project 10.
3. Kiểm tra jobs pending/processing/failed.
4. Ghi index_version và graph_version.
5. Kiểm tra database lock/connection.
```

## 14.2. Rebuild an toàn

```text
1. Dừng worker project 10 nếu cần clean rebuild.
2. Xác nhận không còn worker project 10.
3. Tạo durable rebuild jobs.
4. Chạy batch giới hạn.
5. Theo dõi deadlock/failed/retry.
6. Chạy reconciliation consumer.
7. Kiểm tra receipt và graph version.
8. Bật lại worker.
9. Theo dõi queue sau restart.
```

## 14.3. Acceptance

Project 10 smoke test phải chứng minh:

- Không mất job.
- Không duplicate processing nghiêm trọng.
- Không cross-project.
- Worker restart tiếp tục xử lý.
- Graph version không lùi.
- Deadlock retry không vô hạn.
- Receipt phản ánh đúng status.

---

# 15. Metrics và health R4

Metrics cần có theo project/language/relation:

```text
files_total
symbols_total
imports_total/resolved/ambiguous/unresolved
calls_total/resolved/ambiguous/unresolved
references_total/resolved/ambiguous/unresolved
dependencies_total
stale_edges
unsupported_edges
tests_resolved/unresolved
```

Queue/worker metrics:

```text
jobs_pending
jobs_processing
jobs_completed
jobs_failed
jobs_retried
jobs_deadlock_retry
jobs_expired_lease
last_successful_index
last_successful_reconcile
```

Health phải phân biệt:

```text
empty
indexing
reconciling
ready
stale
failed
```

`ready` không được trả nếu:

- còn reconciliation job bắt buộc pending;
- graph version thấp hơn index version cần dùng;
- batch cuối failed;
- có lease hết hạn chưa recovery.

---

# 16. Definition of Done R4

## Reconciliation

- Có consumer đọc durable reconciliation queue.
- Queue recovery sau process restart.
- Snapshot version được lưu.
- Compare-and-publish ngăn batch cũ ghi đè.
- Reconcile idempotent.

## Semantic graph

- Rust module/import/binding/method cơ bản pass fixtures.
- Ambiguous candidate được lưu.
- Evidence và confidence truy xuất được.
- Không exact resolve chỉ bằng symbol name.
- Reverse invalidation hoạt động cho checksum/export/signature/rename/delete.

## Worker reliability

- Lease recovery pass.
- Deadlock retry bounded.
- Không duplicate active job.
- Không cross-project.
- Rebuild lớn chia batch.

## API

- Có callers/callees/references/dependencies/tests/impact/trace phù hợp.
- Trả checksum/status/version.
- Trace có giới hạn và báo truncated.
- Không dùng broken/stale/ambiguous làm exact mặc định.

## Testing

- Full fixture matrix pass.
- Concurrent reconciliation test pass.
- Crash recovery test pass.
- Migration up/down test pass trên database riêng.
- `cargo test --all-targets` pass hoặc mọi exception được phê duyệt rõ.
- Project 10 smoke test có receipt/metrics.

## Release gate

Không được gọi R4 là production-ready nếu thiếu một trong các phần:

```text
semantic correctness
version protection
bounded retry
queue consumer recovery
full acceptance tests
```

---

# 17. Thứ tự triển khai R4

```text
1. Sửa full test failure ở tests/appsettings_api.rs.
2. Implement reconciliation queue consumer.
3. Implement base_index_version và compare-and-publish.
4. Thêm concurrency/idempotency tests.
5. Hoàn thiện Rust resolver.
6. Lưu ambiguous candidates và evidence.
7. Implement bounded deadlock retry.
8. Hoàn thiện reverse invalidation rename/delete/export/signature.
9. Bổ sung Graph API còn thiếu và trace limits.
10. Bổ sung test mapping chính xác.
11. Chạy migration/backfill/up-down tests.
12. Chạy Project 10 operational smoke test.
13. Chạy full validation.
14. Đánh giá release gate.
```

## Kết luận

R3 đã tạo nền tảng queue và lease. R4 phải chứng minh rằng hệ thống không chỉ **có code path**, mà còn:

```text
queue xử lý được sau restart
batch concurrent không ghi đè
resolver không chọn sai target
stale edge được re-resolve
worker không retry vô hạn
API trả evidence kiểm chứng được
full test và operational smoke test pass
```

Chỉ khi đạt các điều kiện này, Code Index/Graph mới có thể được đánh giá là **trustworthy semantic graph** và tiến tới **production-ready**.
