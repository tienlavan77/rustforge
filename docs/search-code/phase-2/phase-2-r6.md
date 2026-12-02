# R6 — Hướng dẫn hoàn tất Phase 2 CLI/Tool Acceptance

> Ngày: 2026-12-01
>
> Tài liệu đối chiếu: `docs/search-code/phase-2-r5-rp.md`, `docs/search-code/phase-2-r5.md`, `docs/search-code/plan-2.md`.
>
> Kết luận hiện tại: **RESOLVED IMPORTS/PUBLICATION GUARD PASS — FULL PHASE 2 ACCEPTANCE CHƯA HOÀN TẤT**

## 1. Trạng thái sau R5

R5 xác nhận các capability sau:

```text
resolved imports: PASS
publication guard: PASS
stale exact policy: PASS
Phase 1 regression: PASS
CLI related options: PASS
```

Nhưng R5 vẫn chưa đủ để gọi full Phase 2 CLI/tool acceptance vì còn thiếu evidence production riêng cho:

```text
candidate debug
calls/references/dependencies
CLI JSON runtime
cross-project candidate isolation
multi-edge dedup/ranking
live watcher revision
```

Trạng thái cần dùng:

```text
Phase 2 foundation: PASS
Phase 2 resolved import capability: PASS
Phase 2 full acceptance: NOT COMPLETE
```

Không dùng `cargo test` tổng thể pass để thay thế evidence cho từng capability.

## 2. Mục tiêu R6

R6 phải biến các mục `PENDING` thành một trong ba kết quả có bằng chứng:

```text
PASS
PARTIAL
DEFERRED có lý do kỹ thuật rõ ràng
```

R6 không được đánh dấu PASS bằng cách bỏ qua test hoặc tạo mock relation không đi qua production path.

## 3. P0 — Candidate debug evidence

### 3.1. Contract bắt buộc

Chốt rõ một trong hai lựa chọn:

```text
A. Expose candidate list trong RelatedResult.
B. Candidate list deferred, nhưng status/reason debug vẫn được trả và scope được test.
```

Khuyến nghị A vì candidate rows đã tồn tại trong:

```text
code_index_edge_candidates
```

Model đề xuất:

```rust
pub struct RelatedCandidate {
    pub path: Option<String>,
    pub symbol_key: Option<String>,
    pub sha256: Option<String>,
    pub reason: Option<String>,
    pub rank: Option<u32>,
}
```

`RelatedResult`:

```rust
pub candidates: Vec<RelatedCandidate>
```

JSON bình thường:

```json
"candidates": []
```

JSON ambiguous debug:

```json
{
  "resolution_status": "ambiguous",
  "resolution_reason": "multiple_matching_targets",
  "candidates": [
    {
      "path": "src/one.rs",
      "symbol_key": "src/one.rs::Thing::run",
      "sha256": "...",
      "reason": "multiple_matching_targets",
      "rank": 1
    }
  ]
}
```

Không được đẩy candidate đầu tiên vào target và gắn `resolved`.

### 3.2. Query rules

Candidate query phải bind đồng thời:

```text
project_id
edge_type
edge_id
```

Ordering:

```text
candidate_rank ASC
path ASC
symbol_key ASC
```

### 3.3. Test

```text
ambiguous_edge_returns_reason
ambiguous_edge_returns_all_candidates
ambiguous_edge_never_becomes_resolved
candidate_order_is_deterministic
candidate_debug_does_not_leak_other_project
```

Nếu candidate list được deferred, tối thiểu phải PASS status/reason và cross-project candidate scope.

## 4. P0 — Relation-specific acceptance

Mỗi relation cần fixture và status riêng. Không gom thành một assertion chung.

### 4.1. Calls

Fixture cần call target có evidence thật theo resolver hiện tại:

```rust
crate::functions::service::run()
```

Kiểm tra:

```text
relation = call
source_file_id đúng
caller_symbol_id đúng nếu row có
resolution_status phản ánh row thật
target_symbol_id đúng nếu resolved
source/target checksum/version đúng
```

Nếu thiếu type evidence và status là:

```text
unresolved / missing_type_evidence
```

thì ghi capability là `PARTIAL` hoặc `DEFERRED`, không ép thành resolved.

### 4.2. References

Fixture phải tạo reference có target evidence thật.

Kiểm tra:

```text
relation = reference
status/reason đúng database row
target_symbol_key_snapshot đúng nếu có
không resolve chỉ vì global symbol name trùng
```

### 4.3. Dependencies

Kiểm tra hướng thật:

```text
source_file_id -> target_file_id
```

`target_specifier` chỉ là candidate input; không phải target current nếu graph chưa resolve.

### 4.4. Tests relation

Bảng test có hướng riêng:

```text
test_file_id -> source_file_id
```

Chỉ đưa vào default expansion sau khi đã xác minh schema, repository mapping và response direction. Nếu chưa, ghi:

```text
tests relation: DEFERRED
```

## 5. P0 — CLI JSON runtime smoke

