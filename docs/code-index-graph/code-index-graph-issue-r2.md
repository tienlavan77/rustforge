# Hướng dẫn xử lý tiếp theo Code Index và Code Graph — R2

> Tài liệu này được xây dựng từ báo cáo triển khai:
> [`docs/code-index-graph-issue-rp.md`](code-index-graph-issue-rp.md).
>
> Trạng thái hiện tại: các phase 0–9 đã có foundation, nhưng semantic resolution và production readiness chưa hoàn tất.

## 1. Nhận định hiện trạng

Các phần đã có nền tảng:

- Project scope.
- Checksum-aware indexing.
- Durable jobs và worker watcher.
- Parser facts cho Rust, JavaScript/TypeScript, PHP và CSS.
- Scope/binding contract.
- Graph resolution metadata.
- Graph reconciliation foundation.
- Reverse invalidation foundation.
- Test candidate/mapping foundation.
- Graph API foundation.
- Resolution metrics foundation.

Các phần chưa nên coi là hoàn thành:

- Rust semantic resolver đầy đủ.
- JavaScript/TypeScript module và binding resolver.
- PHP PSR-4/class resolver.
- Ambiguous candidate persistence.
- Concurrent reconciliation version protection.
- Reconciliation queue độc lập.
- Full test coverage mapping.
- Trace/impact projection đầy đủ.
- Rebuild lớn không deadlock.
- Crash recovery và operational readiness.

Mục tiêu của R2 là đưa hệ thống từ:

```text
Foundation implemented
```

lên:

```text
Semantically verifiable and operationally reliable
```

Không được đánh dấu Code Graph là `completed` chỉ vì compile, migration và parser smoke tests đều pass.

## 1.1. Cập nhật kiểm chứng và triển khai R2

Đã chạy full validation:

```text
cargo fmt --check       PASS
cargo check --all-targets PASS
cargo test --all-targets PARTIAL
```

`cargo test --all-targets` hiện còn fail tại `tests/appsettings_api.rs`: test cũ gọi API ghi AppSettings không có Admin token nên nhận `401` thay vì `201`. Đây là lỗi/độ lệch của test authentication, không phải lỗi Code Index/Graph.

Đã triển khai thêm trong R2:

- Migration `20261201000900_create_graph_reconciliation_jobs` cho durable reconciliation queue.
- `GraphReconciliationService::enqueue_job` với deduplication theo project/scope/path/status.
- Worker enqueue project reconciliation sau khi file projection commit.
- Giữ project scope trong mọi query queue.

Các claim khác vẫn phải được coi là pending cho tới khi có fixture test riêng chứng minh behavior.

---

# 2. Việc cần làm ngay — P0

## 2.1. Xác nhận report không ghi nhận quá mức implementation

Báo cáo có nhiều trạng thái `foundation implemented`. Trước khi tiếp tục, cần kiểm tra từng claim bằng code và test:

```text
- Worker có thực sự gọi reconciliation không?
- Resolution metadata có được ghi trong mọi edge type không?
- `stale` có được cập nhật khi target đổi checksum không?
- Reconcile job có thực sự được enqueue sau target delete/rename không?
- API có trả đúng project scope không?
- `graph_version` có tăng và được lưu nhất quán không?
```

Tạo một bảng kiểm chứng:

| Claim | File/code cần kiểm tra | Test chứng minh | Trạng thái |
|---|---|---|---|
| Worker gọi reconcile | `src/worker/index_worker.rs` | worker integration | pending |
| Target đổi thành stale | repository/invalidation | stale target fixture | pending |
| Graph version tăng | reconciliation/metadata | concurrent/version test | pending |
| API không trả broken như exact | handlers/repository | API test | pending |

Quy tắc: một tính năng chỉ được đánh dấu `implemented` khi có cả code path và test chứng minh behavior.

## 2.2. Chạy full validation thay vì chỉ test subset

