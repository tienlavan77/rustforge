# Code Index và Code Graph Plan

> Status: Step 1–4 foundation completed / nền tảng Step 1–4 đã hoàn thành



## Trạng thái triển khai / Implementation status

Đã hoàn thành:

- [x] Migration project-scoped cho code index và graph.
- [x] Model `FileIndex`, `SymbolIndex`, `ParseResult`.
- [x] `CodeIndexScope` cố định `project_id`.
- [x] `CodeIndexError` contract.
- [x] Documentation extractor giữ summary từ comment source, không tự suy diễn.
- [x] `LanguageParser` contract.
- [x] Durable `code_index_jobs` migration và scoped queue.
- [x] Parser registry, scanner contract và Rust parser cơ bản.
- [x] Migration thêm `projects.source_folder` cho source folder tương đối.
- [x] Test checksum, excerpt, path policy, documentation summary và project scope.

Đang chờ triển khai:

- [x] Parser Rust cơ bản.
- [ ] FileScanner dùng FileService thực tế.
- [ ] Index repository và transactional re-index.
- [ ] Graph builder, projection, API/CLI và worker integration.

## Summary source / Nguồn summary

`summary` phải được trích xuất từ comment/documentation có trong source code theo quy tắc [.agents/coder/README.md](../.agents/coder/README.md). Không tự suy diễn summary chỉ từ tên file, tên symbol hoặc implementation nếu source không có documentation phù hợp.

The summary must be extracted from source comments/documentation according to `.agents/coder/README.md`. Do not invent a summary from only a filename, symbol name, or implementation when the source has no suitable documentation.

Nguồn dữ liệu:

- `code_index_files.summary`: module/file summary ở đầu file code.
- `code_index_symbols.summary`: comment ngay trước function, method, class hoặc constant.

Nếu comment không có hoặc không đủ rõ, lưu `NULL` hoặc trạng thái thiếu summary; không tạo nội dung giả. Summary phải giữ nguyên thông tin song ngữ nếu comment source viết song ngữ.

If documentation is missing or unclear, store `NULL` or a missing-summary state instead of fabricated text. Preserve bilingual content when the source comment is bilingual.

## Mục tiêu / Objective

Xây dựng nền tảng phân tích mã nguồn dùng chung cho mọi project và worker ForgeRust. Code Index giúp tìm file/symbol theo checksum; Code Graph lưu quan hệ giữa file, symbol, import, call, reference, dependency và test.

Build a shared source-analysis platform for every ForgeRust project and worker. Code Index retrieves files and symbols by checksum; Code Graph stores relationships between files, symbols, imports, calls, references, dependencies, and tests.

Index và graph không thay thế source file. Source luôn được đọc qua FileService và phải xác nhận SHA-256 trước khi dùng làm evidence hoặc sửa.

The index and graph never replace source files. Source must be read through FileService and its SHA-256 must be verified before it is used as evidence or edited.

## Kiến trúc tổng thể / Overall architecture

```text
Project Worker
  -> FileService
  -> CodeIndexer
      -> Language Parser
      -> Code Index Repository
      -> Code Graph Repository
      -> FTS/Search
      -> Embedding Queue
  -> Projection Service
  -> Execution Receipt
```

Các service dùng chung:

```text
CodeIndexService
CodeGraphService
ParserService
ProjectionService
SearchService
EmbeddingJobService
```

Worker chỉ truyền `project_id`; mọi service phải giữ project scope và không được đọc root của project khác.

Workers pass only `project_id`; every service must enforce project scope and must not read another project's root.

## Database schema

Nên dùng MariaDB hiện tại để giữ chung transaction và project scope. Nếu cần scale retrieval độc lập, có thể tách storage ở phase sau.

Use the existing MariaDB to share transactions and project scope. A separate retrieval store can be introduced later if scaling requires it.

### `code_index_files`

