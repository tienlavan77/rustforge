# R7 — Hướng dẫn đóng các hạng mục còn thiếu của Search Phase 2

> Ngày: 2026-12-01
>
> Tài liệu đối chiếu: `docs/search-code/phase-2-r6-rp.md`, `docs/search-code/phase-2-r6.md`, `docs/search-code/plan-2.md`.
>
> Kết luận hiện tại: **RESOLVED IMPORT EXPANSION PASS / FULL PHASE 2 CLI-TOOL ACCEPTANCE CHƯA ĐẠT**

## 1. Đọc trạng thái R6

R6 đã giữ được các capability nền:

```text
Phase 1 search: PASS
resolved imports: PASS
publication/version guard: PASS
stale exact policy: PASS
related evidence fields: PASS
project-scoped graph query: PASS
CLI related options: PASS
```

Nhưng chưa có code/evidence đóng cho:

```text
candidate debug
calls
references
dependencies
CLI JSON process smoke
cross-project candidate debug
multi-edge fixture đầy đủ
live watcher revision
```

Vì vậy trạng thái đúng là:

```text
Phase 2 verified import capability: PASS
Phase 2 foundation: PASS
Full Phase 2 CLI/tool acceptance: NOT COMPLETE
```

Không được gọi R7 là full PASS nếu chỉ có thêm tài liệu mà chưa có test/code/evidence tương ứng.

## 2. Mục tiêu R7

R7 phải xử lý phần còn thiếu theo nguyên tắc:

```text
mỗi capability có code hoặc quyết định DEFERRED rõ ràng
mỗi capability PASS phải có fixture production-path
mỗi relation phải giữ status/reason thật
không ép unresolved thành resolved
không dùng mock relation thay cho graph row thật
```

R7 có thể kết thúc với capability matrix gồm:

```text
PASS
PARTIAL
DEFERRED
```

Nhưng mọi trạng thái phải có lý do và evidence.

## 3. P0 — Candidate debug

### 3.1. Model và response

Khuyến nghị implement:

```rust
pub struct RelatedCandidate {
    pub path: Option<String>,
    pub symbol_key: Option<String>,
    pub sha256: Option<String>,
    pub reason: Option<String>,
    pub rank: Option<u32>,
}
```

Thêm vào `RelatedResult`:

```rust
pub candidates: Vec<RelatedCandidate>
```

JSON bình thường:

```json
"candidates": []
```

JSON ambiguous:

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

Không được đặt candidate đầu tiên vào target chính và gắn `resolved`.

### 3.2. Repository query

Candidate query phải lọc đầy đủ:

```text
project_id
edge_type
edge_id
```

Ordering cố định:

```text
candidate_rank ASC
path ASC
symbol_key ASC
```

Candidate snapshot chỉ là evidence, không thay thế current target row.

### 3.3. Test

```text
ambiguous_edge_returns_all_candidates
ambiguous_edge_preserves_reason
ambiguous_edge_never_becomes_resolved
candidate_order_is_deterministic
candidate_debug_is_project_scoped
```

Nếu không implement list ở R7, phải ghi chính thức:

```text
candidate list = Phase 2.1 deferred
status/reason debug = PASS
```

Không để trạng thái PENDING không có quyết định.

## 4. P0 — CLI JSON process smoke

Đây là phần cần code test thật, không chỉ `--help`.

Chạy process hoặc integration command với database fixture:

```bash
forgerust project search \
  --project-id <id> \
  --query "đăng ký user" \
  --include-related \
  --relation imports \
  --related-limit 10 \
  --json
```

Kiểm tra:

```text
exit code = 0
stdout parse được JSON
results là array
related là array
related[].relation tồn tại
related[].resolution_status tồn tại
related[].resolution_reason tồn tại hoặc null
checksum/index_version/graph_version đúng contract
stdout không có text formatter/tracing log
```

Các case thêm:

```text
include_related=false -> related=[]
related_limit=1 -> không vượt quá 1
relation=imports -> không trả call/reference
include_non_resolved -> giữ status thật
```

Nếu logger dùng stderr, test chỉ parse stdout.

## 5. P0 — Cross-project candidate isolation

Tạo hai project có:

```text
cùng path
cùng symbol key
cùng loại ambiguous edge
```

Search project A với `include_non_resolved` phải đảm bảo:

```text
candidate của project B không xuất hiện
path snapshot của B không xuất hiện
symbol snapshot của B không xuất hiện
checksum của B không xuất hiện
```

Mọi query candidate phải bind `project_id`. Không dùng path/symbol làm boundary.

## 6. P1 — Relation-specific fixtures

Không dùng một fixture import để đại diện cho mọi relation.

### 6.1. Calls

Tạo Rust fixture có call target mà resolver thực tế có thể chứng minh:

```rust
crate::functions::service::run()
```

Kiểm tra database row thật:

```text
code_index_calls.source_file_id
caller_symbol_id
 target_symbol_id
target_symbol_key_snapshot
resolution_status
resolution_reason
source_sha256
target_sha256
index_version
```

Kết quả:

```text
resolved -> PASS nếu evidence target đúng
unresolved/missing_type_evidence -> PARTIAL/DEFERRED hợp lệ
```

Không sửa test để buộc resolved nếu code resolver không có type evidence.

### 6.2. References

Tạo fixture có reference target rõ. Kiểm tra:

```text
relation = reference
status/reason đúng graph row
target symbol đúng nếu resolved
không resolve bằng global name
```

### 6.3. Dependencies

Tạo fixture import/module dependency và kiểm tra direction:

```text
source_file_id -> target_file_id
```

`target_specifier` chỉ là parser candidate; target current phải đến từ resolved graph row.

