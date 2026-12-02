# Hướng dẫn xử lý issue Code Index và Code Graph

> Tài liệu này được đối chiếu với implementation hiện tại của ForgeRust, không chỉ dựa trên design document.
>
> Mục tiêu là đưa hệ thống từ mức **basic index/candidate extraction** lên mức **Code Graph có semantic resolution đủ tin cậy để truy tìm code**.

## 1. Hiện trạng cần ghi nhớ

Code hiện tại đã có nền tảng:

- Project-scoped schema.
- File index với SHA-256.
- Symbol index cơ bản.
- Parser registry cho Rust, JavaScript, JSX, TypeScript, TSX, PHP và CSS.
- Durable code-index jobs.
- Worker watcher và re-index theo checksum.
- Transaction thay projection của một file.
- Các bảng imports, calls, references, tests và dependencies.
- Receipt cho lần index.

Các phần chưa hoàn chỉnh:

- Semantic binding resolution.
- Scope, namespace, module và receiver type.
- Resolver theo import/export binding.
- Graph reconciliation toàn project.
- Reverse dependency invalidation.
- Resolution status/confidence/evidence.
- Graph API cho callers/callees/impact/trace.
- Test mapping source chính xác.
- Fixture tests cho semantic graph.

Các file implementation chính:

```text
src/modules/code_index/model.rs
src/modules/code_index/parser.rs
src/modules/code_index/graph_resolver.rs
src/modules/code_index/index_repository.rs
src/modules/code_index/parser_registry.rs
src/modules/code_index/parsers/rust.rs
src/modules/code_index/parsers/tree_sitter.rs
src/worker/index_worker.rs
src/modules/code_index/receipt.rs
```

Migration chính:

```text
migrations/20261129000400_create_code_index_tables.up.sql
migrations/20261129000500_create_code_index_jobs.up.sql
migrations/20261129000700_create_code_index_receipts.up.sql
```

## 2. Nguyên tắc bắt buộc

### 2.1. Graph chỉ dùng để tìm candidate

Không dùng graph để:

- cấp authorization;
- tự quyết định file được phép sửa;
- suy luận `changed_paths`;
- thay thế source receipt;
- thay thế execution receipt.

Luồng đúng:

```text
Code Index/Graph
  -> tìm candidate
  -> đọc source qua FileService
  -> xác nhận SHA-256
  -> agent phân tích/sửa
  -> execution receipt ghi mutation thật
```

### 2.2. Không resolve chỉ bằng tên symbol

Không dùng logic tương đương:

```text
project_id + symbol_name -> target symbol
```

Một tên có thể xuất hiện trong nhiều file, module, namespace hoặc implementation. Khi resolver có nhiều candidate, phải trả về `ambiguous`, không chọn bừa.

### 2.3. Tách extraction khỏi resolution

Parser chỉ tạo facts/candidates từ source. Resolver mới liên kết candidate với target semantic.

```text
Parser
  -> declarations
  -> scopes
  -> imports
  -> exports
  -> bindings
  -> call candidates
  -> reference candidates

Resolver
  -> module resolution
  -> binding resolution
  -> symbol resolution
  -> call/reference resolution

Reconciliation
  -> resolve lại graph theo project snapshot
```

### 2.4. Không giảm broken count bằng cách đoán

Một edge `ambiguous` hoặc `unresolved` đúng vẫn tốt hơn một edge trỏ nhầm target.

## 3. Thứ tự triển khai tổng thể

Triển khai theo thứ tự sau:

```text
Phase 0: Chuẩn hóa contract và kiểm tra hiện trạng
Phase 1: Sửa model/migration cho candidate và resolution metadata
Phase 2: Sửa parser Rust và tạo semantic facts
Phase 3: Tạo GraphReconciliationService
Phase 4: Reverse dependency invalidation
Phase 5: Graph API và trace projection
Phase 6: Resolver JavaScript/TypeScript
Phase 7: Resolver PHP/CSS ở phạm vi phù hợp
Phase 8: Metrics, fixture tests và hardening
```

