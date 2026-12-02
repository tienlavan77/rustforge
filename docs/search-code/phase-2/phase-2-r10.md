# R10 — Hướng dẫn đóng nghiệm thu Full Phase 2 Search

> Ngày: 2026-12-01
>
> Tài liệu đối chiếu: `docs/search-code/phase-2-r9-rp.md`, `docs/search-code/phase-2-r9.md`, `docs/search-code/plan-2.md`.
>
> Trạng thái đầu vào: **RUNTIME P0 PASS / RESOLVED IMPORT PASS / FULL PHASE 2 PARTIAL**.

## 1. Kết luận R9

R9 đã đóng được hai gate runtime quan trọng:

```text
CLI JSON process smoke: PASS
Cross-project candidate isolation: PASS
```

Các phần nền vẫn PASS:

```text
Phase 1 search
resolved imports
candidate evidence
publication/version guard
stale exact filtering
```

Nhưng R9 chưa đóng Full Phase 2 vì:

```text
Calls: PARTIAL
References: PARTIAL
Dependencies: PARTIAL
Tests relation: DEFERRED
Live watcher revision: DEFERRED
Multi-edge full fixture: còn recommended
```

Trạng thái chính xác:

```text
Runtime P0 gates: PASS
Resolved import graph search: PASS
Full Phase 2 acceptance: PARTIAL
```

## 2. Mục tiêu R10

R10 không cần viết lại search foundation, candidate evidence hoặc CLI smoke đã PASS. Mục tiêu là đóng relation-specific evidence:

```text
1. Calls production-path fixture riêng.
2. References production-path fixture riêng.
3. Dependencies production-path fixture riêng.
4. Multi-relation deterministic fixture đầy đủ.
5. Quyết định rõ Tests relation.
6. Thử live watcher revision hoặc ghi deferred có bằng chứng.
```

R10 không triển khai:

```text
HTTP search API
LLM query expansion
embedding/vector search
semantic graph JS/TS/JSX/TSX/PHP/CSS
```

## 3. Nguyên tắc nghiệm thu relation

Mỗi relation chỉ được đánh dấu `PASS` khi có đầy đủ:

```text
source fixture thật
parser/index production path
row graph thật
reconciliation/publication thật
SearchTool expansion thật
assertion target/status/reason
checksum/version evidence
project scope evidence
```

Không chấp nhận:

```text
- insert trực tiếp resolved row để giả lập production;
- dùng import fixture để đại diện cho calls/references/dependencies;
- resolve bằng global symbol name;
- ép unresolved thành resolved;
- lấy target_specifier làm current target khi graph chưa resolve;
- dùng một test tổng quát để tuyên bố mọi relation PASS.
```

## 4. P0 — Calls fixture riêng

### 4.1. Tạo fixture

Tạo Rust fixture có caller và target rõ ràng theo resolver hiện tại:

```rust
pub fn caller() {
    crate::functions::service::run();
}
```

Target:

```rust
pub fn run() {}
```

Fixture phải được index qua:

```text
ParserRegistry
replace_file
code_index_calls
GraphReconciliationService
published graph
CodeSearchTool
```

Không insert trực tiếp `resolution_status='resolved'`.

### 4.2. Kiểm tra database row

Assert row thật trong `code_index_calls`:

```text
project_id
source_file_id
caller_symbol_id
target_symbol_id
target_specifier
resolution_status
resolution_reason
resolution_method
confidence
source_sha256
target_sha256
index_version
```

### 4.3. Search assertion

```text
include_related = true
relation = calls
related relation = call
source file/symbol đúng
target symbol/file đúng
resolution_status đúng graph row
status = resolved chỉ khi evidence đủ
checksum/version đúng
```

Nếu resolver thật trả:

```text
unresolved + missing_type_evidence
```

thì capability phải ghi `PARTIAL` hoặc `DEFERRED`. Đây là evidence hợp lệ, không được sửa test để ép `resolved`.

## 5. P0 — References fixture riêng

### 5.1. Tạo fixture

Tạo reference target mà parser thực sự ghi vào `code_index_references`. Fixture phải có target evidence đủ để phân biệt:

```text
reference target đúng
reference target ambiguous
reference target unresolved
```

Không dựa vào tên symbol trùng toàn project.

### 5.2. Assertions

```text
relation = reference
source_file_id đúng
target_symbol_id đúng nếu resolved
target_symbol_key_snapshot đúng nếu có
resolution_status/reason đúng
source_sha256/target_sha256 đúng
index_version đúng
```

Nếu nhiều target match:

```text
status = ambiguous
reason = multiple_matching_targets
candidates giữ đầy đủ evidence
```

Không chọn candidate đầu tiên làm target exact.

## 6. P0 — Dependencies fixture riêng

### 6.1. Direction

Xác minh direction từ code/migration/repository:

```text
source_file_id -> target_file_id
```

### 6.2. Fixture

Tạo module/source dependency thật và chạy:

```text
parser
index repository
reconciliation
publication
search related expansion
```

### 6.3. Assertions

```text
relation = dependency
source path đúng
target path đúng khi resolved
target_file_id đúng
resolution_status đúng
target_specifier không bị dùng thay cho resolved target
target_sha256/index_version/graph_version đúng
```

Nếu imports và dependencies cùng target:

```text
trả hai relation riêng
không gộp mất relation kind
```

## 7. P0 — Multi-relation deterministic fixture

R9 mới đạt deterministic foundation. R10 cần fixture thật đầy đủ:

```text
source A --imports------> target B
source A --dependencies-> target B
source A --imports------> target C
```

Nếu schema cho phép, thêm duplicate edge/candidate để kiểm tra dedup.

### Quy tắc

Deduplicate theo:

```text
project_id
relation
source_id
target_id
```

Giữ riêng:

```text
imports + dependencies
```

Ordering:

```text
score DESC
path ASC
symbol_key ASC
relation ASC
edge_id ASC
```

### Assertions

```text
same_target_different_relations_are_preserved
duplicate_edges_are_deduplicated_or_explicitly_preserved_by_contract
repeated_search_has_same order
related_limit_is_stable
MariaDB insertion order does not affect output
```

Nếu `edge_id` là auto-increment và thay đổi giữa fixtures, không dùng nó làm semantic identity; chỉ dùng làm tie-breaker trong cùng snapshot.

## 8. P1 — Quyết định Tests relation

R10 phải chốt kết luận, không để `DEFERRED` không có lý do.

### Có thể triển khai khi đã xác minh

```text
test_file_id -> source_file_id
project_id
resolution/publication semantics
response direction
checksum/version fields
```

Khi đủ evidence:

```text
thêm fixture tests relation
thêm mapping RelatedResult
thêm default/opt-in policy rõ ràng
```

### Tiếp tục deferred nếu chưa đủ evidence

Report phải ghi chính xác:

```text
Tests relation: DEFERRED
Reason: schema direction hoặc resolution/publication semantics chưa được xác minh từ code/migration hiện tại.
```

Không suy đoán từ tên cột.

## 9. P1 — Live watcher revision

Nếu harness hỗ trợ worker live:

```text
1. Index source A và target B.
2. Publish graph revision N.
3. Search A -> related B current.
4. Sửa B hoặc relation A.
5. Watcher enqueue job.
6. Worker index revision N+1.
7. Reconciliation publish revision mới.
8. Search lại.
```

Assertions:

```text
checksum mới khác checksum cũ
index_version/graph_version thay đổi
edge cũ không còn current
edge mới có target/version/checksum mới
```

Nếu không có harness ổn định:

```text
repository/reconciliation stale mutation: PASS
live watcher revision: DEFERRED
```

Không gọi repository mutation là watcher integration.

## 10. Giữ nguyên các policy đã PASS

```text
resolved exact cần publication/version guard
stale exact bị loại
ambiguous không thành resolved
unresolved không thành resolved
candidate chỉ là evidence
mọi graph/candidate query bind project_id
search không enqueue/rebuild/mutate index
```

`include_non_resolved` chỉ mở debug evidence; không thay đổi status graph.

## 11. Acceptance matrix R10

| Capability | R9 | Điều kiện R10 |
|---|---|---|
| Phase 1 search | PASS | Không regression |
| Resolved imports | PASS | Fixture tiếp tục PASS |
| Publication/version guard | PASS | Mutation tests tiếp tục PASS |
| Candidate evidence | PASS | Candidate tests tiếp tục PASS |
| Cross-project candidate | PASS | Dedicated negative fixture giữ PASS |
| CLI JSON process smoke | PASS | Process test giữ PASS |
| Calls | PARTIAL | Fixture riêng + status/reason/evidence |
| References | PARTIAL | Fixture riêng + status/reason/evidence |
| Dependencies | PARTIAL | Fixture riêng + direction/evidence |
| Multi-relation deterministic | PASS nền | Fixture đầy đủ PASS |
| Tests relation | DEFERRED | Implement hoặc deferred reason rõ |
| Live watcher revision | DEFERRED | Live PASS hoặc deferred rõ |
| HTTP API | DEFERRED | Ngoài scope R10 |

## 12. Thứ tự triển khai R10

```text
1. Tạo calls production-path fixture và assertions.
2. Tạo references production-path fixture và assertions.
3. Tạo dependencies production-path fixture và assertions.
4. Tạo multi-relation deterministic fixture.
5. Chạy cross-project/candidate/CLI JSON regression.
6. Xác minh tests relation và chốt PASS hoặc DEFERRED có lý do.
7. Chạy live watcher revision nếu harness hỗ trợ.
8. Chạy cargo fmt/check/test toàn bộ.
9. Ghi docs/search-code/phase-2-r10-rp.md theo capability matrix.
```

## 13. Release rule R10

R10 chỉ được gọi là **Full Phase 2 CLI/tool acceptance** khi tối thiểu:

```text
resolved imports PASS
candidate evidence PASS
publication/version guard PASS
cross-project candidate isolation PASS
CLI JSON process smoke PASS
multi-relation deterministic fixture PASS
calls/references/dependencies được phân loại bằng fixture capability-specific
Tests relation có quyết định chính thức
Live watcher được đánh dấu PASS hoặc DEFERRED có evidence
```

Nếu calls/references/dependencies vẫn chưa có resolved evidence do resolver limitation:

```text
Resolved imports: PASS
Candidate evidence: PASS
Calls/references/dependencies: PARTIAL/DEFERRED có lý do
Full Phase 2: PARTIAL
```

Không dùng test suite tổng thể để che lấp capability-specific gaps.

## 14. Không triển khai trong R10

```text
HTTP search API
LLM query expansion
embedding/vector search
semantic graph JS/TS/JSX/TSX/PHP/CSS
tự resolve bằng global symbol name
tự tạo path/relation
index mutation từ search
```

## 15. Kết luận

R9 đã đóng được runtime CLI JSON và cross-project candidate isolation. R10 cần hoàn thiện phần còn thiếu của verified graph expansion bằng evidence riêng cho:

```text
calls
references
dependencies
multi-relation deterministic output
tests relation decision
live watcher classification
```

Nguyên tắc bắt buộc:

```text
Dùng code/index/database ForgeRust thật.
Relation phải đến từ graph row đã reconcile.
Candidate không phải resolved target.
Mỗi capability chỉ PASS khi có fixture và evidence tương ứng.
```