```sql
id BIGINT UNSIGNED PRIMARY KEY
project_id BIGINT UNSIGNED NOT NULL
path VARCHAR(1024) NOT NULL
language VARCHAR(50) NULL
sha256 CHAR(71) NOT NULL
size_bytes BIGINT UNSIGNED NOT NULL
summary TEXT NULL
indexed_at DATETIME(6) NOT NULL
index_version BIGINT UNSIGNED NOT NULL
UNIQUE (project_id, path)
INDEX (project_id, sha256)
```

### `code_index_symbols`

```sql
id BIGINT UNSIGNED PRIMARY KEY
project_id BIGINT UNSIGNED NOT NULL
file_id BIGINT UNSIGNED NOT NULL
symbol_key VARCHAR(512) NOT NULL
name VARCHAR(255) NOT NULL
kind VARCHAR(64) NOT NULL
start_line INT UNSIGNED NULL
end_line INT UNSIGNED NULL
summary TEXT NULL
signature TEXT NULL
content_sha256 CHAR(71) NULL
UNIQUE (project_id, symbol_key)
INDEX (project_id, file_id)
```

`symbol_key` phải ổn định trong project, ví dụ:

```text
src/auth/service.rs::AuthService::login
src/main.rs::main
```

`summary` của symbol mô tả ngắn chức năng và trách nhiệm của function, method, class hoặc constant. Summary không được dùng làm bằng chứng thay cho source đã xác nhận checksum.

`summary` describes the symbol's purpose and responsibility. It is retrieval metadata, not a substitute for checksum-verified source.

### `code_index_imports`

```sql
id BIGINT UNSIGNED PRIMARY KEY
project_id BIGINT UNSIGNED NOT NULL
source_file_id BIGINT UNSIGNED NOT NULL
target_file_id BIGINT UNSIGNED NULL
import_name VARCHAR(512) NOT NULL
relation_kind VARCHAR(64) NOT NULL
is_broken BOOLEAN NOT NULL DEFAULT FALSE
```

### `code_index_calls`

```sql
id BIGINT UNSIGNED PRIMARY KEY
project_id BIGINT UNSIGNED NOT NULL
source_file_id BIGINT UNSIGNED NOT NULL
caller_symbol_id BIGINT UNSIGNED NULL
target_symbol_id BIGINT UNSIGNED NULL
line INT UNSIGNED NULL
is_broken BOOLEAN NOT NULL DEFAULT FALSE
```

### `code_index_references`

```sql
id BIGINT UNSIGNED PRIMARY KEY
project_id BIGINT UNSIGNED NOT NULL
source_file_id BIGINT UNSIGNED NOT NULL
target_symbol_id BIGINT UNSIGNED NULL
line INT UNSIGNED NULL
is_broken BOOLEAN NOT NULL DEFAULT FALSE
```

### `code_index_tests`

```sql
test_file_id BIGINT UNSIGNED NOT NULL
source_file_id BIGINT UNSIGNED NOT NULL
test_name VARCHAR(512) NULL
PRIMARY KEY (test_file_id, source_file_id, test_name)
```

### `code_index_dependencies`

```sql
project_id BIGINT UNSIGNED NOT NULL
source_file_id BIGINT UNSIGNED NOT NULL
target_file_id BIGINT UNSIGNED NULL
kind VARCHAR(64) NOT NULL
is_broken BOOLEAN NOT NULL DEFAULT FALSE
PRIMARY KEY (project_id, source_file_id, target_file_id, kind)
```

Tất cả bảng index/graph đều phải có `project_id` hoặc suy ra chắc chắn từ file parent. Ưu tiên lưu trực tiếp để guard kiểm tra nhanh.

All index/graph tables must carry `project_id` or derive it unambiguously from the parent file. Store it directly where possible for fast guard checks.

## Code Index model

Code Index lưu metadata của file và symbol:

```text
FileIndex
- project_id
- path
- language
- sha256
- size_bytes
- indexed_at
- index_version
- summary

SymbolIndex
- project_id
- file_id
- symbol_key
- name
- kind
- start_line
- end_line
- signature
- content_sha256
```

Index không lưu toàn bộ source. Nội dung source do FileService cung cấp khi cần.

The index does not store full source. FileService provides source content when needed.