`--help` không đủ. Phải chạy process thật với database fixture:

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
exit code = 0
stdout parse được JSON
results là array
related là array
related[].relation tồn tại
related[].resolution_status tồn tại
related[].resolution_reason tồn tại hoặc null
checksum/index_version/graph_version đúng contract
stdout không chứa text formatter hoặc log
```

Test thêm:

```text
include_related=false -> related=[]
related_limit=1 -> tối đa 1 related
relation=imports -> không trả call/reference
include_non_resolved giữ nguyên status debug
```

Nếu log đi stderr, chỉ parse stdout. Không dùng toàn bộ combined output.

## 6. P0 — Cross-project isolation

Tạo project A và B có path/symbol/edge tương tự.

Search project A phải đảm bảo:

```text
không trả target của project B
không trả candidate của project B
không trả checksum của project B
không trả snapshot path của project B
```

Mọi graph/candidate query phải bind:

```sql
WHERE project_id = ?
```

Không dùng path/symbol làm project boundary.

## 7. P1 — Multi-edge deterministic output

Fixture cần nhiều edge cùng target hoặc nhiều relation tới cùng target.

Deduplicate theo:

```text
project_id
relation
source_id
target_id
```

Giữ riêng relation khác nhau:

```text
imports + dependencies tới cùng target
```

Tie-breaker:

```text
score DESC
path ASC
symbol_key ASC
relation ASC
```

Tests:

```text
same_target_different_relations_are_preserved
duplicate_edge_rows_are_deterministic
related_limit_is_stable
row_order_does_not_change_output
```

Không phụ thuộc thứ tự tự nhiên của MariaDB.

## 8. P1 — Live watcher revision

Nếu harness hỗ trợ worker live, chạy:

```text
1. Index source A và target B.
2. Publish graph revision N.
3. Search A -> B current.
4. Sửa B hoặc relation A.
5. Watcher enqueue job.
6. Worker index revision N+1.
7. Reconciliation publish revision mới.
8. Search lại.
```

Assertions:

```text
checksum mới khác checksum cũ
index/graph version thay đổi
edge cũ không còn current
edge mới phản ánh target/version mới
```

Nếu harness không ổn định:

```text
repository/reconciliation mutation: PASS
live watcher integration: DEFERRED
```

Không gọi mutation test là live watcher test.

## 9. Publication guard regression

Giữ các mutation cases:

```text
metadata.status = stale -> không exact related
metadata.graph_index_version != metadata.index_version -> không exact related
edge.index_version cũ -> không exact related
edge.is_broken = true -> không exact related
resolver_version không khớp -> không current exact
```

Debug mode phải giữ nguyên status:

```text
stale != resolved
ambiguous != resolved
unresolved != resolved
unsupported != resolved
```

## 10. Acceptance matrix R6

| Capability | Evidence hiện tại | Điều kiện R6 |
|---|---|---|
| Phase 1 search | PASS | Không regression |
| Resolved imports | PASS | Giữ production fixture |
| Publication guard | PASS | Giữ mutation tests |
| Stale exact policy | PASS | Giữ stale assertions |
| Candidate debug | PENDING | Candidate contract + scoped test hoặc deferred rõ |
| Calls | Chưa đủ | Fixture thật + status đúng hoặc deferred |
| References | Chưa đủ | Fixture thật + status đúng hoặc deferred |
| Dependencies | Chưa đủ | Fixture thật + direction đúng hoặc deferred |
| Tests relation | Deferred/unknown | Schema mapping rõ hoặc deferred |
| CLI JSON runtime | PENDING | Process-level smoke PASS |
| Cross-project debug | PENDING | Negative test PASS |
| Multi-edge deterministic | PENDING | Fixture PASS |
| Live watcher revision | PENDING | Live PASS hoặc deferred rõ |
| HTTP API | DEFERRED | Ngoài scope R6 |

## 11. Thứ tự thực hiện R6

```text
1. Chốt candidate contract.
2. Implement candidate query/response hoặc ghi deferred.
3. Thêm ambiguous fixture và cross-project candidate test.
4. Thêm relation fixture calls.
5. Thêm relation fixture references.
6. Thêm relation fixture dependencies.
7. Xác minh tests relation hoặc ghi deferred.
8. Thêm CLI JSON process smoke.
9. Thêm multi-edge dedup/ranking fixture.
10. Chạy watcher live test nếu harness hỗ trợ.
11. Chạy full test suite.
12. Ghi phase-2-r6-rp.md theo capability matrix.
```

Không triển khai HTTP, LLM hoặc embedding trong R6.

## 12. Release rule

R6 chỉ được gọi là **Full Phase 2 CLI/tool acceptance** khi tối thiểu đạt:

```text
resolved import production fixture PASS
publication/version guard PASS
candidate status/reason policy PASS
cross-project isolation PASS
deterministic multi-edge output PASS
CLI JSON runtime PASS
relation capabilities được phân loại rõ PASS/PARTIAL/DEFERRED
```

Nếu chỉ imports có resolved evidence thật:

```text
Resolved imports: PASS
Other relations: PARTIAL hoặc DEFERRED
Full graph relation acceptance: NOT COMPLETE
```

Không dùng một relation PASS để tuyên bố mọi relation PASS.

## 13. Không triển khai trong R6

```text
HTTP endpoint nếu chưa có scope riêng
LLM query expansion
embedding/vector search
semantic graph JS/TS/JSX/TSX/PHP/CSS
tự resolve bằng global symbol name
tự tạo path/relation
index mutation từ search
```

## 14. Kết luận

R5 đã giữ vững resolved imports và publication guard. R6 cần hoàn thiện evidence còn thiếu bằng test production-path và capability-specific status:

```text
candidate evidence
calls/references/dependencies
CLI JSON runtime
cross-project debug isolation
multi-edge deterministic behavior
watcher revision classification
```

Nguyên tắc bắt buộc:

```text
Dùng code/index/database ForgeRust thật.
Relation phải đến từ graph row đã reconcile.
Ambiguous/unresolved/stale không được biến thành resolved.
Mỗi capability chỉ PASS khi có fixture và evidence tương ứng.
```
