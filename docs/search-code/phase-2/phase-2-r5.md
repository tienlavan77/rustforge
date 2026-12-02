# R5 — Hướng dẫn hoàn thiện nghiệm thu Search Phase 2

> Ngày: 2026-12-01
>
> Tài liệu đối chiếu: `docs/search-code/phase-2-r4-rp.md`, `docs/search-code/phase-2-r4.md`, `docs/search-code/plan-2.md`.
>
> Kết luận hiện tại: **RESOLVED IMPORT + PUBLICATION GUARD PASS / FULL PHASE 2 ACCEPTANCE PARTIAL**

## 1. Trạng thái sau R4

R4 đã hoàn thành các phần nền tảng quan trọng:

```text
resolved import production-path: PASS
publication/version guard: PASS
stale exact filtering: PASS
deterministic related output: PASS ở mức nền
Phase 1 regression: PASS
```

Related exact hiện chỉ được trả khi đáp ứng các điều kiện đã kiểm chứng:

```text
resolution_status = resolved
is_broken = false
metadata.status = ready
metadata.graph_index_version = metadata.index_version
edge.index_version = metadata.index_version
resolver version phù hợp
```

Tuy nhiên, chưa được gọi là full Phase 2 acceptance vì các relation khác và các debug/e2e gate vẫn thiếu.

## 2. Phân loại phạm vi R5

### Bắt buộc để hoàn thiện Phase 2 CLI/tool acceptance

```text
1. Quyết định và triển khai candidate debug contract.
2. Thêm calls/references/dependencies fixture theo từng relation.
3. Thêm CLI JSON runtime integration test.
4. Thêm cross-project negative test cho related và candidate evidence.
5. Xác nhận deterministic dedup/ranking bằng nhiều edge thật.
```

### Có thể tách thành Phase 2.1

```text
6. Live watcher + worker revision test nếu test harness không ổn định.
7. Tests relation sau khi xác minh schema semantics.
8. HTTP search API.
```

Không dùng việc deferred các mục trên để tuyên bố sai rằng toàn bộ graph relation đã PASS.

## 3. Candidate debug contract

### 3.1. Quyết định bắt buộc

R5 phải chọn một trong hai hướng rõ ràng:

```text
A. Expose candidates trong RelatedResult.
B. Không expose candidate list ở Phase 2, nhưng giữ status/reason và ghi candidate detail là Phase 2.1.
```

Khuyến nghị chọn A vì ForgeRust đã lưu candidate evidence trong:

```text
code_index_edge_candidates
```

### 3.2. Model đề xuất

```rust
pub struct RelatedCandidate {
    pub path: Option<String>,
    pub symbol_key: Option<String>,
    pub sha256: Option<String>,
    pub reason: Option<String>,
    pub rank: Option<u32>,
}
```

Mở rộng:

```rust
pub struct RelatedResult {
    pub candidates: Vec<RelatedCandidate>,
    // các field relation/evidence hiện có
}
```

JSON mặc định nên trả:

```json
"candidates": []
```

Với ambiguous debug result:

```json
{
  "resolution_status": "ambiguous",
  "resolution_reason": "multiple_matching_targets",
  "candidates": [
    {
      "path": "src/a.rs",
      "symbol_key": "src/a.rs::Thing::run",
      "sha256": "...",
      "reason": "multiple_matching_targets",
      "rank": 1
    }
  ]
}
```

Không được đặt candidate đầu tiên vào `target_path` và gọi nó là resolved.

### 3.3. Candidate query rules

Candidate query phải bind:

```text
project_id
edge_type
edge_id
```

Candidate ordering phải deterministic:

```text
candidate_rank tăng dần
path tăng dần
symbol_key tăng dần
```

Candidate snapshot không được vượt project scope, kể cả khi target path/symbol giống project khác.

### 3.4. Test bắt buộc

```text
ambiguous_edge_returns_reason
ambiguous_edge_returns_all_scoped_candidates
ambiguous_edge_never_becomes_resolved
candidate_order_is_deterministic
candidate_debug_does_not_leak_other_project
```

## 4. Relation coverage

R5 không được gom mọi relation vào một test chung. Mỗi relation phải có fixture và kết luận riêng.

### 4.1. Calls

Fixture phải tạo call target có evidence rõ ràng theo resolver hiện tại:

```rust
crate::functions::service::run()
```

hoặc một receiver có type evidence được parser/index lưu thật.

Assertions:

```text
relation = call
source_file_id đúng
caller_symbol_id đúng nếu có
resolution_status đúng row graph
resolved target_symbol_id đúng
source/target checksum có evidence
```

Nếu resolver không đủ evidence và trả:

```text
unresolved / missing_type_evidence
```

thì đó là behavior hợp lệ cần ghi nhận, không được sửa test để ép `resolved`.

### 4.2. References

Fixture phải có reference với target xác định được từ code/index thật.

Assertions:

```text
relation = reference
resolution_status phản ánh database row
không resolve bằng global symbol name đơn thuần
target_symbol_key_snapshot đúng nếu có
```

### 4.3. Dependencies

Fixture phải kiểm tra hướng:

```text
source_file_id -> target_file_id
```

Không được coi `target_specifier` tự thân là resolved path. Chỉ trả exact related khi target file đã được graph reconciliation resolve và publication guard pass.

### 4.4. Tests relation

Bảng tests có semantics riêng:

```text
test_file_id
source_file_id
test_name
```

Trước khi đưa vào default expansion:

```text
xác minh direction
xác minh source/target checksum/version
xác minh related response mapping
```

Nếu chưa đủ evidence, ghi:

```text
tests relation: DEFERRED
```

Không suy đoán direction từ tên cột.

## 5. CLI JSON runtime test

`--help` chỉ chứng minh Clap nhận option. R5 phải chạy command thật với database fixture.