Các báo cáo hiện ghi nhiều lần `cargo check --all-targets` và một số test riêng lẻ. Trước khi sửa tiếp, chạy đầy đủ:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets
```

Nếu test phụ thuộc MariaDB hoặc `.env`, ghi rõ:

```text
- database nào được dùng;
- migration version nào;
- project fixture nào;
- test nào bị skip vì môi trường;
- test nào fail do code.
```

Không ghi `PASS` cho toàn bộ phase nếu chỉ chạy một phần test.

## 2.3. Chốt một project fixture nhỏ và một project thực tế

Dùng hai loại dữ liệu:

```text
Fixture project:
  - nhỏ, deterministic, expected graph biết trước

Project 10:
  - dữ liệu thực tế, dùng để đo broken/resolved và deadlock
```

Không dùng riêng project 10 để kiểm tra semantic correctness vì dữ liệu lớn khó xác định edge đúng/sai.

---

# 3. P0 — Hoàn thiện Rust semantic resolver

Rust là resolver ưu tiên cao nhất vì backend ForgeRust dùng Rust.

## 3.1. Chuẩn hóa symbol identity

Cần bảo đảm các symbol sau không bị nhập chung:

```rust
fn find() {}

struct UserRepository;
impl UserRepository {
    fn find(&self) {}
}

trait Repository {
    fn find(&self);
}
```

Symbol identity mục tiêu:

```text
src/a.rs::find
src/repository.rs::UserRepository::find
src/repository.rs::Repository::find
```

Kiểm tra bắt buộc:

- `parent_symbol_id` được ghi đúng;
- `impl` scope nối được tới type;
- method không chỉ dùng `name = find`;
- signature hash khác nhau không bị overwrite;
- cùng tên ở module khác nhau không resolve nhầm.

## 3.2. Hoàn thiện module tree

Resolver cần hỗ trợ tối thiểu:

```rust
mod foo;
use crate::foo::Bar;
use super::foo::Bar;
use self::foo::Bar;
use crate::foo::{Bar, Baz};
use crate::foo::Bar as LocalBar;
```

Cần có test cho:

```text
src/lib.rs
src/foo.rs
src/foo/mod.rs
src/foo/bar.rs
```

Các candidate path phải được chuẩn hóa theo module tree, không chỉ thử chuỗi extension.

## 3.3. Hoàn thiện binding resolution

Resolution theo thứ tự:

```text
1. Local symbol trong scope hiện tại
2. Parameter/local binding
3. Imported alias
4. Qualified path
5. Receiver type + method
6. Unique candidate trong module phù hợp
7. Nhiều candidate -> ambiguous
8. Không có candidate -> unresolved
```

Không có bước:

```text
chọn symbol đầu tiên có cùng name
```

## 3.4. Hoàn thiện receiver và method resolution

Với:

```rust
fn run(repo: &UserRepository) {
    repo.find();
}
```

phải tạo được:

```text
caller = run
receiver = repo
receiver_type = UserRepository
method = find
```

Với trait/dynamic dispatch:

```rust
let repo: Box<dyn Repository> = ...;
repo.find();
```

phải trả:

```text
status = ambiguous hoặc unresolved
reason = dynamic_dispatch
```

Không đánh dấu exact target nếu không có type evidence.

---

# 4. P0 — Hoàn thiện ambiguous candidate và evidence

Hiện status `ambiguous` được yêu cầu trong contract, nhưng cần kiểm tra hệ thống có lưu được candidate list hay chỉ trả null.

## 4.1. Thêm bảng candidate nếu cần

Đề xuất:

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

Khi một edge có nhiều target:

```text
edge.resolution_status = ambiguous
edge.target_symbol_id = NULL
candidate rows = tất cả target phù hợp
```

Không ghi một candidate tùy ý vào `target_symbol_id`.

## 4.2. Lưu evidence đủ để debug

Mỗi resolved edge nên truy ngược được:

```text
source path
source line/range
source checksum
target path
target symbol
target checksum
resolution method
resolver version
index/graph version
```

Nếu resolver chọn target bằng import alias, phải biết alias nào đã được dùng. Nếu chọn bằng receiver type, phải biết type hint nào đã được dùng.

## 4.3. Định nghĩa confidence rõ ràng

Không dùng confidence tùy ý. Chốt quy tắc:

```text
High:
  exact binding/module/type evidence duy nhất

Medium:
  một candidate phù hợp nhưng thiếu một phần type/module evidence

Low:
  heuristic candidate hoặc dynamic context

