# Yêu cầu cao Code Index và Code Graph — R3

> R3 chuyển các phát hiện trong `docs/code-index-graph-issue-r2.md` thành bộ yêu cầu cấp cao để nghiệm thu Code Index/Code Graph.
>
> Tài liệu này mô tả **hệ thống phải đạt được điều gì**, không mô tả chi tiết implementation cụ thể.

## 1. Mục tiêu tổng thể

ForgeRust phải cung cấp một Code Index và Code Graph có khả năng hỗ trợ agent truy tìm code một cách:

- Có project scope rõ ràng.
- Có checksum và version để kiểm tra freshness.
- Có semantic resolution theo từng ngôn ngữ.
- Có thể phân biệt resolved, ambiguous, unresolved, stale và unsupported.
- Có thể giải thích vì sao một edge được tạo.
- Có thể cập nhật incremental khi source thay đổi.
- Có thể phục hồi sau worker crash hoặc database deadlock.
- Không dùng graph stale hoặc graph chưa xác nhận làm mutation truth.

Mục tiêu không phải làm mọi relation đều resolved. Mục tiêu là:

```text
Resolved edge phải đáng tin.
Unresolved edge phải được đánh dấu rõ.
Ambiguous edge không được chọn sai.
Stale edge phải được phát hiện và re-resolve.
```

## 2. Phạm vi

### 2.1. Trong phạm vi

- File index.
- Symbol index.
- Scope và binding facts.
- Import/export relations.
- Call và reference relations.
- Dependency relations.
- Test coverage candidates và relations.
- Graph reconciliation.
- Reverse dependency invalidation.
- Durable worker queue.
- Graph API và trace projection.
- Metrics, health, receipt và audit.
- Rust semantic resolution trước.
- JavaScript/TypeScript, PHP và CSS theo mức hỗ trợ phù hợp.

### 2.2. Ngoài phạm vi

- Dùng graph để authorize mutation.
- Dùng graph để suy luận `changed_paths`.
- Dùng embedding để quyết định exact call target.
- Đảm bảo resolve tuyệt đối dynamic dispatch.
- Tự động sửa code chỉ dựa trên graph edge.
- Lưu toàn bộ source trong graph database.

## 3. Nguyên tắc kiến trúc bắt buộc

### 3.1. Source vẫn là nguồn sự thật

```text
Code Index/Graph -> candidate discovery
FileService       -> source bytes và checksum evidence
Execution receipt -> mutation truth
```

Graph không thay thế source file. Trước khi agent dùng relation làm evidence hoặc sửa file, source phải được đọc qua FileService và xác nhận checksum.

### 3.2. Tách parser, resolver và reconciliation

Hệ thống phải có ba boundary độc lập:

```text
Parser
  -> trích xuất facts/candidates từ AST

Language Resolver
  -> resolve module, scope, binding và target symbol

Graph Reconciliation
  -> xây dựng graph nhất quán theo project snapshot
```

Parser không được chọn semantic target chỉ dựa trên text name.

### 3.3. Project isolation

Mọi operation phải được giới hạn bởi `project_id`:

- File query.
- Symbol query.
- Edge query.
- Queue claim.
- Reconciliation.
- Invalidation.
- Graph API.
- Receipt.

Không được để project A resolve hoặc ghi dữ liệu vào project B.

## 4. Yêu cầu dữ liệu và identity

### REQ-DATA-001 — File identity

File phải được định danh bằng:

```text
project_id + project-relative path
```

Không dùng absolute path làm graph identity.

### REQ-DATA-002 — Symbol identity

Symbol identity phải phân biệt được:

- File/module.
- Namespace.
- Parent symbol.
- Receiver/type.
- Signature khi cần.

Các symbol sau không được nhập chung:

```text
src/a.rs::find
src/repository.rs::UserRepository::find
src/repository.rs::Repository::find
```

### REQ-DATA-003 — Scope context

Hệ thống phải lưu hoặc có thể xác định:

```text
module
namespace
class/struct
trait/interface
impl
function/method
block/closure
```

### REQ-DATA-004 — Binding context

Hệ thống phải biểu diễn được:

```text
local name
binding kind
scope
module target
imported name
alias
receiver/type hint
resolution status
```

### REQ-DATA-005 — Revision metadata

File, symbol và edge phải có đủ metadata để xác định revision:

```text
source_sha256
target_sha256
index_version
graph_version
resolver_version
```

## 5. Yêu cầu parser

### REQ-PARSER-001 — Parser chỉ tạo facts

Parser phải tạo declaration, import, export, binding, call và reference candidates. Parser không được tự gán exact target khi semantic context chưa đủ.

### REQ-PARSER-002 — Line/range chính xác