## Code Graph model

Graph biểu diễn các đỉnh và cạnh:

```text
File ──contains──> Symbol
File ──imports───> File
File ──exports───> Symbol/File
Symbol ──calls───> Symbol
File/Symbol ──references──> Symbol
Test ──covers───> File
File ──depends──> File
```

Quan hệ không resolve được vẫn được lưu với `is_broken = true`, thay vì tự xóa hoặc suy diễn target.

Unresolved relationships remain with `is_broken = true` instead of being silently deleted or guessed.

## Parser architecture

### Files to add / File thêm

```text
src/modules/code_index/
├── mod.rs
├── model.rs
├── error.rs
├── parser.rs
├── parser_registry.rs
├── file_scanner.rs
├── indexer.rs
├── graph_builder.rs
├── projection.rs
├── repository.rs
├── service.rs
└── search.rs
```

Parser interface:

```rust
trait LanguageParser {
    fn language(&self) -> &'static str;
    fn parse(&self, path: &str, source: &[u8]) -> Result<ParseResult, ParserError>;
}
```

`ParseResult` gồm:

```text
symbols
  - name
  - kind
  - summary
  - line range
imports
exports
calls
references
test_targets
dependencies
```

### Language support phases

Đã triển khai parser contract và adapter:

```text
Rust       -> syn
JavaScript -> tree-sitter-javascript
JSX        -> tree-sitter-javascript JSX grammar
TypeScript -> tree-sitter-typescript
TSX        -> tree-sitter-typescript TSX grammar
PHP        -> tree-sitter-php
CSS        -> tree-sitter-css
```

Parser không hỗ trợ language phải trả trạng thái `unsupported`, không làm worker crash.

An unsupported language must return `unsupported` status and must not crash the worker.

## File scanning

`FileScanner` phải dùng FileService, không tự đọc filesystem.

`FileScanner` must use FileService and must not read the filesystem directly.

Luồng scan:

```text
1. Nhận project_id.
2. Đọc danh sách file trong root qua FileService.
3. Áp dụng `.forgerust/excerpt`.
4. Bỏ qua file binary, file quá lớn và path bị ignore.
5. Đọc nội dung từng file qua FileService.
6. Tính/nhận checksum.
7. Chọn parser theo language/extension.
8. Gửi ParseResult cho Indexer.
```

Giới hạn cần cấu hình:

```env
CODE_INDEX_MAX_FILE_BYTES=2097152
CODE_INDEX_MAX_FILES_PER_RUN=10000
CODE_INDEX_MAX_PARSE_TIME_MS=5000
```

## Index update transaction

Khi file thay đổi:

```text
1. Đọc file qua FileService.
2. Lấy SHA-256 hiện tại.
3. So sánh SHA với index cũ.
4. Nếu không đổi, bỏ qua.
5. Parse source ở revision mới.
6. Upsert file index.
7. Xóa symbol/edge cũ của file.
8. Insert symbol/edge mới.
9. Update FTS.
10. Mark embedding cũ stale.
11. Commit transaction.
```

Không publish index version mới nếu transaction chưa commit thành công.

Never publish a new index version before the transaction commits successfully.

## Code Graph consistency

Khi xóa hoặc re-index file:

- Xóa/cập nhật symbols thuộc file.
- Cập nhật imports/exports liên quan.
- Cập nhật calls và references.
- Đánh dấu relation không resolve là broken.
- Cập nhật dependency edges.
- Cập nhật test map.

Không dùng graph stale để cấp quyền sửa file hoặc quyết định mutation.

Do not use stale graph data to authorize edits or decide mutations.

## Projection và retrieval

Thêm `ProjectionService` để trả context nhỏ cho agent:

```json
{
  "project_id": 3,
  "path": "src/auth/service.rs",
  "sha256": "sha256:...",
  "symbols": [],
  "imports": [],
  "calls": [],
  "references": [],
  "tests": [],
  "dependencies": [],
  "index_version": 12
}
```