Unresolved/Ambiguous:
  không được coi là exact dù confidence có giá trị
```

---

# 5. P0 — Reconciliation concurrency và queue

Báo cáo ghi rõ chưa có snapshot version protection đầy đủ. Đây là blocker production.

## 5.1. Tách file indexing khỏi reconciliation job

Luồng đề xuất:

```text
File watcher
  -> index_file job
  -> commit file/symbol/scope/binding facts
  -> enqueue reconcile job
  -> reconcile affected files/project
  -> publish graph version
```

Không để mọi worker tự reconcile toàn project trong cùng transaction với file projection.

## 5.2. Tạo bảng reconciliation jobs

Đề xuất:

```text
code_graph_reconciliation_jobs
- id
- project_id
- scope_kind
- path
- requested_index_version
- status
- attempts
- locked_at
- completed_at
- error_message
```

`scope_kind`:

```text
file
affected_files
project
```

Job phải idempotent và có retry giới hạn.

## 5.3. Chống batch cũ ghi đè batch mới

Mỗi batch cần lưu:

```text
base_index_version
candidate_graph_version
resolver_version
```

Khi commit:

```text
UPDATE code_index_metadata
SET index_version = ?, graph_version = ?
WHERE project_id = ?
  AND index_version = base_index_version
```

Nếu affected rows bằng 0:

```text
batch stale -> rollback/retry
```

Không được publish graph cũ lên metadata mới.

## 5.4. Idempotency

Chạy reconcile cùng một snapshot hai lần phải cho:

```text
same edge set
same status
same checksums
same graph result
```

Không tạo duplicate edge, duplicate candidate hoặc tăng version vô hạn nếu không có source/index change.

---

# 6. P0 — Xử lý deadlock và rebuild project 10

Báo cáo ghi nhận rebuild project 10 có thể deadlock khi worker hoạt động cùng lúc. Cần xử lý như issue vận hành thực tế.

## 6.1. Không rebuild trực tiếp trong transaction quá lớn

Rebuild project lớn nên chia batch:

```text
1. Scan danh sách file.
2. Tạo durable index jobs.
3. Worker xử lý từng file hoặc batch nhỏ.
4. Commit mỗi file/batch giới hạn.
5. Reconcile affected graph sau đó.
6. Ghi receipt tổng hợp.
```

Không giữ transaction xuyên suốt toàn bộ project.

## 6.2. Retry deadlock có backoff

Chỉ retry lỗi deadlock/lock wait timeout, không retry mọi lỗi.

```text
attempt 1 -> 100ms
attempt 2 -> 250ms
attempt 3 -> 500ms
attempt 4 -> failed
```

Có jitter nếu nhiều worker cùng chạy.

Mỗi retry phải ghi log:

```text
project_id
job_id
attempt
error code
backoff
```

## 6.3. Tránh worker và CLI cùng claim một job

Cần quy định rõ:

```text
- queue claim dùng lock/atomic status transition;
- CLI rebuild không bypass durable queue;
- worker chỉ xử lý job thuộc project scope;
- job processing có lease hoặc recovery khi process chết.
```

Test bắt buộc:

- hai worker cùng project không xử lý cùng job;
- worker chết giữa processing thì job có thể retry;
- worker project A không claim job project B;
- CLI rebuild và worker concurrent không tạo duplicate projection.

## 6.4. Hướng dẫn vận hành an toàn

Bổ sung vào tài liệu vận hành:

```text
1. Kiểm tra worker project 10.
2. Nếu cần clean rebuild, dừng worker project 10.
3. Kiểm tra không còn process worker.
4. Chạy rebuild theo batch.
5. Kiểm tra failed/deadlock jobs.
6. Kiểm tra graph/index version.
7. Khởi động lại worker.
8. Theo dõi receipt và queue.
```

Không kill toàn bộ server nếu chỉ cần dừng worker của một project.

---

# 7. P1 — Reverse invalidation hoàn chỉnh

## 7.1. Các thay đổi cần trigger invalidation

| Thay đổi | Edge bị ảnh hưởng |
|---|---|
| File checksum đổi | imports, dependencies, calls/references trong file |
| Export đổi | importers, bindings, callers |
| Symbol signature đổi | callers, references, tests |
| File rename | imports/dependencies/candidates tới file cũ |
| File delete | toàn bộ target edges tới file/symbol |
| Parser/resolver version đổi | edges do resolver cũ tạo |

## 7.2. Không chỉ đánh dấu stale, phải queue re-resolve

Luồng đúng:

```text
Target changed
  -> mark related edges stale
  -> record affected source paths
  -> enqueue reconcile job
  -> resolve lại sau khi target projection mới commit