Mỗi symbol và relation candidate phải có source line; khi có thể phải có start/end range.

### REQ-PARSER-003 — Unsupported language an toàn

Language không được hỗ trợ phải trả trạng thái `unsupported`, không làm worker crash hoặc rollback toàn bộ project không cần thiết.

### REQ-PARSER-004 — Documentation không bịa đặt

Summary chỉ lấy từ documentation/comment source phù hợp. Nếu không có documentation thì trả `NULL`, không tự suy diễn từ tên hoặc implementation.

## 6. Yêu cầu resolution status

Mọi relation phải phân biệt được:

```text
resolved
ambiguous
unresolved
stale
unsupported
```

### REQ-RESOLVE-001 — Resolved

Chỉ dùng `resolved` khi target được xác định bằng evidence semantic đủ rõ và duy nhất.

### REQ-RESOLVE-002 — Ambiguous

Nếu có nhiều candidate phù hợp, relation phải là `ambiguous`. Không được chọn candidate đầu tiên hoặc candidate gần nhất chỉ để giảm broken count.

### REQ-RESOLVE-003 — Unresolved

Nếu không có target hoặc parser không đủ facts, relation phải là `unresolved` với reason cụ thể.

### REQ-RESOLVE-004 — Stale

Nếu source hoặc target checksum không còn khớp graph edge, relation phải chuyển `stale` trước khi được dùng làm evidence.

### REQ-RESOLVE-005 — Resolution evidence

Mỗi resolved hoặc ambiguous relation phải có thể giải thích:

```text
resolution_method
resolution_reason
confidence
source path/range
candidate hoặc target path
source checksum
target checksum
resolver version
```

## 7. Yêu cầu Rust resolver

Rust là language ưu tiên cao nhất.

### REQ-RUST-001 — Module resolution

Phải hỗ trợ tối thiểu:

```rust
mod foo;
use crate::foo::Bar;
use super::foo::Bar;
use self::foo::Bar;
use crate::foo::{Bar, Baz};
use crate::foo::Bar as LocalBar;
```

Phải xử lý module file conventions:

```text
foo.rs
foo/mod.rs
nested modules
```

### REQ-RUST-002 — Symbol hierarchy

Phải index và liên kết được:

```text
struct
enum
trait
impl
function
method
associated function
constant
module
```

Method phải giữ parent type/trait/impl context.

### REQ-RUST-003 — Local/import binding

Resolver phải ưu tiên:

```text
local scope
parameter/local binding
import alias
qualified path
receiver type
unique module candidate
```

### REQ-RUST-004 — Method resolution

Với receiver có type rõ, resolver phải có khả năng liên kết method tới implementation phù hợp.

### REQ-RUST-005 — Dynamic/trait dispatch

Khi không đủ type evidence, relation phải là `ambiguous` hoặc `unresolved`, không được đánh dấu exact.

### REQ-RUST-006 — AST extraction

`use`, `impl`, method, parameter và scope facts phải lấy từ AST, không phụ thuộc scan dòng text cho semantic chính.

## 8. Yêu cầu JavaScript/TypeScript resolver

Phải hỗ trợ theo mức ưu tiên:

```text
relative import
extension/index resolution
named import
alias import
default import
namespace import
require binding
export/re-export
 tsconfig baseUrl/paths
package.json exports/main/module
```

Dynamic call, dynamic require và lookup qua biến không xác định phải là `unresolved` hoặc `ambiguous`.

Exact target không được suy ra chỉ từ tên function hoặc tên file.

## 9. Yêu cầu PHP và CSS resolver

### PHP

Phải ưu tiên:

```text
namespace
use alias
PSR-4 mapping
class
static method
instance method khi type rõ
inheritance khi có evidence
```

Dynamic dispatch phải giữ `unresolved` với reason rõ ràng.

### CSS

Chỉ yêu cầu:

```text
selector index
stylesheet @import dependency
asset dependency khi path xác định
```

CSS không được tạo application call graph giả.

## 10. Yêu cầu Graph Reconciliation

### REQ-RECON-001 — Service độc lập

Phải có service độc lập với file indexing để reconcile graph theo project hoặc affected file set.

### REQ-RECON-002 — Thứ tự xử lý

Reconciliation phải xử lý theo thứ tự:

```text
files
  -> symbols
  -> modules/scopes
  -> imports/exports
  -> bindings
  -> callers
  -> calls/references
  -> dependencies/tests
  -> metrics
  -> publish graph version
```

### REQ-RECON-003 — Project snapshot

Mỗi batch phải ghi:

```text
project_id
base_index_version
graph_version
resolver_version
```

Batch cũ không được ghi đè graph mới hơn.

### REQ-RECON-004 — Idempotency