Projection chỉ là candidate evidence. Summary được dùng để tìm kiếm và hiển thị context nhanh, nhưng trước khi sửa agent phải đọc source receipt qua FileService và xác nhận checksum.

A projection is candidate evidence only. Before editing, the agent must read the source receipt through FileService and verify the checksum.

## FTS và embedding

Phase đầu dùng MariaDB full-text hoặc bảng search riêng nếu phù hợp. Embedding là phase sau, không chặn Code Index/Graph cơ bản.

Gợi ý bảng:

```text
code_index_search
embedding_jobs
symbol_embeddings
index_metadata
```

Embedding phải lưu `content_checksum`. Khi checksum source đổi, embedding chuyển `stale`.

Embeddings must store `content_checksum`. When source checksum changes, the embedding becomes stale.

## Worker integration

Worker project sẽ gọi:

```text
FileService
CodeIndexService
CodeGraphService
ProjectionService
```

Worker không tự tạo parser state dùng chung giữa project nếu state đó có thể làm lẫn `project_id`.

A worker must not share parser state across projects when that state could mix project IDs.

Mỗi index task phải có:

```text
project_id
path
source_checksum
index_version
```

Worker A không được update index của project B. Guard phải kiểm tra `project_id` trước transaction.

## API dự kiến

Các API đọc có thể triển khai sau khi core service ổn định:

```http
GET /api/projects/{id}/index/status
POST /api/projects/{id}/index/rebuild
GET /api/projects/{id}/index/files
GET /api/projects/{id}/index/symbols
GET /api/projects/{id}/graph/dependencies
GET /api/projects/{id}/graph/callers
GET /api/projects/{id}/projection
```

API rebuild và mutation index yêu cầu Admin. API read có thể yêu cầu authenticated user tùy chính sách dữ liệu.

## CLI dự kiến

```bash
forgerust project index status --project-id 3
forgerust project index rebuild --project-id 3
forgerust project index files --project-id 3
forgerust project graph callers --project-id 3 --symbol "AuthService::login"
```

Các command phải gọi service dùng chung, không tự scan filesystem.

## Receipt và audit

Mỗi lần index/rebuild cần lưu receipt:

```text
IndexReceipt
- project_id
- started_at
- completed_at
- changed_paths
- indexed_paths
- skipped_paths
- broken_relations
- source_checksums
- index_version
- status
- error_message
```

Receipt phải phân biệt:

- File thay đổi trước execution.
- File worker thực sự đọc và index.
- File bị bỏ qua do excerpt hoặc giới hạn.
- Relation bị broken.

## Files to add / File sẽ thêm

```text
migrations/<timestamp>_create_code_index_tables.up.sql
migrations/<timestamp>_create_code_index_tables.down.sql
src/modules/code_index/mod.rs
src/modules/code_index/model.rs
src/modules/code_index/error.rs
src/modules/code_index/parser.rs
src/modules/code_index/parser_registry.rs
src/modules/code_index/file_scanner.rs
src/modules/code_index/indexer.rs
src/modules/code_index/graph_builder.rs
src/modules/code_index/projection.rs
src/modules/code_index/repository.rs
src/modules/code_index/service.rs
src/modules/code_index/search.rs
```

## Files to modify / File sẽ sửa

```text
src/modules/mod.rs
src/app_state.rs
src/modules/files/service.rs
src/worker/context.rs
src/worker/db_guard.rs
src/worker/runner.rs
src/cli/command.rs
src/cli/dispatcher.rs
src/cli/commands/mod.rs
Cargo.toml
.env.example
```

## Tests

Thêm:

```text
tests/code_index_files.rs
tests/code_index_symbols.rs
tests/code_graph.rs
tests/code_index_checksum.rs
tests/code_index_scope.rs
tests/code_index_projection.rs
```

Bắt buộc kiểm tra:

- Index file đúng project.
- Re-index không đổi checksum không tạo revision thừa.
- File đổi checksum tạo index revision mới.
- Symbol line range đúng.
- Import/call/reference resolve đúng.
- Relation broken được giữ lại.
- Worker A không index project B.
- Excerpt được áp dụng khi scan.
- File binary/file quá lớn được skip.
- Index transaction rollback khi parser hoặc DB lỗi.
- Projection trả checksum đúng source hiện tại.
- Stale graph không được dùng để authorize mutation.