```

Nếu chỉ đánh dấu stale mà không queue re-resolve, graph sẽ tồn tại stale lâu dài.

## 7.3. Giữ target identity khi target bị xóa

Foreign key `ON DELETE SET NULL` có thể làm mất thông tin target cũ. Cần giữ tối thiểu:

```text
target_path_snapshot
target_symbol_key_snapshot
target_sha256_snapshot
```

để API và audit giải thích được edge stale trỏ tới cái gì trước khi target bị xóa.

---

# 8. P1 — Hoàn thiện test coverage mapping

Không nên coi test mapping hoàn thành chỉ vì đã loại bỏ self-mapping giả.

## 8.1. Resolution sources

Test coverage có thể được resolve từ:

```text
1. Explicit annotation/metadata
2. Imported source module
3. Symbol được gọi trong test
4. Module path
5. Naming convention chỉ làm candidate
```

Mỗi quan hệ phải có:

```text
coverage_status
coverage_reason
confidence
```

## 8.2. Không tạo exact coverage bằng filename

Ví dụ:

```text
service_test.rs -> service.rs
```

chỉ là candidate. Nếu không có import/call/module evidence:

```text
status = ambiguous hoặc unresolved
```

## 8.3. Test bắt buộc

- Test gọi symbol ở source file A được map tới A.
- Test gọi nhiều module trả nhiều coverage edge.
- Test không có target hint không tạo self-edge.
- Test target bị xóa chuyển stale.
- Project A không map test sang project B.

---

# 9. P1 — Hoàn thiện Graph API và trace/impact

## 9.1. API cần bổ sung

```http
GET /api/projects/{id}/graph/definition
GET /api/projects/{id}/graph/callers
GET /api/projects/{id}/graph/callees
GET /api/projects/{id}/graph/references
GET /api/projects/{id}/graph/dependencies
GET /api/projects/{id}/graph/tests
GET /api/projects/{id}/graph/impact
POST /api/projects/{id}/graph/trace
```

Mỗi response cần có:

```text
source path
target path
source symbol
target symbol
relation
line/range
status
reason
confidence
source checksum
target checksum
graph version
```

## 9.2. Exact relation mặc định

API không được coi các status sau là exact:

```text
unresolved
ambiguous
stale
unsupported
```

Nên hỗ trợ filter:

```text
status=resolved
min_confidence=high
include_unresolved=true
```

## 9.3. Trace phải có giới hạn

Bắt buộc giới hạn:

```text
max_depth
max_nodes
max_edges
max_files
timeout
```

Nếu đạt giới hạn, response phải báo:

```json
{
  "truncated": true,
  "truncation_reason": "max_nodes"
}
```

Không để query trace có thể scan vô hạn hoặc tạo graph response quá lớn.

## 9.4. Impact analysis phải phân biệt relation

Không gộp tất cả edge thành một kết luận “affected”. Kết quả nên nhóm:

```text
direct_importers
callers
references
tests
test_dependencies
ambiguous_candidates
stale_edges
```

---

# 10. P1 — JavaScript/TypeScript semantic resolution

Parser facts đã có nhưng resolver chưa hoàn chỉnh.

## 10.1. Module resolution

Cần hỗ trợ:

```text
relative import
extension/index resolution
tsconfig baseUrl/paths
package.json exports
package main/module
package subpath
```

## 10.2. Binding resolution

Cần test:

```typescript
import { find } from "./repository";
import { find as findUser } from "./repository";
import UserRepository from "./repository";
import * as repository from "./repository";
export { find };
export { find as findUser } from "./repository";
export * from "./repository";
```

Mỗi local binding phải liên kết tới imported/exported symbol đúng, không chỉ tới target file.

## 10.3. Dynamic behavior

Các trường hợp sau phải giữ unresolved/ambiguous:

```javascript
object[methodName]();
const fn = registry[name];
require(dynamicPath);
```

Không dùng embedding hoặc tên gần giống làm exact semantic target.

---

# 11. P2 — PHP và CSS resolver có giới hạn

## 11.1. PHP

Hoàn thiện theo thứ tự:

```text
namespace
use alias
PSR-4 mapping
class symbol
static method
instance method với type hint
inheritance
```

Dynamic dispatch giữ:

```text
status = unresolved
reason = dynamic_dispatch
```

## 11.2. CSS

Chỉ resolve:

```text
@import stylesheet
asset path
selector index
```

Không tạo call relation giữa CSS và application function.

Definition of Done cho CSS không cần giống Rust/TypeScript.

---

# 12. P1 — Test matrix và acceptance criteria

## 12.1. Fixture matrix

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

tests/fixtures/graph/typescript/
  named_import
  default_import
  namespace_import
  re_export
  tsconfig_alias
  dynamic_call

tests/fixtures/graph/php/
  namespace_use
  psr4_class
  static_method
  dynamic_dispatch

tests/fixtures/graph/css/
  stylesheet_import
  asset_import
```