Reconcile cùng một snapshot nhiều lần phải tạo cùng edge set, status, checksum và kết quả logic; không tạo duplicate.

### REQ-RECON-005 — Atomic publication

Graph version chỉ được publish sau khi toàn bộ transaction reconciliation thành công. Khi lỗi, graph version cũ phải còn sử dụng được.

## 11. Yêu cầu durable reconciliation queue

Queue phải hỗ trợ:

```text
project scope
file/affected_files/project scope
pending/processing/completed/failed
attempt count
lease/recovery
error message
requested index version
```

### REQ-QUEUE-001 — Deduplication

Các job cùng project/scope/path/version phải được deduplicate phù hợp, không tạo storm job.

### REQ-QUEUE-002 — Crash recovery

Job bị kẹt ở `processing` quá lease phải có thể chuyển về retryable/pending.

### REQ-QUEUE-003 — Bounded retry

Chỉ retry lỗi transient như deadlock hoặc lock wait timeout. Retry phải có giới hạn, backoff và log correlation.

### REQ-QUEUE-004 — No duplicate processing

Hai worker concurrent không được xử lý cùng một job active.

## 12. Yêu cầu reverse invalidation

Khi target thay đổi, hệ thống phải xác định và queue các source bị ảnh hưởng:

```text
importers
callers
references
dependencies
tests
```

Các thay đổi bắt buộc trigger invalidation:

- Source checksum đổi.
- Export đổi.
- Symbol signature đổi.
- File rename.
- File delete.
- Parser/resolver version đổi.

Khi target bị xóa, phải giữ target identity snapshot tối thiểu:

```text
target_path_snapshot
target_symbol_key_snapshot
target_sha256_snapshot
```

## 13. Yêu cầu test mapping

Test coverage chỉ được tạo exact relation khi có evidence như:

```text
explicit metadata
import source module
symbol call
module path
```

Filename convention chỉ là candidate, không phải exact evidence.

Không được tạo self-mapping giả:

```text
test_file_id = source_file_id
```

khi chưa xác định source được test.

## 14. Yêu cầu Graph API và projection

Graph API tối thiểu phải hỗ trợ:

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

### REQ-API-001 — Scope guard

Project ID phải lấy từ route/context được authorize. Body/query không được override sang project khác.

### REQ-API-002 — Exact filter

API phải phân biệt exact `resolved` với:

```text
ambiguous
unresolved
stale
unsupported
```

### REQ-API-003 — Trace limits

Trace phải có:

```text
max_depth
max_nodes
max_edges
max_files
timeout
```

Khi bị giới hạn, response phải trả `truncated` và lý do.

### REQ-API-004 — Impact grouping

Impact phải phân nhóm:

```text
direct_importers
callers
references
tests
ambiguous_candidates
stale_edges
```

Không gộp mọi relation thành một kết luận affected duy nhất.

## 15. Yêu cầu worker và vận hành

### REQ-WORKER-001 — Bounded transaction

Rebuild lớn phải chia job/batch. Không giữ một transaction toàn bộ project.

### REQ-WORKER-002 — Deadlock handling

Deadlock/lock wait timeout phải retry có backoff và giới hạn. Lỗi không transient không được retry vô hạn.

### REQ-WORKER-003 — Receipt

Mỗi index/reconcile operation phải ghi receipt có:

```text
project_id
job_id
changed/indexed/skipped paths
source checksums
index version
graph version
status
error
started/completed time
```

### REQ-WORKER-004 — Operational visibility

Phải kiểm tra được:

```text
worker process
pending/processing/failed jobs
last successful index
last successful reconciliation
index version
graph version
```

### REQ-WORKER-005 — Project 10 rebuild

Rebuild project 10 phải có runbook an toàn:

```text
1. Kiểm tra worker.
2. Dừng worker nếu clean rebuild cần lock ổn định.
3. Xác nhận worker đã dừng.
4. Chạy rebuild theo batch.
5. Theo dõi deadlock/failed jobs.
6. Chạy reconciliation.
7. Kiểm tra receipt và version.
8. Bật lại worker.
```

Không dừng toàn bộ server nếu chỉ cần dừng worker của một project.

## 16. Yêu cầu metrics và health

Metrics phải theo project/language/relation:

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

Metrics worker:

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

Health status tối thiểu:

```text
empty
indexing
reconciling
ready
stale
failed
```

`ready` chỉ được trả khi index/graph version và reconciliation state đáp ứng yêu cầu nhất quán đã chốt.

## 17. Yêu cầu migration và dữ liệu cũ

Migration phải được kiểm tra trên:

```text
1. Database mới.
2. Database đã có index cũ.
3. Database có edge cũ nhưng chưa có resolution metadata đầy đủ.
```

