# R4 — Hướng dẫn hoàn thiện nghiệm thu Search Phase 2

> Ngày: 2026-12-01
>
> Tài liệu đối chiếu: `docs/search-code/phase-2-r3-rp.md`, `docs/search-code/phase-2-r3.md`, `docs/search-code/plan-2.md`.
>
> Kết luận hiện tại: **RESOLVED IMPORT FOUNDATION PASS / FULL PHASE 2 ACCEPTANCE PARTIAL**

## 1. Trạng thái sau R3

R3 đã chứng minh được phần quan trọng nhất của graph expansion:

```text
source fixture
  -> parser registry
  -> transactional index repository
  -> graph reconciliation
  -> published graph row
  -> SearchTool
  -> related target thật
```

Test đã PASS:

```text
include_related=false -> related rỗng
include_related=true + relation=imports -> target thật
related status = resolved
project scope = PASS
```

Do đó có thể đánh dấu:

```text
Phase 2 verified import expansion: PASS
Phase 2 full relation acceptance: PARTIAL
Production related-file search: PASS có giới hạn cho resolved imports
```

Không được mở rộng kết luận `imports PASS` thành `calls/references/tests mọi trường hợp PASS` khi chưa có fixture tương ứng.

## 2. Các phần còn thiếu theo mức ưu tiên

### P0 — cần hoàn thành trước full Phase 2 acceptance

```text
1. Candidate debug expansion.
2. Stale related watcher revision fixture.
3. Deterministic deduplication/ranking fixture.
4. Xác nhận publication/version guard cho related query.
```

### P1 — hoàn thiện coverage relation

```text
5. Calls exact fixture.
6. References exact fixture.
7. Dependencies fixture.
8. Tests relation fixture hoặc ghi rõ deferred vì semantics khác.
9. CLI JSON runtime smoke test.
```

### Deferred

```text
10. HTTP search API.
11. JavaScript/TypeScript/JSX/TSX/PHP/CSS semantic relation.
12. Embedding/LLM expansion.
```

## 3. P0.1 — Candidate debug expansion

### Mục tiêu

Khi graph edge có nhiều candidate, search không được chọn candidate đầu tiên thành resolved. Tool phải giữ evidence ambiguous.

### Dữ liệu thật cần dùng

```text
code_index_edge_candidates
resolution_status = ambiguous
resolution_reason = multiple_matching_targets
target_path_snapshot
target_symbol_key_snapshot
target_sha256_snapshot
candidate_rank
```

### Contract đề xuất

Bổ sung vào `RelatedResult`:

```rust
pub candidates: Vec<RelatedCandidate>
```

```rust
pub struct RelatedCandidate {
    pub path: Option<String>,
    pub symbol_key: Option<String>,
    pub sha256: Option<String>,
    pub reason: Option<String>,
    pub rank: Option<u32>,
}
```

Hoặc nếu chưa muốn đổi response public, candidate detail có thể là một field debug riêng. Nhưng phải giữ nguyên:

```text
resolution_status = ambiguous
```

### CLI behavior

```bash
forgerust project search \
  --project-id 10 \
  --query "register" \
  --include-related \
  --include-non-resolved \
  --json
```

Expected:

```text
related[].resolution_status = ambiguous
related[].resolution_reason = multiple_matching_targets
related[].candidates có nhiều candidate
không có candidate nào bị trình bày là resolved target
```

### Test bắt buộc

```text
ambiguous_edge_preserves_all_candidates
ambiguous_edge_never_becomes_resolved
candidate_order_is_deterministic
candidate_rows_remain_project_scoped
```

Nếu không expose candidates trong R4, phải ghi rõ `candidate detail = deferred`, nhưng vẫn phải test status/reason.

## 4. P0.2 — Stale related watcher revision

### Mục tiêu

Chứng minh source change làm graph relation cũ stale hoặc được thay thế bằng publication mới.

### Flow production-path

```text
1. Tạo source A import/call target B.
2. Watcher hoặc rebuild enqueue source files.
3. Worker parse/index A và B.
4. Graph reconciliation publish revision N.
5. Search A với include_related -> B resolved/current.
6. Sửa B hoặc thay relation trong A.
7. Watcher enqueue job mới.
8. Worker index revision N+1.
9. Reconciliation publish graph revision mới.
10. Search không trả edge cũ như current.
```

### Assertions

```text
source checksum thay đổi
index_version tăng hoặc publication revision thay đổi
old target_sha256 không được đánh dấu current
old edge bị stale hoặc bị thay thế
new resolved edge có checksum/version mới
project scope vẫn giữ nguyên
```

Không được chỉ update row thủ công để gọi là watcher test. Nếu môi trường test không chạy notify worker, phải ghi đó là repository mutation test, không gọi là watcher integration.

## 5. P0.3 — Deterministic deduplication/ranking

### Mục tiêu

Một target có thể được nối bởi nhiều edge; related output phải ổn định và không làm mất relation evidence.

### Quy tắc

Deduplicate theo:

```text
project_id
relation
source_id
target_id
```

Giữ các relation khác nhau riêng biệt:

```text
imports + dependencies tới cùng target
```

không được gộp thành một relation không rõ loại.

### Ranking

```text
resolved edge                 +100
confidence high                +20
relation filter exact          +15
multiple valid edges            +10
```

Tie-breaker:

```text
score giảm dần
path tăng dần
symbol_key tăng dần
relation tăng dần
```

### Test bắt buộc

```text
related_results_are_deterministic
same_target_dedup_keeps_relation_evidence
related_limit_is_stable
maria_db_row_order_does_not_change_output
```