### 6.4. Tests relation

Bảng test dùng:

```text
test_file_id
source_file_id
test_name
```

Trước khi thêm vào default expansion phải xác minh schema/repository mapping. Nếu chưa đủ:

```text
tests relation = DEFERRED
```

## 7. P1 — Multi-edge deterministic fixture

Fixture cần có:

```text
nhiều edge tới cùng target
nhiều relation khác nhau tới cùng target
duplicate candidate/edge nếu schema cho phép
```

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

Tie-breaker:

```text
score DESC
path ASC
symbol_key ASC
relation ASC
```

Test:

```text
same_target_different_relations_are_preserved
duplicate_edge_rows_are_deterministic
related_limit_is_stable
maria_db_row_order_does_not_change_output
```

SQL phải có `ORDER BY` đủ rõ; không dựa vào row order mặc định.

## 8. P1 — Live watcher revision

Nếu test harness hỗ trợ worker live, triển khai:

```text
index revision N
publish graph N
search related current
sửa source
watcher enqueue
worker index revision N+1
reconcile/publish graph N+1
search lại
```

Assertions:

```text
checksum thay đổi
index/graph version thay đổi
edge cũ không current
edge mới có target/version/checksum đúng
```

Nếu không chạy được live worker:

```text
repository/reconciliation mutation: PASS
live watcher revision: DEFERRED
```

Phải ghi đúng như vậy trong report, không gọi mutation test là watcher integration.

## 9. Publication guard giữ nguyên

Không được regression các gate đã PASS:

```text
metadata.status = stale -> không exact related
metadata.graph_index_version != metadata.index_version -> không exact related
edge.index_version cũ -> không exact related
edge.is_broken = true -> không exact related
resolver_version khác -> không current exact
```

Debug mode chỉ giữ evidence:

```text
stale != resolved
ambiguous != resolved
unresolved != resolved
unsupported != resolved
```

## 10. Code boundary cần giữ

```text
src/modules/tools/code_search.rs
  - request validation
  - normalization
  - orchestration
  - result formatting/ranking

src/modules/code_index/search_repository.rs
  - SQL files/symbols
  - SQL graph edges
  - SQL candidate evidence
  - project/version filtering
```

CLI không được có SQL hoặc graph query riêng. Search không được enqueue/rebuild/mutate index.

## 11. Acceptance matrix R7

| Capability | R6 | R7 PASS khi |
|---|---|---|
| Phase 1 search | PASS | Không regression |
| Resolved imports | PASS | Giữ fixture hiện có |
| Publication guard | PASS | Mutation tests vẫn pass |
| Candidate debug | PENDING | Candidate list/status/reason có scoped test hoặc deferred rõ |
| Calls | PARTIAL/DEFERRED | Fixture thật và status đúng |
| References | PARTIAL/DEFERRED | Fixture thật và status đúng |
| Dependencies | PARTIAL/DEFERRED | Direction/evidence đúng |
| Tests relation | DEFERRED | Schema mapping rõ hoặc tiếp tục deferred |
| CLI JSON runtime | PENDING | Process-level smoke pass |
| Cross-project debug | PENDING | Negative test pass |
| Multi-edge deterministic | PARTIAL | Multi-edge fixture pass |
| Live watcher revision | DEFERRED | Live pass hoặc deferred rõ |
| HTTP API | DEFERRED | Ngoài scope R7 |

## 12. Thứ tự thực hiện R7

```text
1. Implement RelatedCandidate hoặc chốt deferred chính thức.
2. Thêm candidate repository query và status/reason test.
3. Thêm cross-project candidate negative test.
4. Thêm CLI JSON process smoke.
5. Tạo calls fixture.
6. Tạo references fixture.
7. Tạo dependencies fixture.
8. Xác minh tests relation hoặc ghi deferred.
9. Tạo multi-edge fixture và deterministic assertions.
10. Chạy live watcher revision nếu harness hỗ trợ.
11. Chạy cargo fmt/check/test toàn bộ.
12. Ghi phase-2-r7-rp.md với capability matrix evidence.
```

Không triển khai HTTP, LLM hoặc embedding trong R7.

## 13. Release rule

R7 chỉ được gọi là **Full Phase 2 CLI/tool acceptance** khi tối thiểu:

```text
resolved import production fixture PASS
publication/version guard PASS
candidate status/reason policy PASS
cross-project isolation PASS
deterministic multi-edge output PASS
CLI JSON runtime PASS
calls/references/dependencies được phân loại bằng fixture thật
```

Nếu chỉ imports có resolved evidence:

```text
Resolved imports: PASS
Other relations: PARTIAL/DEFERRED
Full graph relation acceptance: NOT COMPLETE
```

Không sử dụng một relation PASS để tuyên bố mọi relation PASS.

## 14. Không làm trong R7

```text
HTTP endpoint nếu chưa có scope riêng
LLM query expansion
embedding/vector search
semantic graph JS/TS/JSX/TSX/PHP/CSS
tự resolve bằng global symbol name
tự tạo path/relation
index mutation từ search
```

## 15. Kết luận

R6 đã giữ vững resolved imports, publication guard và stale policy. R7 cần chuyển các mục còn PENDING thành code/test/evidence hoặc quyết định DEFERRED chính thức:

```text
candidate debug
CLI JSON process smoke
cross-project candidate isolation
calls/references/dependencies
multi-edge deterministic output
live watcher revision classification
```

Nguyên tắc bắt buộc:

```text
Dùng code/index/database ForgeRust thật.
Relation phải đến từ graph row đã reconcile.
Ambiguous/unresolved/stale không được biến thành resolved.
Mỗi capability chỉ PASS khi có fixture và evidence tương ứng.
```