Không xây Graph API trace trước khi resolver và graph version có contract ổn định.

---

# Phase 0 — Chốt contract và baseline

## 0.1. Xác định boundary hiện tại

Các function hiện tại cần được xem xét:

- `index_repository::replace_file`
- `index_repository::replace_graph_edges`
- `graph_resolver::file_candidates`
- `graph_resolver::symbol_name`
- `parsers::rust::RustParser::parse`
- `parsers::tree_sitter::TreeSitterParser::parse`

`replace_graph_edges()` hiện mới tìm `file_id` rồi trả `Ok(())`, chưa thay graph edge thật. Không được coi function này là graph reconciliation đã hoàn chỉnh.

Có hai lựa chọn:

1. Implement đúng contract sau khi có reconciliation service.
2. Tạm thời bỏ public boundary này để tránh caller hiểu nhầm graph đã được cập nhật.

Không giữ API giả trong trạng thái production mà không ghi rõ limitation.

## 0.2. Tạo baseline metrics

Trước khi thay đổi resolver, ghi lại theo project/language/relation:

```text
files_total
symbols_total
imports_total
imports_broken
calls_total
calls_broken
references_total
references_broken
dependencies_total
```

Sau mỗi phase so sánh:

```text
resolved
ambiguous
unresolved
stale
unsupported
```

Không đánh giá chỉ bằng tổng số edge hoặc số broken giảm.

## 0.3. Chạy kiểm tra baseline

Chạy các kiểm tra hiện có:

```bash
cargo fmt --check
cargo check
cargo test --test worker_watcher
cargo test --test file_service
```

Nếu database test cần biến môi trường, phải chạy bằng cấu hình database test của project. Ghi lại test nào pass/fail trước khi sửa để phân biệt regression.

---

# Phase 1 — Sửa model và database contract

## 1.1. Tách candidate model khỏi resolved edge

Hiện tại `GraphEdge` chỉ có:

```rust
name
target
line
kind
```

Nên tách thành các model rõ ràng.

Ví dụ:

```rust
pub struct ImportCandidate {
    pub local_name: Option<String>,
    pub imported_name: Option<String>,
    pub module_specifier: String,
    pub kind: ImportKind,
    pub line: Option<u32>,
}

pub struct BindingCandidate {
    pub local_name: String,
    pub binding_kind: BindingKind,
    pub target_module: Option<String>,
    pub target_name: Option<String>,
    pub scope_hint: Option<String>,
    pub line: Option<u32>,
}

pub struct CallCandidate {
    pub expression: String,
    pub name: String,
    pub receiver: Option<String>,
    pub receiver_type: Option<String>,
    pub line: Option<u32>,
    pub caller_hint: Option<String>,
}

pub struct ReferenceCandidate {
    pub name: String,
    pub expression: Option<String>,
    pub line: Option<u32>,
}
```

Resolved edge nên là model khác:

```rust
pub struct ResolvedEdge {
    pub target_symbol_id: Option<u64>,
    pub resolution_status: ResolutionStatus,
    pub resolution_reason: Option<String>,
    pub resolution_method: Option<String>,
    pub confidence: Confidence,
    pub source_line: Option<u32>,
    pub target_sha256: Option<String>,
}
```

## 1.2. Bổ sung resolution status

Tối thiểu cần phân biệt:

```text
resolved
unresolved
ambiguous
stale
unsupported
```

Có thể giữ `is_broken` để tương thích migration cũ, nhưng phải quy ước:

```text
is_broken = false chỉ khi resolution_status = resolved
is_broken = true cho unresolved/ambiguous/stale/unsupported
```

Không suy luận ngược status chỉ từ `target_symbol_id IS NULL`.

## 1.3. Bổ sung metadata cho graph edge

Migration mới nên thêm vào các bảng imports/calls/references/dependencies:

```sql
resolution_status VARCHAR(32) NOT NULL DEFAULT 'unresolved',
resolution_reason VARCHAR(255) NULL,
resolution_method VARCHAR(64) NULL,
confidence VARCHAR(16) NOT NULL DEFAULT 'low',
resolver_version VARCHAR(64) NULL,
index_version BIGINT UNSIGNED NULL,
source_sha256 CHAR(71) NULL,
target_sha256 CHAR(71) NULL,
source_end_line INT UNSIGNED NULL
```

Nếu cần lưu nhiều candidate khi ambiguous, thêm bảng:

```text
code_index_edge_candidates
- id
- project_id
- edge_id
- target_symbol_id
- reason
- rank
```

Không nhét danh sách candidate vào một string không có schema.

## 1.4. Bổ sung semantic context cho symbols

Mở rộng `code_index_symbols`:

```sql
language VARCHAR(50) NULL,
module_path VARCHAR(1024) NULL,
namespace VARCHAR(1024) NULL,
parent_symbol_id BIGINT UNSIGNED NULL,
receiver_type VARCHAR(512) NULL,
signature_hash CHAR(64) NULL
```

`symbol_key` cần ổn định theo context. Với Rust, mục tiêu nên là:

```text
src/repository.rs::UserRepository::find
src/repository.rs::UserRepository::new
src/main.rs::main
```

Chưa cần đổi sang URI format ngay nếu làm migration phức tạp, nhưng phải bảo đảm parent/receiver/module được lưu riêng để resolver không phụ thuộc vào string parsing.

## 1.5. Thêm scope và binding tables

Đề xuất migration:

```text
migrations/<timestamp>_create_code_index_scopes.up.sql
migrations/<timestamp>_create_code_index_scopes.down.sql
```

Bảng scope:

```sql
CREATE TABLE code_index_scopes (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    project_id BIGINT UNSIGNED NOT NULL,
    file_id BIGINT UNSIGNED NOT NULL,
    parent_scope_id BIGINT UNSIGNED NULL,
    scope_kind VARCHAR(32) NOT NULL,
    name VARCHAR(512) NULL,
    start_line INT UNSIGNED NULL,
    end_line INT UNSIGNED NULL,
    PRIMARY KEY (id),
    INDEX (project_id, file_id),
    CONSTRAINT ...
);
```

Bảng bindings:

```sql
CREATE TABLE code_index_bindings (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    project_id BIGINT UNSIGNED NOT NULL,
    file_id BIGINT UNSIGNED NOT NULL,
    scope_id BIGINT UNSIGNED NULL,
    local_name VARCHAR(512) NOT NULL,
    binding_kind VARCHAR(64) NOT NULL,
    target_module VARCHAR(1024) NULL,
    target_name VARCHAR(512) NULL,
    target_symbol_id BIGINT UNSIGNED NULL,
    source_line INT UNSIGNED NULL,
    resolution_status VARCHAR(32) NOT NULL DEFAULT 'unresolved',
    PRIMARY KEY (id),
    INDEX (project_id, file_id, local_name),
    INDEX (project_id, target_symbol_id),
    CONSTRAINT ...
);
```

Mọi bảng vẫn phải có `project_id` hoặc được guard chắc chắn qua parent record.

---

# Phase 2 — Sửa parser Rust và tạo semantic facts

## 2.1. Không dùng scan text cho `use`

Hiện Rust parser lấy import bằng cách scan từng dòng có prefix `use`. Cách này không xử lý đúng nested use, multiline use, alias và glob.

Dùng AST `syn::ItemUse` để trích xuất:

```text
crate::repository::UserRepository
crate::repository::UserRepository as Repo
crate::repository::{UserRepository, UserQuery}
crate::repository::*
super::repository::UserRepository
self::repository::UserRepository
```

Parser cần trả:

```text
module_path
imported_name
local_name
is_glob
kind
source_line
```

## 2.2. Index đầy đủ item và parent context

Hiện Rust parser mới xử lý một phần:

```text
const, enum, fn, mod, struct, trait
```

Cần bổ sung:

```text
impl
method
associated function
type alias
macro nếu có thể xác định
static
union
```

