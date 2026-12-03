# Giai đoạn 4 — Revision 12
## Hướng dẫn code sau báo cáo Revision 11

> Ngày: 2026-12-02
>
> Phạm vi: triển khai **Tests Relation Semantics** trên Code Index/Code Graph thật của ForgeRust.
>
> MCP không thuộc revision này. Không tạo `src/mcp`, không thêm MCP dependency và không sửa MCP plan.

## 1. Mục tiêu code R12

R11 đã xác nhận Workstream A modify/delete đã PASS, nhưng tests relation vẫn `DEFERRED` vì thiếu publication/version/checksum semantics và `RelatedResult` mapping.

R12 phải chuyển capability này từ schema audit sang implementation có evidence thật:

```text
code_index_tests row
  -> authoritative test_file -> source_file direction
  -> project-scoped relation
  -> current/version/checksum evidence
  -> graph/search repository mapping
  -> CLI/HTTP related response
  -> stale/delete filtering
  -> integration tests
```

Không được chỉ thêm `tests` vào allowlist hoặc query FK rồi gọi là PASS.

## 2. Audit code trước khi sửa

Đọc migration/model/query hiện có để chốt tên cột và không tự suy ra schema:

```text
migrations/*code_index*
src/modules/code_index/model.rs
src/modules/code_index/search_repository.rs
src/modules/code_index/graph_reconciliation.rs
src/modules/tools/code_search.rs
tests/search_code.rs
tests/search_api.rs
docs/search-code/giai-doan-4/tests-relation-schema-audit.md
```

Xác minh lại các contract đã biết:

```text
test_file_id -> code_index_files.id
source_file_id -> code_index_files.id
project_id scope
```

Sau đó xác định chính xác:

```text
relation direction trong response: test -> source hay source -> test
current publication guard dùng field nào
index_version/graph_version lấy từ đâu
checksum snapshot lấy từ file nào
stale/delete được biểu diễn bằng hard-delete, status hay publication guard
```

Nếu bảng `code_index_tests` không thể mang đủ evidence, không sửa query để che thiếu sót. Tạo migration/model contract tối thiểu trước.

## 3. Thiết kế contract bắt buộc

### 3.1. Relation direction

Dùng direction đã được migration và `resolve_test_source` xác minh:

```text
source test file: code_index_tests.test_file_id
target source file: code_index_tests.source_file_id
```

Khi search một source symbol/file với `relation=tests`, response phải trả test file liên quan. Nếu search một test file, chỉ trả source nếu contract hiện tại cho phép reverse direction; không tự mở reverse direction.

### 3.2. Evidence/version

Related result phải có evidence tương đương các relation hiện có:

```text
project_id
edge_id hoặc stable relation identity
relation = tests
resolution_status
resolution_reason nếu có
source/target path snapshot
source/target symbol key snapshot nếu có
source_sha256/target_sha256 hoặc checksum từ current file rows
index_version
graph_version/graph_index_version
resolver_version nếu relation đi qua resolver
```

Tên field phải dùng model/schema thật. Không tạo field giả chỉ để làm test pass.

### 3.3. Current/stale policy

Exact related search chỉ được trả relation khi:

```text
hai file cùng project
hai file còn current
checksum snapshot khớp current file rows
index/publication version còn hợp lệ
relation row không bị stale/deleted
```

Nếu schema hiện tại không đủ để kiểm tra một điều kiện, phải bổ sung schema/migration hoặc giữ capability `DEFERRED`; không bỏ guard.

## 4. Migration/model implementation

Chỉ thêm migration nếu audit xác nhận `code_index_tests` thiếu dữ liệu cần thiết.

Migration đề xuất phải có rollback-safe contract cho các field cần thiết, ví dụ theo convention thật của repository:

```text
resolution_status
resolution_reason
source_sha256_snapshot
test_sha256_snapshot
index_version
published_graph_version hoặc equivalent current marker
```

Không tự copy chính xác tên cột trên nếu migration hiện tại dùng tên khác; lấy tên từ các bảng `code_index_imports`, `code_index_calls`, `code_index_references` đang có.

Cập nhật đồng bộ:

```text
migration
Rust model/row struct
insert/upsert trong index/reconciliation path
delete/stale transition
repository query
response mapping
```

Nếu cần backfill row cũ:

```text
backfill chỉ trong project scope
không đánh dấu resolved khi thiếu evidence
row thiếu checksum/version phải là unresolved/stale/deferred theo contract
```

## 5. Graph reconciliation implementation

Trong `src/modules/code_index/graph_reconciliation.rs`:

1. Reconcile test relation từ row/file evidence thật.
2. Bind mọi query bằng `project_id`.
3. Không resolve bằng filename/symbol name đơn thuần.
4. Ghi `resolution_status` và `resolution_reason` đúng evidence.
5. Snapshot checksum/path/version tại publication.
6. Khi test file hoặc source file bị modify/delete:

```text
old relation không còn current
new relation chỉ publish sau khi checksum/index evidence mới hợp lệ
```

7. Không chọn “candidate đầu tiên” nếu có nhiều source target.
8. Giữ resolver/publication version nhất quán với imports/calls/references/dependencies.

## 6. SearchRepository và domain mapping

Trong `src/modules/code_index/search_repository.rs`:

- Thêm `tests` vào relation allowlist chỉ sau khi schema/evidence contract hoàn tất.
- Tạo query relation riêng hoặc mở rộng query hiện có nhưng vẫn dùng cùng publication guard.
- Query phải project-scoped ở cả seed và related expansion.
- Mapping phải tạo `RelatedResult` từ row thật.
- Không trả candidate/stale row như `resolved/current`.
- Giữ deterministic ordering:

```text
path
symbol_key
relation
edge_id/stable identity
```

Trong `src/modules/tools/code_search.rs`:

```text
relation=tests
  -> SearchRepository
  -> validated RelatedResult
  -> SearchResponse hiện có
```

Không tạo ranking hoặc SQL riêng trong CLI/HTTP.

## 7. CLI/HTTP contract

Giữ parity với domain search hiện tại:

```text
CLI --include-related --relation tests
HTTP include_related=true&relation=tests
```

Cả hai phải trả cùng:

```text
path
symbol_key
relation
resolution_status/reason
checksum
index_version
graph_version
```

Nếu tests relation chưa đủ semantics cho default exact result, chỉ expose sau permission/feature policy rõ ràng; không mở `include_non_resolved` mặc định.

Không để `project_id` trong query input override project scope từ route/auth context.

## 8. Fixture và integration tests

Mở rộng `tests/search_code.rs` bằng fixture database thật:

```text
project A:
  src/auth/handler.rs
  tests/auth_handler_test.rs

project B:
  src/auth/handler.rs
  tests/auth_handler_test.rs
```

Tạo `code_index_tests` rows qua production insert/reconciliation path nếu có thể; không insert mock resolved row nếu production path có thể tạo evidence.

Bắt buộc có các test:

```text
tests_relation_returns_authoritative_direction
tests_relation_is_project_scoped
tests_relation_requires_current_publication
tests_relation_rejects_stale_checksum
tests_relation_disappears_after_test_delete
tests_relation_disappears_after_source_delete
cli_and_http_tests_relation_have_domain_parity
related_tests_order_is_deterministic
```

Mỗi test phải assert database/search evidence thật:

```text
project_id
relation direction
checksum
index/graph version
resolution_status
stale/delete behavior
```

Không dùng cùng path/name ở hai project để suy ra relation; phải assert isolation bằng project scope và row thật.

## 9. Acceptance gates

### PASS chỉ khi

```text
schema contract rõ
migration/model/repository đồng bộ
real code_index_tests rows
project isolation PASS
current publication/version guard PASS
checksum/stale/delete behavior PASS
RelatedResult mapping PASS
CLI/HTTP parity PASS
local full regression PASS
remote CI đúng commit PASS
```

### DEFERRED hợp lệ nếu

```text
schema không đủ publication/checksum semantics
không tạo được authoritative row qua production path
response direction chưa được product chốt
```

Trong trường hợp đó phải ghi field/stage thiếu và plan migration cụ thể; không claim PASS.

### BLOCKED

```text
FK tồn tại nhưng relation được trả resolved không có publication evidence
cross-project test relation leak
stale/deleted test vẫn trả current
CLI/HTTP khác domain result
relation được resolve bằng tên file/symbol בלבד
MCP bị trộn vào R12
secret xuất hiện trong test diagnostic
```

## 10. Validation bắt buộc

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test search_code -- --nocapture
cargo test --test search_api -- --nocapture
cargo test --test worker_watcher -- --nocapture
cargo test --all-targets --no-fail-fast
./scripts/validate-search-phase3.sh
```

Nếu có migration test isolated:

```text
ghi rõ R6_ISOLATED_DATABASE_URL requirement
ignored không được gọi là migration PASS
```

Sau code commit:

```text
push branch riêng
xác nhận remote run có headSha đúng commit R12
kiểm tra MariaDB readiness
kiểm tra migration/search/API tests
ghi run ID/URL/job/conclusion
```

## 11. Deliverables

```text
docs/search-code/giai-doan-4/revision-12.md
[optional] migrations/<timestamp>_tests_relation_semantics.sql
[optional] src/modules/code_index model/repository changes
tests/search_code.rs
tests/search_api.rs
docs/search-code/giai-doan-4/revision-12-rp.md
```

Không tạo hoặc sửa:

```text
src/mcp/*
MCP dependency
MCP test/acceptance
```

## 12. Thứ tự triển khai

```text
1. Audit migration/model/repository và chốt tên field thật.
2. Chốt direction test_file -> source_file.
3. Xác định publication/checksum gap.
4. Viết migration/model contract nếu schema thiếu.
5. Cập nhật insert/upsert/reconcile/delete transitions.
6. Cập nhật SearchRepository/RelatedResult với project/current guards.
7. Thêm fixture rows qua production path.
8. Thêm tests relation, stale/delete, isolation và parity.
9. Chạy targeted + full local validation.
10. Commit riêng, không trộn MCP.
11. Push và xác nhận remote CI đúng SHA.
12. Viết revision-12-rp.md bằng evidence thật.
```

## 13. Kết luận

R12 không lặp lại closure documentation. R12 là hướng dẫn code cụ thể để xử lý gap còn lại là **Tests Relation Semantics**:

```text
schema
-> publication/version/checksum
-> reconciliation
-> SearchRepository
-> RelatedResult
-> CLI/HTTP parity
-> stale/delete/isolation tests
```

MCP hoàn toàn ngoài phạm vi R12 theo kế hoạch riêng của người dùng.