Ví dụ:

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
stdout parse được JSON;
results là array;
related là array;
related[].relation tồn tại;
related[].resolution_status tồn tại;
related[].resolution_reason tồn tại hoặc null;
checksum/index_version/graph_version tồn tại theo contract;
stdout không chứa text formatter hoặc tracing log;
exit code = 0.
```

Nếu log được ghi ra stderr, test phải tách stdout và stderr, không dùng toàn bộ process output để parse JSON.

Test thêm:

```text
--include-related=false -> related=[]
--related-limit=1 -> tối đa 1 related theo đúng policy
--relation imports -> không trả call/dependency
--include-non-resolved -> debug status được giữ nguyên
```

## 6. Cross-project isolation

R5 phải có negative test cho cả exact và debug evidence:

```text
project A có source/edge tới target A
project B có cùng path/symbol và edge tương tự
search project A
```

Expected:

```text
không có target file của project B
không có candidate của project B
không có snapshot path của project B
không có checksum của project B
```

Mọi query liên quan phải bind project scope:

```sql
WHERE project_id = ?
```

Không dùng path hoặc symbol key làm boundary thay cho `project_id`.

## 7. Deterministic deduplication/ranking

R4 đã có deterministic output ở mức nền. R5 cần chứng minh bằng fixture nhiều edge thật.

### Quy tắc

Deduplicate theo:

```text
project_id
relation
source_id
target_id
```

Giữ relation khác nhau riêng biệt:

```text
imports + dependencies tới cùng target
```

không được gộp mất loại relation.

### Tie-breaker

```text
related score giảm dần
path tăng dần
symbol_key tăng dần
relation tăng dần
```

### Tests

```text
same_target_different_relations_are_preserved
duplicate_edge_rows_are_deterministic
related_limit_is_stable
maria_db_row_order_does_not_change_output
```

Không phụ thuộc vào thứ tự tự nhiên của SQL query nếu query không có `ORDER BY` đầy đủ.

## 8. Live watcher revision test

R4 còn thiếu fixture watcher/worker live. R5 cần phân loại đúng kết quả:

### Nếu harness hỗ trợ worker live

Chạy flow:

```text
1. Index source A và target B.
2. Publish graph revision N.
3. Search A -> B current.
4. Sửa B hoặc sửa relation trong A.
5. Watcher enqueue job.
6. Worker index revision N+1.
7. Reconciliation publish revision mới.
8. Search lại.
```

Assertions:

```text
checksum mới khác checksum cũ;
index/graph publication version thay đổi;
edge cũ không còn current;
edge mới có status/version/checksum đúng;
```

### Nếu harness không hỗ trợ ổn định

Có thể dùng repository/reconciliation mutation test, nhưng report phải ghi chính xác:

```text
repository revision test: PASS
live watcher integration: DEFERRED
```

Không gọi mutation test là watcher integration.

## 9. Publication guard regression

Giữ các mutation test R4 và mở rộng:

```text
metadata.status = stale -> không exact related
metadata.graph_index_version != metadata.index_version -> không exact related
edge.index_version cũ -> không exact related
edge.is_broken = true -> không exact related
resolver_version không khớp -> không current exact
```

`include_non_resolved` có thể trả debug row, nhưng status/reason phải được giữ nguyên:

```text
stale != resolved
ambiguous != resolved
unresolved != resolved
unsupported != resolved
```

## 10. Acceptance matrix R5

| Capability | Trạng thái hiện tại | Điều kiện PASS R5 |
|---|---|---|
| Phase 1 keyword search | PASS | Không regression |
| Resolved imports | PASS | Giữ production fixture |
| Publication guard | PASS | Giữ mutation tests |
| Deterministic related output | PASS nền | Multi-edge fixture PASS |
| Candidate debug | PENDING | Contract + scoped candidate test |
| Calls | Chưa đủ fixture | Fixture/result đúng hoặc deferred rõ |
| References | Chưa đủ fixture | Fixture/result đúng hoặc deferred rõ |
| Dependencies | Chưa đủ fixture | Fixture/result đúng hoặc deferred rõ |
| Tests relation | Deferred/unknown | Schema semantics được xác minh |
| CLI JSON runtime | PENDING | Process-level smoke PASS |
| Cross-project debug isolation | PENDING | Negative test PASS |
| Live watcher revision | PENDING | Live PASS hoặc deferred ghi rõ |
| HTTP API | DEFERRED | Không blocker nếu scope tách riêng |

## 11. Thứ tự triển khai R5

```text
1. Chốt candidate detail là Phase 2 hay Phase 2.1.
2. Thêm RelatedCandidate contract nếu chọn expose.
3. Implement candidate repository query và deterministic ordering.
4. Thêm ambiguous candidate integration fixture.
5. Thêm calls fixture.
6. Thêm references fixture.
7. Thêm dependencies fixture.
8. Xác minh tests relation hoặc ghi deferred.
9. Thêm CLI JSON runtime smoke test.
10. Thêm cross-project candidate negative test.
11. Thêm multi-edge dedup/ranking test.
12. Chạy watcher live revision test nếu harness cho phép.
13. Chạy toàn bộ test suite.
14. Ghi `phase-2-r5-rp.md` với từng capability PASS/PARTIAL/DEFERRED.
```

Không triển khai HTTP, LLM hoặc embedding trong R5.

## 12. Release decision

R5 chỉ được gọi là **Full Phase 2 CLI/tool acceptance** khi tối thiểu đạt:

```text
resolved import production fixture PASS
publication/version guard PASS
candidate status/reason policy PASS
cross-project isolation PASS
deterministic multi-edge output PASS
CLI JSON runtime PASS
relation coverage được phân loại rõ PASS/PARTIAL/DEFERRED
```

Nếu calls/references/dependencies chưa có resolved evidence thật, phải báo:

```text
Phase 2 verified imports: PASS
Phase 2 other relations: PARTIAL hoặc DEFERRED
Full graph relation acceptance: NOT COMPLETE
```

Không dùng `cargo test` pass một cách chung chung để thay thế capability evidence.

## 13. Những phần tiếp tục không làm

```text
- HTTP endpoint nếu chưa có scope/approval riêng;
- LLM query expansion;
- embedding/vector search;
- semantic graph cho JS/TS/JSX/TSX/PHP/CSS;
- tự resolve target từ global symbol name;
- tự tạo path hoặc relation;
- mutation index từ search.
```

## 14. Kết luận R5

R4 đã đưa Phase 2 lên mức:

```text
resolved import + publication guard verified
```

R5 cần biến foundation này thành acceptance có thể audit bằng cách bổ sung:

```text
candidate evidence
relation-specific fixtures
CLI JSON runtime evidence
cross-project debug isolation
multi-edge deterministic behavior
watcher revision classification
```

Nguyên tắc không đổi:

```text
Dùng code/index/database ForgeRust thật.
Relation phải đến từ graph row đã reconcile.
Ambiguous/unresolved/stale không được biến thành resolved.
Mỗi capability chỉ được đánh dấu PASS khi có fixture/evidence tương ứng.
```