Mỗi symbol cần biết parent:

```text
impl UserRepository
  -> method find
  -> method new
```

Không dùng tên `find` riêng làm identity.

## 2.3. Tạo scope tree

Trong lúc đi AST, tạo scope:

```text
module scope
  ├─ struct scope
  ├─ impl scope
  │   ├─ method scope
  │   └─ method scope
  └─ function scope
      └─ block scope
```

Visitor hiện tại dùng `Visit`, nên có thể mở rộng state:

```rust
struct RustVisitor<'a> {
    path: &'a str,
    scope_stack: Vec<ScopeCandidate>,
    symbols: Vec<SymbolCandidate>,
    bindings: Vec<BindingCandidate>,
    calls: Vec<CallCandidate>,
    references: Vec<ReferenceCandidate>,
}
```

## 2.4. Trích xuất receiver và type hint

Với:

```rust
fn run(repo: &UserRepository) {
    repo.find();
}
```

phải lưu candidate:

```text
receiver = repo
receiver_type = UserRepository
name = find
```

Với:

```rust
UserRepository::find(&repo)
```

phải lưu:

```text
receiver = UserRepository
name = find
call_kind = associated_function
```

Nếu type không xác định, để `None`; không đoán từ tên biến.

## 2.5. Tách caller extraction khỏi target resolution

Caller có thể xác định bằng scope và line range của symbol chứa call. Target chưa cần resolve trong parser.

```text
caller_symbol = Service::run
call_candidate = repo.find
resolver_target = chưa xác định
```

`resolve_caller()` hiện dựa trên line range là acceptable cho bước đầu, nhưng cần kiểm tra:

- symbol nested có range chồng nhau;
- method/impl scope;
- call tại boundary của range;
- macro-generated span.

---

# Phase 3 — Tạo GraphReconciliationService

## 3.1. Không resolve semantic trong `replace_file`

`replace_file()` hiện vừa:

- ghi file;
- ghi symbol;
- xóa edge;
- resolve import;
- resolve symbol;
- ghi calls/references.

Cần chia thành hai bước:

```text
File indexing transaction
  -> upsert file
  -> replace symbols
  -> replace scopes
  -> replace bindings/candidates
  -> commit

Graph reconciliation transaction
  -> load project snapshot
  -> resolve imports/exports
  -> resolve bindings
  -> resolve calls/references
  -> update resolved edges
  -> publish graph version
  -> commit
```

## 3.2. Contract service

Tạo module:

```text
src/modules/code_index/graph_reconciliation.rs
```

API gợi ý:

```rust
pub struct GraphReconciliationService {
    pool: MySqlPool,
}

impl GraphReconciliationService {
    pub async fn reconcile_project(
        &self,
        scope: CodeIndexScope,
    ) -> Result<GraphReconciliationReport, CodeIndexError>;

    pub async fn reconcile_files(
        &self,
        scope: CodeIndexScope,
        paths: &[String],
    ) -> Result<GraphReconciliationReport, CodeIndexError>;
}
```

Report:

```rust
pub struct GraphReconciliationReport {
    pub project_id: u64,
    pub index_version: u64,
    pub graph_version: u64,
    pub resolved: u64,
    pub ambiguous: u64,
    pub unresolved: u64,
    pub stale: u64,
}
```

## 3.3. Thứ tự resolver

Phải resolve theo thứ tự:

```text
1. Load indexed files
2. Load symbols
3. Build module/path index
4. Resolve imports
5. Resolve exports/re-exports
6. Resolve bindings
7. Resolve caller symbols
8. Resolve calls
9. Resolve references
10. Resolve dependencies
11. Calculate statistics
12. Publish graph version
```

Không resolve calls trước khi import/binding index sẵn sàng.

## 3.4. Symbol resolution algorithm tối thiểu

Với một call candidate, resolver thử theo thứ tự:

```text
1. Exact local function in current scope.
2. Exact binding in current scope.
3. Imported alias in current module.
4. Qualified module path.
5. Receiver type + method name.
6. Unique project candidate only khi scope/module cho phép.
7. Nếu nhiều candidate -> ambiguous.
8. Không có candidate -> unresolved.
```

Không dùng fallback “first matching name”.

## 3.5. Version và race protection

Mỗi reconciliation phải ghi:

```text
project_id
index_version
graph_version
resolver_version
```

Khi publish, chỉ commit nếu snapshot vẫn là version đang xử lý. Nếu có indexing mới hơn:

```text
batch cũ -> stale/aborted
batch mới -> được phép publish
```

Không cho graph version cũ ghi đè graph version mới.

---

# Phase 4 — Reverse dependency invalidation

## 4.1. Tạo reverse indexes

Cần index nhanh các source đang trỏ tới target:

```sql
INDEX idx_code_index_imports_target
    (project_id, target_file_id),
INDEX idx_code_index_calls_target
    (project_id, target_symbol_id),
INDEX idx_code_index_references_target
    (project_id, target_symbol_id),
INDEX idx_code_index_dependencies_target
    (project_id, target_file_id)
```

Nếu target bị null khi delete, không thể truy ra đầy đủ target cũ. Vì vậy nên lưu target identity/path trong edge hoặc edge history trước khi set null.

## 4.2. Phân loại thay đổi

### Chỉ đổi implementation

Nếu export và signature không đổi:

```text
- update file checksum
- replace candidates của file
- update calls/references trong file
- không cần re-resolve toàn bộ importers
```

### Đổi symbol/export/signature

Queue:

```text
- importers
- callers
- references
- tests liên quan
```

### Rename/delete

```text
- đánh dấu edges stale
- queue reverse dependents
- không chọn target mới chỉ vì trùng tên
- sau khi reconcile mới chuyển resolved/unresolved/ambiguous
```

## 4.3. Tích hợp với worker

`index_worker.rs` sau khi commit file candidate nên enqueue reconciliation:

```text
file index completed
  -> determine affected files
  -> enqueue reconcile job
  -> worker reconcile project/path set
```

Không chạy full project rebuild cho mọi file change nếu reverse dependency đã đủ.

Có thể thêm event type:

```text
index_file
reconcile_file
reconcile_project
```

Job phải giữ:

```text
project_id
path
source_checksum
index_version
```

---

# Phase 5 — Sửa test mapping

## 5.1. Vấn đề hiện tại

Khi ghi `code_index_tests`, code hiện tại bind cả `test_file_id` và `source_file_id` bằng file đang index. Điều này tạo self-mapping, không chứng minh test cover source file nào.

Không được tạo quan hệ `covers` nếu chưa xác định được target.

## 5.2. Tách test candidate

Parser trả:

```rust
pub struct TestCandidate {
    pub test_name: String,
    pub target_hint: Option<String>,
    pub line: Option<u32>,
}
```

Resolver mới xác định:

```text
test file -> source file
```

Nguồn evidence có thể là:

- import source module trong test;
- module path;
- symbol được gọi trong test;
- naming convention chỉ dùng làm candidate, không làm exact evidence;
- explicit annotation nếu project có.

Nếu không xác định được source file:

```text
status = unresolved
```

không tự tạo `test_file_id = source_file_id`.

---

# Phase 6 — Graph API và trace projection

Chỉ triển khai sau khi Phase 1–4 đã có contract ổn định.

## 6.1. API tối thiểu

```http
GET /api/projects/{id}/index/status
GET /api/projects/{id}/index/files
GET /api/projects/{id}/index/symbols
GET /api/projects/{id}/graph/definition
GET /api/projects/{id}/graph/callers
GET /api/projects/{id}/graph/callees
GET /api/projects/{id}/graph/references
GET /api/projects/{id}/graph/dependencies
GET /api/projects/{id}/graph/tests
GET /api/projects/{id}/graph/impact
POST /api/projects/{id}/graph/trace
```

Mọi query phải:

- bind project scope từ route;
- không nhận project_id khác trong body để override;
- trả path tương đối;
- trả line/range;
- trả checksum;
- trả resolution status;
- trả graph/index version;
- không dùng broken edge như exact edge mặc định.

## 6.2. Trace request

```json
{
  "query": "checkpoint không được lưu khi stream dừng",
  "root_symbol": null,
  "max_depth": 3,
  "max_nodes": 100,
  "max_edges": 300,
  "include_tests": true,
  "include_unresolved": true,
  "min_confidence": "medium"
}
```

`query` text chỉ dùng cho candidate retrieval qua FTS/search. Nó không được tự biến thành semantic edge.

## 6.3. Trace response

```json
{
  "root": {
    "path": "src/stream.rs",
    "symbol_key": "src/stream.rs::stream",
    "sha256": "sha256:..."
  },
  "paths": [
    {
      "from": "src/stream.rs::stream",
      "to": "src/checkpoint.rs::CheckpointStore::mark_stopped",
      "relation": "calls",
      "line": 94,
      "status": "resolved",
      "confidence": "high",
      "source_sha256": "sha256:...",
      "target_sha256": "sha256:..."
    }
  ],
  "tests": [],
  "unresolved": [],
  "ambiguous": [],
  "index_version": 42,
  "graph_version": 42
}
```

Projection là candidate evidence. Trước mutation, agent vẫn phải đọc source và xác nhận checksum.

---

# Phase 7 — JavaScript/TypeScript resolver

Sau Rust mới triển khai semantic resolver cho JavaScript/TypeScript.

## 7.1. Không scan import bằng text

Tree-sitter parser hiện scan dòng bắt đầu bằng `import` hoặc `require`. Cần dùng AST node để lấy:

```text
named import
alias import
default import
namespace import
require binding
export declaration
export from
export star
```

## 7.2. Module resolution

Resolver cần hỗ trợ theo thứ tự:

```text
1. Relative path
2. Extension candidates
3. index file
4. tsconfig baseUrl/paths
5. package.json exports
6. package main/module
7. package subpath
```

Chỉ tạo exact edge khi module được resolve duy nhất.

## 7.3. Dynamic JavaScript

Các trường hợp như:

```javascript
object[methodName]();
const fn = table[name];
```

phải trả:

```text
unresolved
reason = dynamic_dispatch
```

Không dùng tên gần giống làm target exact.

---

# Phase 8 — PHP và CSS

## 8.1. PHP

Ưu tiên:

- namespace declaration;
- `use` alias;
- PSR-4 mapping;
- static method call;
- instance method khi type rõ;
- class inheritance nếu có thể xác định.

Dynamic call giữ `unresolved`:

```text
reason = dynamic_dispatch
```

## 8.2. CSS

Chỉ index:

- selector;
- `@import` stylesheet dependency;
- asset dependency khi path xác định.

Không tạo call graph application từ CSS selector.

---

# Phase 9 — Tests bắt buộc

## 9.1. Unit tests

Thêm hoặc mở rộng:

```text
tests/code_index_parser.rs
tests/code_index_graph_builder.rs
tests/code_index_resolution.rs
tests/code_index_scope.rs
```

Kiểm tra:

- Rust item line range.
- Rust nested module.
- Rust `use` alias.
- Rust glob import là ambiguous.
- Method có receiver type.
- Caller được xác định đúng scope.
- Hai symbol cùng tên không resolve nhầm.
- Dynamic call không thành exact edge.
- Thiếu target trả unresolved.

## 9.2. Fixture tests

Tạo fixture:

```text
tests/fixtures/graph/rust/basic_calls/
tests/fixtures/graph/rust/aliases/
tests/fixtures/graph/rust/modules/
tests/fixtures/graph/rust/impl_methods/
tests/fixtures/graph/rust/ambiguous_symbols/
tests/fixtures/graph/rust/deleted_target/
tests/fixtures/graph/typescript/named_import/
tests/fixtures/graph/typescript/default_import/
tests/fixtures/graph/typescript/re_export/
```

Mỗi fixture nên có:

```text
source files
expected_symbols.json
expected_edges.json
expected_stats.json
```

## 9.3. Integration tests

Bắt buộc kiểm tra:

1. Project A không resolve sang project B.
2. Re-index cùng checksum không tạo revision thừa.
3. Target đổi checksum cập nhật stale edge.
4. Target rename/delete queue reverse dependents.
5. Reconciliation chạy hai lần cho cùng snapshot cho cùng kết quả.
6. Batch cũ không ghi đè graph version mới.
7. Parser lỗi rollback projection cũ.
8. Test mapping không tạo self-coverage giả.
9. Graph API trả đúng source/target path.
10. Graph API trả checksum và resolution status.
11. Broken/ambiguous edge không được trả như exact edge.
12. Trace tôn trọng `max_depth` và `max_nodes`.

## 9.4. Regression test worker

Giữ các test hiện tại:

```text
tests/worker_watcher.rs
tests/file_service.rs
```

Đặc biệt không làm hỏng:

- checksum superseded job;
- invalid source recovery;
- exclude path;
- delete event;
- worker shutdown;
- project scope.

---

# 10. Definition of Done theo phase

## Phase 1 hoàn thành khi

- Candidate model tách khỏi resolved edge.
- Edge có resolution status/reason/confidence.
- Có source/target checksum và version.
- Có migration rollback.

## Phase 2 hoàn thành khi

- Rust `use` parse bằng AST.
- Có scope/parent symbol.
- Có local binding và receiver hint.
- Không dùng symbol name đơn để tạo exact target.

## Phase 3 hoàn thành khi

- Có `GraphReconciliationService` độc lập.
- Resolve imports trước calls.
- Reconcile idempotent.
- Có graph version và resolver version.
- Batch cũ không ghi đè batch mới.

## Phase 4 hoàn thành khi

- Target change/delete đánh dấu edge stale.
- Reverse dependents được queue.
- Signature/export change re-resolve callers/references.

## Phase 5 hoàn thành khi

- Test mapping không còn self-mapping giả.
- Test unresolved được biểu diễn rõ ràng.
- Có ít nhất một fixture test cover đúng source file.

## Phase 6 hoàn thành khi

- Có callers/callees/references/impact/tests.
- Có trace giới hạn depth/node.
- Có checksum và graph version trong projection.
- Không API nào dùng graph để authorize mutation.

## Toàn bộ Code Graph được coi là usable khi

- Resolver riêng có test cho từng language/relation.
- Không chọn sai target trong ambiguous case.
- Có metrics resolved/ambiguous/unresolved/stale.
- Có reverse invalidation.
- Có source checksum evidence.
- Có integration test cross-project isolation.
- Graph chỉ là candidate evidence, không phải mutation truth.

---

# 11. Các lỗi cần tránh

## Không làm các việc sau

- Không giảm broken count bằng cách chọn symbol đầu tiên.
- Không dùng embedding để quyết định A gọi chính xác B.
- Không dùng filename convention làm exact test coverage.
- Không resolve toàn bộ graph trong transaction của một file.
- Không để API `replace_graph_edges` giả tạo cảm giác đã reconcile.
- Không dùng graph stale để quyết định sửa file.
- Không chạy full rebuild sau mọi file change nếu có thể invalidation incremental.
- Không đánh dấu `resolved` chỉ vì target name trùng.

## Kết luận

Lộ trình thực tế của ForgeRust nên là:

```text
Basic index/candidate extraction
  -> binding-aware models
  -> Rust semantic resolver
  -> project graph reconciliation
  -> reverse invalidation
  -> trace projection/API
  -> TypeScript resolver
  -> PHP/CSS scoped resolver
```

Ưu tiên cao nhất là **độ chính xác và khả năng giải thích của edge**, không phải số lượng edge được resolve. Mỗi edge phải cho biết:

```text
edge này trỏ tới đâu,
được resolve bằng cách nào,
độ tin cậy bao nhiêu,
ở revision nào,
và source checksum nào đã được dùng.
```