## 12.2. Acceptance tests

Bắt buộc có:

1. Same symbol name khác module không resolve nhầm.
2. Alias import resolve đúng.
3. Glob import trả ambiguous khi cần.
4. Method receiver có type rõ resolve đúng.
5. Dynamic dispatch không tạo exact edge.
6. Target checksum đổi tạo stale edge.
7. Target rename/delete queue reverse dependents.
8. Reconcile cùng snapshot idempotent.
9. Batch cũ không ghi đè batch mới.
10. Deadlock retry có giới hạn.
11. Worker crash có job recovery.
12. Project scope không cross-project.
13. Test coverage không tạo self-mapping giả.
14. API trả checksum/status/version.
15. Trace tôn trọng depth/node/timeout.
16. Migration up/down pass trên database test riêng.

## 12.3. Tiêu chí độ tin cậy theo relation

Không dùng một tỷ lệ chung cho toàn graph. Đánh giá theo language và relation:

```text
Rust imports: exact/high confidence target
Rust local calls: exact/high confidence target
Rust trait dispatch: ambiguous/unresolved nếu thiếu type
TypeScript alias imports: exact khi tsconfig/package resolution pass
PHP dynamic calls: candidate discovery only
CSS selector: index only, không phải call graph
```

Một relation chỉ được đánh dấu `usable` khi có fixture test và không có known false-positive nghiêm trọng.

---

# 13. P2 — Metrics, health và observability

## 13.1. Metrics bắt buộc

Theo project/language/relation:

```text
files_total
symbols_total
imports_total
imports_resolved
imports_ambiguous
imports_unresolved
calls_total
calls_resolved
calls_ambiguous
calls_unresolved
references_total
references_resolved
dependencies_total
tests_resolved
tests_unresolved
stale_edges
unsupported_edges
```

Theo worker:

```text
jobs_pending
jobs_processing
jobs_completed
jobs_failed
jobs_retried
jobs_deadlock_retry
last_successful_index
last_successful_reconcile
```

## 13.2. Health status

Index status nên phân biệt:

```text
empty
indexing
reconciling
ready
stale
failed
```

`ready` chỉ khi:

- không còn job bắt buộc pending;
- graph version khớp index version cần thiết;
- reconciliation cuối thành công;
- không có transaction đang bị lỗi chưa xử lý.

## 13.3. Log correlation

Mọi index/reconcile job nên log:

```text
project_id
job_id
path
source_checksum
base_index_version
graph_version
resolver_version
attempt
status
```

Điều này cần thiết để debug project 10 và deadlock.

---

# 14. P2 — Migration, rollback và dữ liệu cũ

## 14.1. Kiểm tra migration trên ba trạng thái

```text
1. Database mới hoàn toàn.
2. Database đã có code index cũ.
3. Database có graph metadata nhưng edge cũ chưa populate.
```

## 14.2. Down migration

Kiểm tra ở database test riêng:

```text
up -> verify schema -> down -> verify clean state
```

Không chạy down migration trên database production hiện tại nếu chưa có backup và phê duyệt.

