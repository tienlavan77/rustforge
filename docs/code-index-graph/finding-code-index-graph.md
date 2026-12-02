# Hướng xử lý Code Index và Code Graph để truy tìm code

## 1. Mục tiêu

Code Index và Code Graph cần giúp agent trả lời chính xác các câu hỏi:

- Symbol hoặc file nào liên quan tới issue?
- Ai gọi symbol này?
- Symbol này gọi những symbol nào?
- File nào bị ảnh hưởng nếu thay đổi contract?
- Test nào liên quan?
- Quan hệ nào được xác nhận, quan hệ nào mơ hồ hoặc stale?

Graph không phải source of truth cho mutation. Graph chỉ dùng để tìm candidate và thu hẹp phạm vi đọc. Source thật vẫn phải được đọc qua FileService và kiểm tra SHA-256 trước khi làm evidence hoặc sửa file.

```text
Code Index/Graph
  -> candidate discovery
  -> source đọc qua FileService
  -> xác nhận checksum
  -> agent phân tích/sửa code
  -> execution receipt ghi mutation thực tế
```

## 2. Các nguyên tắc chính

### 2.1. Không chọn target chỉ vì trùng tên

Không được resolve theo quy tắc:

```text
project_id + symbol_name -> chọn symbol đầu tiên
```

Khi có nhiều ứng viên, phải trả về `ambiguous` thay vì chọn nhầm target.

### 2.2. Tách parser khỏi resolver

Parser chỉ trích xuất facts/candidate từ AST. Parser không nên tự quyết định semantic target.

```text
Parser extraction
  -> declarations
  -> imports/exports
  -> bindings
  -> call candidates
  -> reference candidates

Language resolver
  -> module resolution
  -> scope resolution
  -> binding resolution
  -> target symbol resolution

Graph reconciliation
  -> cập nhật edges toàn project
```

Ví dụ parser chỉ trả:

```text
caller: Service::run
receiver: repo
name: find
line: 42
```

Resolver mới xác định `repo` có type gì và `find` trỏ tới implementation nào.

### 2.3. Graph phải biểu diễn độ tin cậy

`target_id` và `is_broken` là chưa đủ để phân biệt các trường hợp khác nhau. Mỗi edge nên có:

```text
resolution_status:
  - resolved
  - unresolved
  - ambiguous
  - stale
  - unsupported

resolution_reason
resolution_method
confidence:
  - exact
  - high
  - medium
  - low
resolver_version
index_version
source_sha256
target_sha256
source_line
source_end_line
evidence_range hoặc evidence_text
```

Ví dụ:

```json
{
  "relation": "calls",
  "source": "src/stream.rs::stream",
  "target": "src/checkpoint.rs::CheckpointStore::mark_stopped",
  "status": "resolved",
  "confidence": "high",
  "method": "imported_binding",
  "source_sha256": "sha256:...",
  "target_sha256": "sha256:...",
  "resolver_version": "rust-v2"
}
```

Có thể giữ `is_broken` để tương thích, nhưng nên bổ sung trạng thái chi tiết.

## 3. Bổ sung semantic context cho symbol

Symbol table hiện cần thêm thông tin để resolver phân biệt các symbol cùng tên.

### 3.1. Symbol identity

`symbol_key` nên ổn định và chứa đủ ngữ cảnh:

```text
rust://project/3/src/repository.rs::UserRepository::find
rust://project/3/src/main.rs::main
typescript://project/3/src/user.ts::UserService.find
php://project/3/src/UserService.php::App\\Services\\UserService::find
```

Ngoài `symbol_key`, nên lưu:

```text
language
module_path
namespace
parent_symbol_id
receiver_type
signature
signature_hash
```

### 3.2. Scope table

Đề xuất bảng `code_index_scopes`:

```text
id
project_id
file_id
parent_scope_id
scope_kind
name
start_line
end_line
```

Các loại scope:

```text
module
namespace
class
struct
trait
impl
function
block
closure
```

### 3.3. Binding table

Đề xuất bảng `code_index_bindings`:

```text
id
project_id
file_id
scope_id
local_name
binding_kind
target_module
target_name
target_symbol_id
source_line
resolution_status
```

Ví dụ:

```text
file: src/service.rs
scope: Service::run
local_name: repo
binding_kind: parameter
target_type: UserRepository
```

Hoặc:

```text
file: src/service.rs
scope: module
local_name: Repo
binding_kind: import
target_module: crate::repository
target_name: UserRepository
```

## 4. Resolver theo ngôn ngữ

Không nên kỳ vọng mọi parser đạt cùng một mức semantic. Mỗi language/relation cần có Definition of Done riêng.

### 4.1. Rust — ưu tiên cao nhất

ForgeRust nên làm Rust resolver trước.

#### Module và import

Cần xử lý:

```rust
mod foo;
use crate::foo::Bar;
use super::foo::Bar;
use self::foo::Bar;
use crate::repository::UserRepository as Repo;
use crate::repository::{UserRepository, UserQuery};
```

Với glob import:

```rust
use crate::repository::*;
```

Nếu có nhiều candidate, giữ:

```text
resolution_status = ambiguous
resolution_reason = glob_import
```

Không chọn bừa một target.

#### Local và imported call

```rust
fn run() {
    helper();
}

use crate::helper::load;

fn run() {
    load();
}
```

#### Method và associated function

```rust
impl UserRepository {
    fn find(&self) {}
}

repo.find();
UserRepository::find(&repo);
```

Resolver cần dùng:

```text
receiver type = UserRepository
method = find
```

để tìm `UserRepository::find`.

#### Trait/dynamic dispatch

```rust
let repo: Box<dyn Repository> = ...;
repo.find();
```

Không nên tự chọn một implementation. Trả về candidate list:

```text
resolution_status = ambiguous
confidence = low
candidate_targets = [...]
```

### 4.2. JavaScript/TypeScript

Cần xử lý:

```typescript
import { find } from "./repository";
import { find as findUser } from "./repository";
import UserRepository from "./repository";
import * as repository from "./repository";
export { find };
export { find as findUser } from "./repository";
export * from "./repository";
```

Thứ tự resolve:

```text
1. Resolve module specifier
2. Đọc tsconfig paths/baseUrl
3. Resolve package exports/main/module
4. Resolve extension và index file
5. Resolve export name
6. Resolve local binding
7. Resolve call/reference
```

Với method TypeScript, ưu tiên:

```text
1. Receiver có type annotation rõ
2. Receiver infer được từ constructor
3. Receiver là imported class
4. Chỉ có một implementation phù hợp
5. Nhiều implementation -> ambiguous
6. any/dynamic -> unresolved
```

### 4.3. PHP

Ưu tiên các trường hợp tĩnh:

- Namespace declaration.
- `use` import và alias.
- PSR-4 autoload mapping.
- Class method rõ ràng.
- Static call.
- Instance call khi type có thể xác định.

Dynamic call nên giữ:

```text
resolution_status = unresolved
resolution_reason = dynamic_dispatch
```

### 4.4. CSS

CSS nên được giới hạn ở:

- selector index;
- stylesheet import dependency;
- asset dependency nếu xác định được.

Không nên tạo call graph giả giữa CSS và application code.

## 5. Graph Reconciliation Service

Cần tạo service độc lập thay vì resolve hoàn toàn trong từng `index_file`.

```text
GraphReconciliationService
├── load_project_snapshot
├── build_module_index
├── build_symbol_index
├── build_scope_index
├── resolve_imports
├── resolve_exports
├── resolve_bindings
├── resolve_references
├── resolve_calls
├── resolve_dependencies
├── calculate_resolution_stats
└── publish_graph_revision
```

Luồng đề xuất:

```text
File index jobs
  -> parse changed files
  -> commit extraction facts
  -> start reconciliation batch
  -> resolve imports/exports
  -> resolve bindings
  -> resolve calls/references
  -> mark stale edges
  -> write statistics
  -> publish graph revision
```

Mỗi batch phải chạy trên project snapshot:

```text
project_id = 3
index_version = 42
graph_version = 42
resolver_version = rust-v2
```

Batch cũ không được ghi đè graph mới hơn.

## 6. Reverse dependency invalidation

Khi file B thay đổi, phải tìm các file có khả năng bị ảnh hưởng:

```text
B changed
  ├─ importers of B
  ├─ callers of symbols in B
  ├─ references to symbols in B
  ├─ tests covering B
  └─ files depending on B
```

Cần index nhanh theo target:

```sql
(project_id, target_file_id)
(project_id, target_symbol_id)
```

### Mức độ invalidation

#### Chỉ đổi implementation

Nếu signature và export không đổi:

```text
- cập nhật file/symbol checksum
- cập nhật calls/references trong file
- không cần re-resolve toàn bộ callers
```

#### Đổi export hoặc signature

Cần re-resolve:

```text
- importers
- callers
- references
- tests liên quan
```

#### Rename hoặc delete

Cần:

```text
- đánh dấu target edge là stale/unresolved
- queue source files bị ảnh hưởng
- không âm thầm xóa lịch sử resolution
```

## 7. API phục vụ truy tìm issue

Graph API nên trả lời các câu hỏi thực tế thay vì chỉ trả raw rows.

```http
GET /api/projects/{id}/graph/definition?symbol_key=...
GET /api/projects/{id}/graph/callers?symbol_key=...
GET /api/projects/{id}/graph/callees?symbol_key=...
GET /api/projects/{id}/graph/references?symbol_key=...
GET /api/projects/{id}/graph/impact?path=src/repository.rs&depth=2
GET /api/projects/{id}/graph/tests?symbol_key=...
POST /api/projects/{id}/graph/trace
```

Request `trace`:

```json
{
  "query": "checkpoint không được lưu khi stream dừng",
  "max_depth": 3,
  "max_nodes": 100,
  "include_tests": true,
  "min_confidence": "high"
}
```

Response nên trả evidence path:

```json
{
  "root": "src/stream.rs::stream",
  "paths": [
    {
      "relation": "calls",
      "from": "src/stream.rs::stream",
      "to": "src/checkpoint.rs::CheckpointStore::mark_stopped",
      "line": 94,
      "confidence": "high"
    }
  ],
  "tests": [
    {
      "path": "tests/stream.rs",
      "confidence": "medium"
    }
  ],
  "stale_edges": 1,
  "unresolved_edges": 2,
  "graph_version": 42
}
```

## 8. Trace projection cho agent

Projection nên hỗ trợ context nhiều tầng:

```json
{
  "root": {
    "path": "src/stream.rs",
    "symbol": "stream",
    "sha256": "sha256:..."
  },
  "definitions": [],
  "callers": [],
  "callees": [],
  "references": [],
  "dependencies": [],
  "tests": [],
  "unresolved": [],
  "ambiguous": [],
  "index_version": 42,
  "graph_version": 42
}
```

Các giới hạn bắt buộc:

```text
max_depth
max_nodes
max_edges
max_files
min_confidence
include_broken
```

Agent chỉ đọc source của các node trong projection, thay vì scan toàn repository.

## 9. Phân biệt ba loại evidence

### Graph evidence

```text
Parser và resolver cho rằng A liên quan tới B.
```

### Source evidence

```text
Source tại line/range đã được đọc qua FileService và checksum còn khớp.
```

### Mutation evidence

```text
Execution receipt xác nhận file nào thực sự bị thay đổi.
```

Quy tắc:

```text
Graph -> candidate discovery
Source receipt -> code understanding
Execution receipt -> mutation truth
```

Không được dùng graph edge để:

- tự động sửa file;
- cấp authorization;
- kết luận `changed_paths`;
- thay thế owner execution receipt.

## 10. Tách các loại dependency

Không nên gộp mọi quan hệ vào một dependency graph duy nhất. Nên phân biệt:

```text
module_dependency
import_dependency
build_dependency
runtime_dependency
test_dependency
generated_dependency
asset_dependency
```

Ví dụ:

```text
src/service.rs
  ├─ imports -> src/repository.rs
  ├─ calls -> UserRepository::find
  ├─ tested_by -> tests/service.rs
  └─ generated_from -> schema/user.sql
```

## 11. Graph quality metrics

Mỗi lần reconciliation cần ghi:

```text
files_indexed
symbols_indexed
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
resolution_rate
high_confidence_rate
stale_edge_count
```

Ví dụ:

```json
{
  "language": "rust",
  "calls": {
    "total": 4041,
    "resolved": 2810,
    "ambiguous": 320,
    "unresolved": 911
  },
  "resolution_rate": 0.695
}
```

CLI nên cảnh báo theo language/relation:

```text
Rust call graph: 69.5% resolved, usable with source verification.
PHP dynamic calls: 18.2% resolved, candidate discovery only.
```

Không nên chỉ hiển thị tổng số edge đã index.

## 12. Test strategy

Nên tạo fixture nhỏ theo từng ngôn ngữ.

```text
tests/fixtures/graph/rust/
├── basic_calls/
├── aliases/
├── modules/
├── impl_methods/
├── trait_dispatch/
├── ambiguous_symbols/
└── deleted_target/

tests/fixtures/graph/typescript/
├── named_import/
├── default_import/
├── namespace_import/
├── re_export/
├── tsconfig_alias/
└── dynamic_call/
```

Mỗi fixture nên có:

```text
source files
expected_symbols.json
expected_edges.json
expected_resolution_stats.json
```

Test bắt buộc:

1. Hai symbol cùng tên không được resolve nhầm.
2. Alias import resolve đúng.
3. Re-export resolve đúng.
4. Target bị xóa chuyển thành `stale` hoặc `unresolved`.
5. Target đổi signature re-resolve callers.
6. File project A không thể target sang project B.
7. Glob import tạo `ambiguous`, không chọn bừa.
8. Dynamic call không tạo exact edge.
9. Reconcile hai lần trên cùng snapshot cho cùng kết quả.
10. Reconcile version cũ không ghi đè version mới.
11. Transaction rollback giữ graph cũ khi resolver/repository lỗi.
12. Projection trả source checksum tương ứng với graph version.

## 13. Thứ tự triển khai

### Phase A — Rust graph chính xác

1. Chuẩn hóa `symbol_key`.
2. Bổ sung scope, module, binding, receiver type.
3. Tách parser candidate khỏi resolver.
4. Implement Rust module/import resolver.
5. Implement local và imported call resolver.
6. Implement method/impl resolver.
7. Thêm resolution status/reason/confidence.
8. Thêm fixture tests và graph statistics.

### Phase B — Reconciliation và invalidation

1. Tạo `GraphReconciliationService`.
2. Chạy theo project snapshot.
3. Thêm `index_version` và `resolver_version` cho edge.
4. Thêm reverse dependency index.
5. Queue re-resolve khi target đổi.
6. Xử lý rename/delete.
7. Đảm bảo transaction và idempotency.

### Phase C — Projection và trace API

1. Definition.
2. Callers.
3. Callees.
4. References.
5. Impact analysis.
6. Tests.
7. Trace với depth/confidence limit.
8. Projection checksum-aware.

### Phase D — JavaScript/TypeScript

1. Module resolution.
2. Named/default/namespace import.
3. Re-export.
4. `tsconfig` aliases.
5. Class method/type resolution.
6. Dynamic dispatch status.

### Phase E — PHP và CSS

PHP ưu tiên namespace/import/autoload/class method. Dynamic calls giữ `unresolved`.

CSS chỉ làm selector, stylesheet và asset dependency.

Embedding chỉ thêm sau khi exact/index graph đã ổn định. Embedding phù hợp cho semantic search, không dùng để quyết định chính xác A gọi B.

## 14. Definition of trustworthy graph

Graph chỉ được coi là usable cho một language/relation khi:

- Có resolver riêng cho language đó.
- Có fixture tests cho binding và scope.
- Không chọn sai target trong trường hợp ambiguous.
- Có resolution statistics.
- Edge có checksum và version.
- Có invalidation khi target thay đổi.
- Projection trả được source evidence cần thiết.
- Graph stale/unresolved không được dùng làm mutation authorization.

## 15. Kết luận

Ưu tiên giảm graph sai trước khi tăng số lượng edge resolve được.

```text
Binding-aware symbol model
  -> language-specific resolver
  -> reconciliation + reverse invalidation
  -> trace projection có confidence/checksum
  -> source verification qua FileService
  -> mutation receipt độc lập
```

Một edge `ambiguous` hoặc `unresolved` được đánh dấu đúng an toàn và hữu ích hơn một edge trỏ nhầm target.