## 6. P0.4 — Publication/version guard

R3 đã chứng minh resolved import row, nhưng cần test rõ graph query không đọc publication cũ.

Các điều kiện exact related tối thiểu:

```text
project_id đúng
resolution_status = resolved
is_broken = false
metadata.status = ready
edge.index_version = metadata.index_version
metadata.graph_index_version = metadata.index_version
resolver_version khớp publication resolver version
```

Mutation cases:

```text
metadata.status = stale -> loại khỏi exact related
edge index_version cũ -> loại khỏi exact related
is_broken = true -> loại khỏi exact related
resolver version khác -> stale/unsupported/debug, không current
```

Nếu repository hiện chưa filter đủ các field này, phải sửa trước khi đánh dấu P0 PASS. Không chỉ dựa vào `resolution_status='resolved'`.

## 7. P1 — Relation coverage

### 7.1. Calls

Tạo fixture có call target rõ ràng, không yêu cầu global name guessing:

```rust
crate::functions::service::run()
```

hoặc receiver có type evidence được parser lưu.

Expected:

```text
relation = call
resolution_status = resolved
source/target symbol đúng row database
```

Nếu resolver trả `ambiguous` do thiếu receiver type evidence, đó là kết quả hợp lệ và phải test đúng status, không ép thành resolved.

### 7.2. References

Tạo reference có target symbol rõ ràng. Kiểm tra:

```text
relation = reference
resolution_status đúng row graph
source/target checksum/version
```

### 7.3. Dependencies

Kiểm tra hướng:

```text
source_file_id -> target_file_id
```

Không nhầm `target_specifier` với resolved target path. Chỉ trả target file khi graph row đã resolve.

### 7.4. Tests

Bảng test có semantics riêng:

```text
test_file_id
source_file_id
```

Trước khi đưa vào default expansion, phải xác minh repository mapping và response direction. Nếu chưa đủ evidence, để `tests relation = deferred` thay vì suy đoán.

## 8. CLI và JSON

CLI `--help` PASS chưa đủ để chứng minh runtime output.

Cần smoke test command thật:

```bash
forgerust project search \
  --project-id <id> \
  --query "..." \
  --include-related \
  --relation imports \
  --related-limit 10 \
  --json
```

Assertions:

```text
stdout parse được JSON
related là array
related[].relation tồn tại
related[].resolution_status tồn tại
checksum/version tồn tại
không có log text trộn stdout
```

Nếu tracing log được phép xuất stderr, test phải parse đúng stdout riêng.

## 9. Cross-project và security gates

Mọi graph query phải bind:

```sql
WHERE project_id = ?
```

Test bắt buộc:

```text
project A và B có cùng path/symbol
search A không trả target/edge của B
candidate debug cũng không leak B
snapshot path không override project scope
```

Search chỉ đọc:

```text
không enqueue job
không rebuild index
không update graph
không mutate candidate
```

## 10. Thứ tự triển khai R4

```text
1. Kiểm tra SearchRepository::fetch_related() đã filter đủ publication/version guards.
2. Chốt RelatedResult và RelatedCandidate contract.
3. Implement candidate debug query/response hoặc ghi deferred rõ ràng.
4. Thêm ambiguous candidate integration fixture.
5. Thêm stale revision fixture qua watcher/worker nếu test harness hỗ trợ.
6. Thêm deterministic dedup/ranking fixture.
7. Thêm publication guard mutation tests.
8. Thêm calls/references/dependencies coverage.
9. Thêm CLI JSON runtime smoke test.
10. Chạy toàn bộ test suite.
11. Ghi `phase-2-r4-rp.md` với evidence thực tế.
```

Không triển khai HTTP, LLM hoặc embedding trong R4.

## 11. Acceptance checklist R4

### Đã có evidence từ R3

```text
[x] resolved import production-path fixture
[x] parser/index/reconciliation/SearchTool flow
[x] include_related false/true behavior
[x] relation/status/evidence fields
[x] project-scoped graph query
[x] CLI Phase 2 options
[x] Phase 1 regression pass
```

### Cần hoàn tất

```text
[ ] candidate debug hoặc deferred scope rõ ràng
[ ] ambiguous candidate status/reason test
[ ] stale watcher revision test
[ ] deterministic dedup/ranking test
[ ] publication/version guard mutation test
[ ] calls exact fixture
[ ] references fixture
[ ] dependencies fixture
[ ] tests relation decision
[ ] CLI JSON runtime smoke
[ ] cross-project candidate debug negative test
```

## 12. Release decision

Sau R3 chưa được gọi là full Phase 2 production release.

R4 chỉ được đánh dấu PASS khi tối thiểu đạt:

```text
resolved import fixture PASS
publication/version guard PASS
ambiguous/unresolved/stale policy PASS
cross-project graph scope PASS
deterministic output PASS
CLI JSON runtime PASS
```

Calls/references/dependencies/tests có thể được ghi theo từng capability:

```text
PASS
PARTIAL
DEFERRED
```

Không dùng một relation PASS để tuyên bố toàn bộ graph relation PASS.

## 13. Kết luận

R3 đã đưa Phase 2 từ `code implemented` lên `resolved import production-path verified`. R4 cần hoàn thiện evidence còn thiếu, đặc biệt:

```text
candidate/stale behavior
publication/version guard
deterministic related output
relation coverage
CLI runtime JSON
```

Nguyên tắc không đổi:

```text
Dùng code/index/database ForgeRust thật.
Không suy ra relation.
Không biến ambiguous/unresolved/stale thành resolved.
Không mở LLM hoặc semantic cross-language trước khi graph evidence đủ.
```