## 14.3. Backfill dữ liệu cũ

Sau khi thêm resolution metadata:

```text
edge cũ -> status = unresolved hoặc legacy
```

Không đánh dấu `resolved` chỉ vì `target_symbol_id` cũ đang tồn tại.

Cần một backfill/reconcile job có `resolver_version` mới.

---

# 15. Operational runbook cho project 10

## 15.1. Kiểm tra trước rebuild

```text
1. Xác nhận project tồn tại và active.
2. Kiểm tra worker process của project 10.
3. Kiểm tra queue pending/processing/failed.
4. Ghi index_version và graph_version hiện tại.
5. Kiểm tra database connection/lock.
```

## 15.2. Rebuild an toàn

```text
1. Dừng worker project 10 nếu rebuild clean cần lock ổn định.
2. Xác nhận worker đã dừng.
3. Tạo durable rebuild jobs.
4. Chạy batch có giới hạn.
5. Retry deadlock theo backoff.
6. Chạy reconciliation.
7. Kiểm tra receipt và metrics.
8. So sánh index/graph version.
9. Khởi động lại worker.
10. Theo dõi queue sau restart.
```

## 15.3. Sau crash

```text
1. Tìm jobs processing quá lease.
2. Chuyển về retryable/pending.
3. Không xóa receipt cũ.
4. Reconcile các file bị ảnh hưởng.
5. Kiểm tra không có cross-project update.
```

## 15.4. Điều kiện rollback

Rollback hoặc dừng rollout nếu:

- graph tạo false-positive target nghiêm trọng;
- batch cũ ghi đè graph mới;
- worker xử lý job project khác;
- failed job bị mất sau crash;
- deadlock retry không có giới hạn;
- API trả stale edge như exact;
- migration làm mất index/symbol/receipt.

---

# 16. Definition of Done R2

R2 chỉ được coi là hoàn tất khi:

## Semantic correctness

- Rust resolver xử lý module/import/binding/method cơ bản.
- Ambiguous candidate được giữ và giải thích được.
- Không resolve exact chỉ bằng symbol name.
- Edge có checksum, version, method và confidence.
- Dynamic dispatch không bị đoán thành exact.

## Reconciliation correctness

- File indexing và graph reconciliation tách boundary.
- Reconciliation idempotent.
- Batch cũ không ghi đè batch mới.
- Reverse invalidation có queue re-resolve.
- Rename/delete được kiểm thử.

## Worker reliability

- Durable job recovery sau crash.
- Retry deadlock có giới hạn/backoff.
- Không duplicate processing.
- Không cross-project.
- Rebuild lớn không giữ transaction vô hạn.

## API/evidence

- Có callers/callees/references/dependencies/tests/impact/trace phù hợp.
- Response trả source/target path, line, checksum, status và version.
- Có giới hạn trace depth/node/timeout.
- Không dùng graph cho authorization hoặc mutation truth.

## Testing

- Full fixture matrix pass.
- Full integration test pass.
- Migration up/down được kiểm tra trên database test riêng.
- Project 10 có operational smoke test và metrics baseline.

---

# 17. Kết luận và thứ tự ưu tiên cuối cùng

Thứ tự nên thực hiện:

```text
1. Verify lại các claim trong report bằng code + test.
2. Hoàn thiện Rust semantic resolver.
3. Lưu ambiguous candidates và evidence.
4. Thêm reconciliation queue và version protection.
5. Xử lý deadlock/retry/crash recovery cho worker.
6. Hoàn thiện reverse invalidation.
7. Hoàn thiện test coverage mapping.
8. Mở rộng trace/impact API.
9. Hoàn thiện TypeScript resolver.
10. Hoàn thiện PHP/CSS ở phạm vi phù hợp.
11. Thêm health, metrics và operational runbook.
12. Chỉ sau đó đánh dấu Code Graph production-ready.
```

Điểm quan trọng nhất:

```text
Parser facts != resolved graph
Resolved graph != source truth
Source truth != mutation receipt
```

Mỗi lớp phải có contract, checksum, version và test riêng. Một graph ít edge nhưng giải thích được và không trỏ nhầm vẫn tốt hơn một graph nhiều edge nhưng không thể xác minh.
