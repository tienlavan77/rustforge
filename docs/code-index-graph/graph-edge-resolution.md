# Graph Edge Resolution Plan / Kế hoạch resolve Graph Edge

> Status: in progress / đang triển khai

## Mục tiêu / Objective

Resolve các quan hệ import, dependency, call và reference từ candidate do parser tạo ra thành file hoặc symbol cụ thể trong cùng project. Quan hệ không resolve được vẫn được lưu với `is_broken = true` để không làm mất evidence.

Resolve parser candidates for imports, dependencies, calls, and references to concrete files or symbols inside the same project. Unresolved relations remain stored with `is_broken = true` so evidence is preserved.

## Phạm vi / Scope

- Chỉ resolve trong `project_id` của worker hiện tại.
- Không đọc source trực tiếp; source phải đi qua FileService và checksum pipeline.
- Không suy diễn target khi thông tin không đủ.
- Không dùng graph để cấp quyền đọc, ghi hoặc sửa file.

## Dữ liệu hiện có / Existing data

Parser đã tạo `ParseResult` gồm:

```text
imports
calls
references
dependencies
tests
```

Mỗi edge có tên, target tùy chọn, line và kind. Repository hiện ghi được các bảng graph nhưng calls/references/dependencies chưa gắn target symbol/file chính xác.

## Thiết kế resolve / Resolution design

### 1. Chuẩn hóa path

Thêm module dùng chung:

```text
src/modules/code_index/graph_resolver.rs
```

Module chịu trách nhiệm:

- Chuẩn hóa separator `/`.
- Loại bỏ hậu tố extension phù hợp.
- Resolve `./`, `../` trong giới hạn project.
- Thử `index.*`, `mod.rs` và các biến thể extension.
- Từ chối absolute path và traversal.

### 2. Resolve import/dependency

Rust:

```text
crate::auth::service
crate::auth
super::service
self::module
```

JavaScript/TypeScript/JSX/TSX:

```text
./auth
../shared/logger
./components/Button
```

PHP:

```text
namespace App\\Auth
use App\\Auth\\Service
```

Thứ tự candidate:

```text
exact path
path + extension
path/index + extension
path/mod.rs
```

Chỉ chọn target khi có một kết quả duy nhất trong cùng project. Nếu không có kết quả hoặc có nhiều kết quả, lưu edge broken.

### 3. Resolve symbol

Tạo các khóa tra cứu theo project:

```text
project_id + symbol_key
project_id + file_id + name
project_id + name + kind
```

Ưu tiên:

1. Symbol key đầy đủ do parser cung cấp.
2. Target file đã resolve và tên symbol.
3. Candidate duy nhất trong file target.

Nếu có nhiều symbol trùng tên, không chọn ngẫu nhiên; giữ `target_symbol_id = NULL` và `is_broken = true`.

### 4. Resolve caller

Xác định symbol bao quanh `line` của call/reference bằng `start_line` và `end_line`. Nếu parser chưa cung cấp line range, caller để NULL và relation vẫn được lưu.

## Thay đổi database / Database changes

Kiểm tra và bổ sung index nếu cần:

```sql
code_index_files(project_id, path)
code_index_symbols(project_id, file_id, name)
code_index_symbols(project_id, symbol_key)
code_index_imports(project_id, source_file_id)
code_index_calls(project_id, source_file_id, caller_symbol_id)
code_index_references(project_id, source_file_id)
code_index_dependencies(project_id, source_file_id)
```

Không thêm bảng mới nếu schema hiện tại đủ lưu target file/symbol và trạng thái broken.

## Thay đổi code / Code changes

```text
src/modules/code_index/graph_resolver.rs       # thêm resolver dùng chung
src/modules/code_index/index_repository.rs     # ghi edge đã resolve trong transaction
src/modules/code_index/model.rs                # bổ sung target/caller metadata nếu cần
src/modules/code_index/parsers/rust.rs         # chuẩn hóa candidate Rust
src/modules/code_index/parsers/tree_sitter.rs  # chuẩn hóa candidate JS/TS/PHP
src/worker/index_worker.rs                     # truyền ParseResult vào graph transaction
src/modules/projects/index_handler.rs          # expose graph projection rõ trạng thái
```

