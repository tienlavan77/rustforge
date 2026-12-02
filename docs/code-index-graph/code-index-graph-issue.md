# Code Index và Code Graph Issues / Các tồn tại Code Index và Code Graph

> Status: open / đang theo dõi
>
> Scope: Code Index, Code Graph, parser và graph API của ForgeRust.

## Tổng quan / Overview

Code Index và Code Graph hiện đã có nền tảng chạy được: migration, project scope, FileService pipeline, checksum, durable jobs, parser registry, worker re-index và một số graph tables. Tuy nhiên phần graph resolution chưa đủ chính xác để dùng làm code graph đáng tin cậy.

The Code Index and Code Graph foundation is running: migrations, project scope, FileService pipeline, checksums, durable jobs, parser registry, worker re-indexing, and graph tables exist. Graph resolution is not yet accurate enough for a trustworthy code graph.

## 1. Parser chưa tạo đủ ngữ nghĩa graph / Parser semantics are incomplete

- Rust parser mới lấy một phần `use`, call và qualified path.
- Call chưa luôn xác định được receiver, namespace hoặc type của method.
- Method call chưa resolve được implementation thực tế.
- JavaScript/TypeScript/JSX/TSX parser mới có candidate import/call/reference cơ bản.
- PHP parser chưa hoàn thiện namespace, `use`, class method và dynamic call.
- CSS chỉ index selector; không có graph dependency có ý nghĩa giữa stylesheet và source.
- Dependency candidates chưa đầy đủ; nhiều project có `code_index_dependencies = 0`.
- Parser chưa thống nhất alias, default export, named export, re-export và namespace binding.
- Parser không thể tự resolve semantic target chỉ bằng tên text.

## 2. Symbol table chưa đủ thông tin / Symbol table lacks binding context

`code_index_symbols` hiện lưu tên, kind, line range và summary, nhưng chưa đủ để phân giải symbol trong các trường hợp phức tạp:

- Chưa lưu module/namespace đầy đủ.
- Chưa lưu lexical scope hoặc parent symbol ổn định.
- Chưa lưu receiver/type của method.
- Chưa lưu import alias và binding source.
- Chưa phân biệt đầy đủ cùng tên ở các module khác nhau.
- Symbol key hiện chưa đủ làm semantic identity cho mọi ngôn ngữ.

Khi có nhiều symbol cùng tên, resolver phải đánh dấu broken thay vì chọn sai, nhưng điều này làm graph thiếu nhiều quan hệ.

## 3. Graph resolver còn heuristic / Resolver is still heuristic

Resolver hiện chủ yếu dựa trên:

```text
project_id + file path
project_id + symbol name
relative path candidates
extension candidates
```

Cách này chưa xử lý đầy đủ:

- Rust `use` alias, glob import, trait method, associated function.
- Rust module tree phức tạp và workspace crate.
- JavaScript/TypeScript path alias từ `tsconfig`, bundler alias và package export.
- Default import, named import, namespace import và re-export.
- PHP namespace/import alias và autoload mapping.
- Overload, method receiver và dynamic dispatch.
- Symbol cùng tên trong nhiều file.

Không được đánh dấu một target là đúng chỉ vì tên trùng; target phải được xác định bằng scope và binding.

## 4. Graph edge hiện còn broken nhiều / Many edges remain broken

Các edge chưa resolve vẫn được giữ với `is_broken = true`, đây là hành vi an toàn để không tạo quan hệ sai. Tuy nhiên tỷ lệ broken còn cao, đặc biệt ở calls và references.

Ví dụ sau lần rebuild project 10:

```text
imports:      277 total,  66 broken
calls:       4041 total, 4005 broken
references:  1099 total, 1099 broken
dependencies:    0 total
```

Các số liệu trên cho thấy graph hiện phù hợp để quan sát candidate và broken relation, chưa phù hợp để dùng làm dependency graph chính xác.

## 5. Reconciliation chưa phải graph build hoàn chỉnh / Reconciliation is not a full graph build

CLI rebuild hiện có thể chạy nhiều lượt để file projection tồn tại trước khi resolve. Tuy nhiên vẫn thiếu một graph reconciliation service độc lập có khả năng:

1. Đọc toàn bộ symbol table của project.
2. Đọc toàn bộ import/binding table.
3. Resolve edges theo scope và namespace.
4. Re-resolve edge khi target file thay đổi.
5. Cập nhật edge phụ thuộc target.
6. Ghi thống kê resolve/broken/ambiguous.
7. Chạy transaction theo batch ổn định.

Hiện việc resolve còn gắn chặt với lúc từng file được index, nên kết quả phụ thuộc thứ tự job và cần reconcile lại.

## 6. Re-index dependency chưa đầy đủ / Dependency invalidation is incomplete

Khi file A gọi hoặc import file B:

- Re-index A có thể cập nhật edge của A.
- Re-index B chưa luôn tìm và re-resolve toàn bộ edge đang trỏ tới B.
- Đổi tên hoặc xóa file chưa có dependency invalidation đầy đủ.
- Thay đổi export/symbol của target chưa tự cập nhật callers/references.
- Graph stale edge có thể tồn tại cho tới khi rebuild toàn project.

Cần reverse dependency index và queue reconcile cho các file phụ thuộc.

## 7. Graph repository còn thiếu contract rõ ràng / Repository contract is incomplete

Một số thao tác đã có trong `index_repository`, nhưng cần tách rõ:

```text
CodeIndexRepository
CodeGraphRepository
GraphResolutionService
GraphReconciliationService
```

Các vấn đề hiện tại:

- `replace_graph_edges` từng là boundary rỗng và cần tránh giữ API giả.
- File/symbol/edge replacement và graph reconciliation chưa có contract service độc lập.
- Delete file cần xóa đầy đủ edge nguồn và edge phụ thuộc.
- Cần đảm bảo mọi bảng graph đều bind `project_id`.
- Cần idempotent upsert hoặc delete/replace rõ ràng để tránh duplicate.

## 8. Graph API chưa đầy đủ / Graph API is incomplete

Hiện API graph chủ yếu trả danh sách import edge cơ bản và một số trường raw. Chưa có đầy đủ:

```http
GET /api/projects/{id}/index/symbols
GET /api/projects/{id}/graph/callers
GET /api/projects/{id}/graph/callees
GET /api/projects/{id}/graph/references
GET /api/projects/{id}/graph/dependencies
GET /api/projects/{id}/graph/tests
GET /api/projects/{id}/projection
```

API cần trả thêm:

- source file path.
- target file path.
- caller symbol.
- target symbol.
- relation kind.
- line/range.
- checksum evidence.
- `is_broken`.
- lý do ambiguous hoặc unresolved.

Graph API không được dùng edge broken để đưa ra quyết định mutation hoặc authorization.

## 9. Summary và source evidence / Summary and source evidence

Summary file/symbol đã được lấy từ documentation comment theo quy ước song ngữ, nhưng graph edge chưa có evidence đủ chi tiết:

- Chưa lưu source range đầy đủ cho mọi edge.
- Chưa lưu đoạn source đã xác nhận checksum cho edge.
- Chưa liên kết edge với revision cụ thể của target symbol.
- Projection có thể trở nên stale khi source target đổi.

Graph chỉ nên được dùng làm metadata truy vấn; source thật vẫn phải đọc qua FileService và kiểm tra checksum trước mutation.

## 10. Integration test còn thiếu / Missing integration coverage

Đã có test worker watcher và lifecycle cơ bản, nhưng Code Index/Graph vẫn thiếu test chuyên biệt cho:

- Resolve Rust module/import thật.
- Resolve JS/TS relative import.
- Resolve PHP namespace.
- Resolve caller và callee trong cùng file.
- Resolve symbol giữa hai file.
- Ambiguous symbol không được chọn sai.
- Delete/rename target làm edge stale chuyển broken.
- Re-index target tự cập nhật caller.
- Project A không thể resolve sang symbol của project B.
- Graph API trả đúng target path và symbol.
- Transaction rollback khi resolver/repository lỗi.

## 11. Phạm vi ngôn ngữ / Language coverage gap

Parser registry hiện hỗ trợ Rust, JavaScript, JSX, TypeScript, TSX, PHP và CSS ở mức khác nhau. Chất lượng graph không đồng đều:

- Rust có AST mạnh hơn nhưng binding resolution còn thiếu.
- Tree-sitter adapters hiện chủ yếu là generic declaration/candidate extraction.
- PHP và CSS chưa đạt mức graph semantic.
- Không nên coi mọi language parser đã đạt cùng một Definition of Done.

## 12. Tác động / Impact

Nếu sử dụng graph hiện tại cho:

- dependency analysis chính xác,
- tìm callers/callees,
- tự động sửa code,
- lập kế hoạch mutation,
- authorization hoặc safety decision,

thì có nguy cơ bỏ sót edge hoặc tạo kết luận thiếu chính xác. Graph hiện phù hợp cho indexing metadata, candidate discovery và audit broken relations; chưa phù hợp làm source of truth cho semantic code relationships.

## Hướng xử lý tiếp theo / Recommended next steps

1. Giữ Graph Edge Resolution ở trạng thái `in progress`.
2. Thiết kế symbol table có module, namespace, scope, receiver và binding.
3. Tách parser extraction khỏi graph resolution.
4. Tạo `GraphReconciliationService` chạy sau khi toàn bộ project index.
5. Implement resolver riêng cho Rust, JS/TS và PHP.
6. Thêm reverse dependency invalidation cho re-index.
7. Hoàn thiện Graph Repository transaction và delete/replace semantics.
8. Thêm Graph API sau khi target resolution có contract ổn định.
9. Viết integration tests theo từng ngôn ngữ trước khi đánh dấu completed.
10. Không dùng graph broken hoặc stale làm bằng chứng mutation/authorization.