## Thứ tự triển khai / Implementation order

```text
1. Database migration và project-scoped schema.
2. CodeIndex model/error.
3. WorkerDbGuard integration.
4. FileScanner dùng FileService.
5. LanguageParser trait và Rust parser.
6. JavaScript/TypeScript/PHP parser adapters.
7. File index repository.
8. Symbol index repository.
9. Graph builder và graph repository.
10. Transactional re-index.
11. ProjectionService.
12. Search/FTS.
13. CLI và read APIs.
14. Embedding queue.
15. Worker file-change integration.
16. Integration tests.
```

## Quyết định kiến trúc / Final decisions

```text
Source of truth:
  source file qua FileService

Revision guard:
  SHA-256 checksum

Scope:
  mọi record có project_id

Storage:
  MariaDB trong phase đầu

Parser:
  registry theo language

Graph:
  metadata/relations, không copy full source

Worker:
  mỗi project có context/index transaction riêng

Authorization:
  Code Index/Graph không thay thế FileService/RBAC

Mutation:
  chỉ được thực hiện sau khi xác nhận source checksum
```

## Kế hoạch code chi tiết / Detailed coding plan

### Step 0 — Chốt contract và scope

Mục tiêu: chốt model, checksum format, project scope và parser output trước khi viết repository.

Goal: finalize the model, checksum format, project scope, and parser output before writing repositories.

Files to add or modify / File thêm hoặc sửa:

```text
docs/code-index-graph-plan.md
src/modules/code_index/mod.rs
src/modules/code_index/model.rs
src/modules/code_index/error.rs
```

Việc cần làm:

- Định nghĩa `FileIndex`, `SymbolIndex`, `ImportEdge`, `CallEdge`, `ReferenceEdge`, `DependencyEdge`, `TestMap`.
- Dùng checksum format hiện tại của FileService: `sha256:<hex>`.
- Tất cả model có `project_id`.
- `summary` lấy từ documentation comment trong source theo `.agents/coder/README.md`.
- Không có documentation phù hợp thì `summary = NULL`.
- Không tự sinh summary từ tên hoặc implementation.

### Step 1 — Database migrations

Thêm migration:

```text
migrations/<timestamp>_create_code_index_tables.up.sql
migrations/<timestamp>_create_code_index_tables.down.sql
```

Tạo các bảng:

```text
code_index_files
code_index_symbols
code_index_imports
code_index_calls
code_index_references
code_index_tests
code_index_dependencies
code_index_metadata
```

Migration phải có:

- Foreign key theo project/file/symbol.
- `ON DELETE CASCADE` cho record con của file.
- Unique `(project_id, path)` cho file.
- Unique `(project_id, symbol_key)` cho symbol.
- Index theo `project_id`, checksum và path.
- `summary TEXT NULL` cho file và symbol.

Sau migration:

```bash
forgerust migrate
```

### Step 2 — Project-scoped repository

Thêm:

```text
src/modules/code_index/repository.rs
src/modules/code_index/scope.rs
```

Repository phải nhận scope cố định:

```rust
pub struct CodeIndexScope {
    pub project_id: u64,
}
```

Mọi query phải bind `scope.project_id`. Không cho method nhận `project_id` khác từ caller.

Implement theo thứ tự:

```text
upsert_file
find_file
find_files
delete_file_projection
insert_symbols
insert_edges
replace_file_projection
read_index_status
```

`replace_file_projection` phải chạy trong một transaction và xóa dữ liệu cũ của đúng file/project trước khi insert revision mới.

### Step 3 — Comment/documentation extractor

Thêm:

```text
src/modules/code_index/documentation.rs
```

Nhiệm vụ:

- Nhận comment/doc comment từ parser.
- Nhận module summary ở đầu file.
- Nhận comment ngay trước function/method/class/constant.
- Giữ cả English và Vietnamese nếu source có song ngữ.
- Chuẩn hóa whitespace nhưng không đổi meaning.
- Trả `None` nếu comment không tồn tại hoặc không đủ rõ.

Không dùng LLM hoặc suy luận tự do ở phase đầu.

Do not use an LLM or free-form inference in the first phase.

Output:

```text
FileDocumentation
- summary: Option<String>

SymbolDocumentation
- summary: Option<String>
```

### Step 4 — Parser trait và parser registry

Thêm:

```text
src/modules/code_index/parser.rs
src/modules/code_index/parser_registry.rs
src/modules/code_index/parsers/mod.rs
```

Interface:

```rust
trait LanguageParser {
    fn language(&self) -> &'static str;
    fn supports(&self, path: &str) -> bool;
    fn parse(&self, path: &str, source: &[u8]) -> Result<ParseResult, ParserError>;
}
```

`ParseResult` phải chứa:

```text
file_summary
symbols
imports
exports
calls
references
test_targets
dependencies
```

Registry chọn parser theo extension/language.

Nếu không hỗ trợ file:

```text
status = unsupported
summary = NULL nếu không có source documentation parse được
```

Không làm worker fail toàn bộ vì một file không được hỗ trợ.

### Step 5 — Rust parser trước

Triển khai parser Rust trước vì ForgeRust là Rust backend.

Thêm:

```text
src/modules/code_index/parsers/rust.rs
```

Parser cần lấy tối thiểu:

- Module/file documentation.
- Function và method.
- Struct, enum, trait, constant.
- `use` imports.
- Basic call/reference candidates.
- Test functions.
- Start/end line.
- Documentation comment summary.

Parser phải dùng AST/parser library phù hợp, không dùng regex cho symbol chính.

### Step 6 — Scanner dùng FileService

Thêm:

```text
src/modules/code_index/file_scanner.rs
```

Scanner flow:

```text
1. Nhận project_id.
2. Gọi FileService list_directory.
3. Bỏ path không nằm trong root.
4. Áp dụng .forgerust/excerpt.
5. Bỏ binary/file quá lớn.
6. Đọc bytes qua FileService.
7. Nhận checksum từ FileService.
8. Chọn parser.
9. Trả ScannedFile.
```

Không gọi `std::fs` trực tiếp trong scanner.

### Step 7 — Indexer và transaction

Thêm:

```text
src/modules/code_index/indexer.rs
src/modules/code_index/graph_builder.rs
```

Indexer flow cho một file:

```text
1. So sánh checksum hiện tại với index cũ.
2. Nếu không đổi, trả unchanged.
3. Parse source.
4. Tạo file summary từ file documentation.
5. Tạo symbol summary từ comments trước symbol.
6. Bắt đầu DB transaction.
7. Upsert code_index_files.
8. Xóa symbols/edges cũ của file.
9. Insert symbols mới.
10. Insert graph edges.
11. Commit transaction.
```

Nếu parse hoặc insert lỗi, transaction rollback và index cũ vẫn còn nguyên.

### Step 8 — Graph builder

Graph builder chuyển `ParseResult` thành edges:

```text
imports -> code_index_imports
calls -> code_index_calls
references -> code_index_references
tests -> code_index_tests
dependencies -> code_index_dependencies
```

Target chưa resolve:

```text
target_id = NULL
is_broken = TRUE
```

Không tự đoán target bằng tên gần giống.

### Step 9 — CodeIndexService và CodeGraphService

Thêm:

```text
src/modules/code_index/service.rs
src/modules/code_index/graph_service.rs
```

Service API:

```text
index_project(project_id)
index_file(project_id, path)
get_index_status(project_id)
list_indexed_files(project_id)
list_symbols(project_id, path)
get_callers(project_id, symbol_key)
get_dependencies(project_id, path)
get_projection(project_id, path)
```

Mọi method phải kiểm tra project scope trước khi repository call.

### Step 10 — AppState integration

Sửa:

```text
src/app_state.rs
src/modules/mod.rs
```

Thêm:

```rust
pub code_index: CodeIndexService,
pub code_graph: CodeGraphService,
```

Khởi tạo bằng pool hiện có trong server. Worker subprocess sẽ tự tạo service bằng worker pool riêng.

### Step 11 — Projection và API read

Thêm:

```text
src/modules/code_index/dto.rs
src/modules/code_index/handler.rs
```

API:

```http
GET /api/projects/{id}/index/status
GET /api/projects/{id}/index/files
GET /api/projects/{id}/index/symbols
GET /api/projects/{id}/graph/dependencies
GET /api/projects/{id}/graph/callers
GET /api/projects/{id}/projection
```

Rebuild API chỉ thêm sau khi service transaction ổn định:

```http
POST /api/projects/{id}/index/rebuild
```

Quyền:

- Read projection/index: authenticated user theo policy.
- Rebuild/index mutation: Admin.
- Không API nào bypass FileService.

### Step 12 — CLI

Sửa:

```text
src/cli/command.rs
src/cli/dispatcher.rs
src/cli/commands/mod.rs
```

Thêm:

```text
src/cli/commands/index.rs
src/cli/commands/graph.rs
```

Commands:

```bash
forgerust project index status --project-id 3
forgerust project index rebuild --project-id 3
forgerust project index files --project-id 3
forgerust project graph callers --project-id 3 --symbol "AuthService::login"
```

CLI gọi service dùng chung, không tự scan hoặc query bảng trực tiếp.

### Step 13 — Worker integration

Chỉ tích hợp sau khi CodeIndexService chạy độc lập và test pass.

Sửa:

```text
src/worker/context.rs
src/worker/db_guard.rs
src/worker/runner.rs
```

Worker event flow:

```text
FileService event
  -> checksum changed
  -> CodeIndexService index_file(project_id, path)
  -> CodeGraphService replace edges
  -> IndexReceipt
```

Worker không index file bị excerpt bỏ qua và không được dùng graph stale để authorize write.

### Step 14 — Search/embedding sau cùng

Chưa triển khai embedding trong phiên bản đầu. Sau khi index/graph ổn định mới thêm:

```text
src/modules/code_index/search.rs
src/modules/code_index/embedding.rs
```

Embedding phải lưu checksum và chuyển stale khi source đổi.

## Test plan chi tiết / Detailed test plan

### Unit tests

```text
tests/code_index_documentation.rs
tests/code_index_parser.rs
tests/code_index_checksum.rs
tests/code_index_scope.rs
tests/code_index_graph_builder.rs
```

Bắt buộc:

- Lấy file summary từ module doc comment.
- Lấy symbol summary từ comment ngay trước symbol.
- Giữ English và Vietnamese.
- Thiếu comment trả `NULL`.
- Không tự sinh summary từ tên.
- Parse line range đúng.
- Checksum đổi tạo revision.
- Checksum không đổi bỏ qua re-index.
- Worker scope không đọc project khác.
- Broken relation giữ `is_broken = true`.

### Integration tests

```text
tests/code_index_repository.rs
tests/code_index_service.rs
tests/code_index_api.rs
tests/code_index_cli.rs
```

Kiểm tra:

- Rebuild project.
- List indexed files.
- List symbols có summary.
- Lấy callers.
- Lấy projection có checksum.
- Rollback transaction khi parser/repository lỗi.
- Excerpt được áp dụng.
- API Admin rebuild.
- API read bị chặn đúng khi thiếu auth.

## Definition of done

Code Index/Graph chỉ được coi là hoàn thành khi:

- Migration chạy thành công.
- Tất cả record có project scope.
- Scanner chỉ dùng FileService.
- File summary lấy từ module comment.
- Symbol summary lấy từ comment trước symbol.
- Summary song ngữ được giữ nguyên.
- Không tự sinh summary khi thiếu comment.
- Re-index checksum-aware.
- Graph broken relation được giữ lại.
- Projection xác nhận checksum trước mutation.
- Worker guard không cross-project.
- API/CLI dùng service, không query trực tiếp.
- Unit và integration tests pass.