Edge cũ không được tự động đánh dấu `resolved` chỉ vì `target_symbol_id` còn tồn tại. Phải backfill/reconcile bằng resolver version mới.

Down migration chỉ chạy trên database test riêng trước khi cân nhắc môi trường thật.

## 18. Bộ kiểm thử nghiệm thu

### 18.1. Semantic fixtures

Phải có fixture tối thiểu:

```text
Rust:
  basic_calls
  aliases
  nested_modules
  impl_methods
  trait_dispatch
  ambiguous_symbols
  deleted_target
  renamed_target

TypeScript:
  named_import
  default_import
  namespace_import
  re_export
  tsconfig_alias
  dynamic_call

PHP:
  namespace_use
  psr4_class
  static_method
  dynamic_dispatch

CSS:
  stylesheet_import
  asset_import
```

### 18.2. Acceptance tests

1. Hai symbol cùng tên khác module không resolve nhầm.
2. Alias import resolve đúng.
3. Glob import trả ambiguous khi cần.
4. Receiver type rõ resolve đúng method.
5. Dynamic dispatch không tạo exact edge.
6. Target checksum đổi tạo stale edge.
7. Rename/delete queue reverse dependents.
8. Reconcile cùng snapshot idempotent.
9. Batch cũ không ghi đè batch mới.
10. Deadlock retry có giới hạn.
11. Worker crash có job recovery.
12. Không cross-project.
13. Test coverage không tạo self-mapping giả.
14. API trả checksum/status/version.
15. Trace tôn trọng depth/node/timeout.
16. Migration up/down pass trên database test riêng.
17. Full test suite không còn failure ngoài phạm vi đã được phê duyệt.

## 19. Tiêu chí nghiệm thu theo mức

### Mức 1 — Index foundation

- File/symbol index hoạt động.
- Checksum guard hoạt động.
- Worker queue hoạt động.
- Project scope không bị vi phạm.

### Mức 2 — Candidate graph

- Parser facts có line/range.
- Import/call/reference candidate được lưu.
- Broken/unresolved được biểu diễn rõ.
- Không tự đoán target.

### Mức 3 — Trustworthy semantic graph

- Rust module/import/binding/method resolution pass fixtures.
- Ambiguous candidate được lưu và giải thích.
- Reverse invalidation hoạt động.
- Reconciliation idempotent và version-safe.
- API trả evidence/checksum/version.

### Mức 4 — Production-ready graph

- Worker crash recovery pass.
- Deadlock retry bounded.
- Rebuild lớn không deadlock không kiểm soát.
- Metrics/health/receipt đầy đủ.
- Full integration test pass.
- Operational runbook đã được kiểm chứng.

Chỉ mức 3 trở lên mới được dùng Code Graph để hỗ trợ truy tìm issue có kiểm soát. Chỉ mức 4 mới được gọi là production-ready.

## 20. Điều kiện không được phép phát hành

Không phát hành semantic graph nếu có một trong các điều kiện:

- Resolver chọn target sai trong fixture cơ bản.
- Batch cũ ghi đè graph mới.
- Worker xử lý cross-project.
- Job bị mất sau crash.
- Retry deadlock vô hạn.
- API trả stale/ambiguous như exact.
- Test mapping tạo self-coverage giả.
- Migration làm mất file index, symbol, edge hoặc receipt.
- Graph được dùng để authorize mutation.
- Full validation còn failure chưa được phân loại rõ.

## 21. Thứ tự thực hiện R3

```text
1. Hoàn tất full validation và phân loại test failure.
2. Chốt symbol/scope/binding identity.
3. Hoàn thiện Rust semantic resolver.
4. Lưu ambiguous candidates và evidence.
5. Hoàn thiện reconciliation queue và version protection.
6. Hoàn thiện reverse invalidation.
7. Xử lý worker retry, lease, crash recovery và deadlock.
8. Hoàn thiện test coverage resolution.
9. Hoàn thiện Graph API trace/impact.
10. Hoàn thiện TypeScript resolver.
11. Hoàn thiện PHP/CSS scoped resolver.
12. Chạy acceptance matrix và operational smoke test project 10.
13. Đánh giá mức nghiệm thu và chỉ phát hành nếu đạt tiêu chí tương ứng.
```

## 22. Kết luận

R3 đặt yêu cầu rằng Code Index/Graph phải được đánh giá theo ba lớp riêng:

```text
Parser facts
  != Resolved graph

Resolved graph
  != Source truth

Source truth
  != Mutation receipt
```

Một graph có ít edge nhưng có checksum, version, confidence, evidence và status rõ ràng sẽ được ưu tiên hơn graph có nhiều edge nhưng không thể xác minh.