Mọi file Rust được sửa phải giữ summary module song ngữ và documentation song ngữ cho từng function theo `.agents/coder/README.md`.

## Transaction và re-index / Transaction and re-index

Khi một file được re-index:

1. Xóa symbols và graph edges cũ của file trong project scope.
2. Ghi file projection và symbols mới.
3. Resolve imports/dependencies.
4. Resolve caller/target symbols.
5. Ghi calls/references/tests.
6. Commit một transaction duy nhất.

Nếu bất kỳ bước nào thất bại, rollback toàn bộ projection của file và ghi receipt failed.

## Xử lý thay đổi file / Change handling

- File create/modify: enqueue job, đọc checksum mới và replace projection.
- File delete: xóa file, symbols và edges phụ thuộc trong cùng project.
- File unchanged: bỏ qua re-index khi checksum không đổi.
- File excluded: không enqueue và không tạo graph edge mới.

## Thứ tự triển khai / Implementation order

1. Thêm model resolver và path candidate normalization.
2. Resolve import/dependency cho Rust.
3. Resolve import/dependency cho JS/TS/JSX/TSX/PHP.
4. Resolve symbol và caller từ line range.
5. Hoàn thiện transaction trong `index_repository`.
6. Cập nhật graph API projection.
7. Chạy rebuild project 10 và đo broken-edge rate.
8. Thêm unit tests cho từng resolver rule.
9. Thêm integration tests watcher re-index.
10. Cập nhật tài liệu và receipt metrics.

## Kiểm thử / Testing

```text
tests/graph_edge_resolution.rs
tests/code_index_reindex.rs
tests/worker_watcher.rs
tests/projects_worker_api.rs
```

Bắt buộc kiểm tra:

- Rust `crate`, `super`, `self`, `mod.rs`.
- Relative import JS/TS và `index.*`.
- PHP namespace/use.
- Symbol trùng tên không resolve sai.
- Cross-project target luôn bị từ chối.
- Broken edge vẫn được lưu.
- Re-index không nhân bản edge.
- Delete file xóa edge phụ thuộc.
- Checksum không đổi không tạo revision mới.

## Tiến độ hiện tại / Current progress

Đã triển khai:

- Resolver candidate path có project scope và biến thể extension.
- Resolve import tới `target_file_id` khi target duy nhất đã được index.
- Resolve symbol duy nhất theo project scope.
- Resolve `caller_symbol_id` theo line range khi parser cung cấp line.
- Xóa projection graph cũ trước khi re-index file.
- Graph API trả import, dependency, call và reference cùng target IDs và `is_broken`.
- Lỗi Code Index được ánh xạ về `AppError` tại HTTP boundary.
- Rust và Tree-sitter parser đã bổ sung line position cho call/reference candidates.
- Rebuild CLI chạy hai lượt: index projection trước, rồi reconcile graph sau khi toàn bộ file đã tồn tại.
- Rust parser chỉ phát hiện path reference đủ điều kiện (qualified path), không còn coi mọi `Expr::Path` là edge.
- Tree-sitter loại declaration/import identifier khỏi reference candidates.

Kết quả rebuild project 10 hiện tại:

```text
imports:      277 total,  66 broken
calls:       4041 total, 4005 broken
references:  1099 total, 1099 broken
dependencies:    0 total
```

Các số liệu này cho thấy parser vẫn cần bổ sung line range, dependency candidates và target context theo ngôn ngữ trước khi có thể xác nhận hoàn thành.

## Tiêu chí hoàn thành / Definition of done

- Import/dependency resolve được target file duy nhất trong cùng project.
- Calls/references resolve được caller và target symbol khi parser cung cấp đủ dữ liệu.
- Quan hệ mơ hồ hoặc thiếu target giữ `is_broken = true`.
- Re-index transaction không để graph stale hoặc duplicate.
- Worker không vượt project scope.
- API graph trả được target file, target symbol và trạng thái broken.
- Unit và integration tests cho resolver, watcher và API đều pass.
