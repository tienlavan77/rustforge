# R8 — Hướng dẫn code đóng các gate còn thiếu của Search Phase 2

> Ngày: 2026-12-01
>
> Tài liệu đối chiếu: `docs/search-code/phase-2-r7-rp.md`, `docs/search-code/phase-2-r7.md`, `docs/search-code/plan-2.md`.
>
> Trạng thái đầu vào: **RESOLVED IMPORTS PASS / FULL PHASE 2 CLI-TOOL ACCEPTANCE CHƯA ĐẠT**.

## 1. Mục tiêu R8

R8 tập trung viết code và test cho các gate còn thiếu của R7:

```text
1. expose candidate evidence từ code_index_edge_candidates;
2. thêm fixture capability-specific cho calls/references/dependencies;
3. thêm CLI JSON process-level smoke test;
4. thêm cross-project candidate debug test;
5. giữ deterministic multi-edge behavior;
6. phân loại live watcher revision đúng evidence.
```

R8 không viết lại resolved import foundation đã PASS.

## 2. Nguyên tắc bắt buộc

```text
- Dùng graph rows thật của ForgeRust.
- Candidate không phải resolved target.
- Không chọn candidate đầu tiên bằng heuristic.
- Mọi candidate query phải bind project_id.
- Mọi exact related phải qua publication/version guard.
- Search chỉ đọc, không enqueue hoặc mutate index.
- Mỗi relation có fixture và capability status riêng.
- Không dùng parser smoke để thay database graph evidence.
```

Không triển khai trong R8:

```text
HTTP search API
LLM query expansion
embedding/vector search
semantic graph JS/TS/JSX/TSX/PHP/CSS
```

## 3. Code boundary

Giữ đúng boundary hiện tại:

```text
src/modules/tools/code_search.rs
  - request/response orchestration
  - validation
  - normalization
  - related filtering/ranking
  - map repository rows thành response

src/modules/code_index/search_repository.rs
  - SQL seed search
  - SQL related edge query
  - SQL candidate query
  - project/version/publication filtering

src/cli/commands/project.rs
  - CLI adapter
  - text/JSON formatter
  - không chứa graph SQL

src/cli/command.rs
  - Clap options בלבד
```

Không đưa SQL candidate vào CLI hoặc trực tiếp vào formatter.

## 4. P0 — RelatedCandidate implementation

### 4.1. Model

Bổ sung model trong `src/modules/tools/code_search.rs` hoặc module model private phù hợp:

```rust
#[derive(Debug, Clone, Serialize)]
pub struct RelatedCandidate {
    pub path: Option<String>,
    pub symbol_key: Option<String>,
    pub sha256: Option<String>,
    pub reason: Option<String>,
    pub rank: Option<u32>,
}
```

Mở rộng `RelatedResult`:

```rust
pub struct RelatedResult {
    pub edge_id: u64,
    pub relation: String,
    pub source_path: String,
    pub source_symbol_key: Option<String>,
    pub path: Option<String>,
    pub symbol_key: Option<String>,
    pub resolution_status: String,
    pub resolution_reason: Option<String>,
    pub resolution_method: Option<String>,
    pub confidence: Option<String>,
    pub source_sha256: Option<String>,
    pub target_sha256: Option<String>,
    pub target_path_snapshot: Option<String>,
    pub target_symbol_key_snapshot: Option<String>,
    pub index_version: Option<u64>,
    pub graph_version: Option<u64>,
    pub candidates: Vec<RelatedCandidate>,
}
```

JSON của exact resolved edge phải có:

```json
"candidates": []
```

Không dùng `null` nếu contract đã chọn array; array rỗng giúp client xử lý ổn định.

### 4.2. Repository query

Thêm row model riêng:

```rust
struct CandidateRow {
    path: Option<String>,
    symbol_key: Option<String>,
    sha256: Option<String>,
    candidate_reason: Option<String>,
    candidate_rank: Option<u32>,
}
```

Thêm method repository, ví dụ:

```rust
pub async fn fetch_edge_candidates(
    &self,
    project_id: u64,
    edge_type: &str,
    edge_id: u64,
) -> Result<Vec<CandidateRow>, CodeIndexError>
```

Query phải ràng buộc:

```sql
WHERE project_id = ?
  AND edge_type = ?
  AND edge_id = ?
ORDER BY candidate_rank ASC, target_path_snapshot ASC,
         target_symbol_key_snapshot ASC
```

Tên cột phải đối chiếu migration hiện tại trước khi code. Không tự đoán tên cột ngoài schema thật.

Nếu candidate snapshot không join được current file/symbol, vẫn giữ snapshot evidence và không tự biến thành current target.

### 4.3. Mapping policy

```text
resolution_status = resolved
  -> candidates = []

resolution_status = ambiguous
  -> candidates = tất cả candidate rows cùng project/edge

resolution_status = unresolved/stale/unsupported
  -> candidates = candidate rows nếu có; nếu không thì []
```

Candidate đầu tiên không được gán vào:

```text
target_path
 target_symbol_key
resolution_status = resolved
```

### 4.4. Tests

Thêm vào `tests/search_code.rs` hoặc test module phù hợp:

```text
ambiguous_edge_returns_candidate_list
ambiguous_edge_preserves_multiple_matching_targets
ambiguous_edge_never_becomes_resolved
candidate_order_is_deterministic
candidate_query_is_project_scoped
resolved_edge_returns_empty_candidates
```

## 5. P0 — Cross-project candidate isolation

Tạo fixture database có:

```text
project A: edge_id X, candidate path/symbol A
project B: edge_id Y hoặc cùng edge identity logic, candidate path/symbol B
```

Search project A với:

```text
include_related = true
include_non_resolved = true
```

Assertions:

```text
candidate path của B không xuất hiện
candidate symbol của B không xuất hiện
candidate checksum của B không xuất hiện
edge của B không xuất hiện
```

Không chỉ kiểm tra seed result. Phải kiểm tra cả:

```text
related[]
related[].candidates[]
```

## 6. P0 — CLI JSON process-level smoke test

### 6.1. Mục tiêu

`--help` chỉ chứng minh Clap parse. R8 cần chạy binary thật, truyền query thật, nhận stdout JSON thật.

### 6.2. Test setup

Dùng database fixture/schema hiện tại và project fixture đã index. Không tạo mock JSON trong test.

Flow:

```text
prepare project/index/graph fixture
  -> build binary/test command
  -> execute `project search --json`
  -> capture stdout/stderr/exit code
  -> parse stdout as JSON
  -> assert contract
```

Command:

```bash
forgerust project search \
  --project-id <id> \
  --query "đăng ký user" \
  --include-related \
  --relation imports \
  --related-limit 10 \
  --json
```

### 6.3. Assertions

```text
exit code = 0
stdout parse được JSON
stdout không có text formatter
results là array
related là array
related[].edge_id tồn tại
related[].relation tồn tại
related[].resolution_status tồn tại
related[].resolution_reason tồn tại hoặc null
related[].candidates là array
checksum/index_version/graph_version đúng contract
```

Nếu tracing/log đi ra stderr thì không gộp stderr vào stdout khi parse.

Các case tối thiểu:

```text
include_related=false -> related = []
related_limit=1 -> không quá 1 related
relation=imports -> không trả relation khác
include_non_resolved -> giữ status/reason/candidates
empty result -> JSON hợp lệ, exit code 0
```

## 7. P1 — Calls fixture

Không đánh dấu calls PASS chỉ vì imports PASS.

### 7.1. Fixture source

Tạo Rust source fixture có call target rõ ràng theo resolver hiện tại, ví dụ qualified module path:

```rust
crate::functions::service::run()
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

Không insert trực tiếp resolved row để giả lập production path.

### 7.2. Assertions

```text
relation = call
source_file_id đúng
caller_symbol_id đúng nếu parser/index có
resolution_status phản ánh row thật
target_symbol_id đúng nếu resolved
target_symbol_key_snapshot đúng
source_sha256/target_sha256 đúng
index_version/graph_version đúng
```

Nếu output thật là:

```text
unresolved + missing_type_evidence
```

thì ghi capability:

```text
Calls: PARTIAL hoặc DEFERRED
```

Đây là kết quả evidence-based hợp lệ; không sửa test để ép resolver thành resolved.

## 8. P1 — References fixture

Tạo source fixture có reference target rõ ràng và đi qua production indexing/reconciliation.

Kiểm tra:

```text
relation = reference
source/target mapping đúng
resolution_status/reason đúng graph row
snapshot symbol đúng nếu có
checksum/version đúng
```

Không resolve target chỉ vì symbol name giống nhau ở nhiều file.

Nếu có nhiều target:

```text
status = ambiguous
reason = multiple_matching_targets
candidate list giữ tất cả candidate
```

## 9. P1 — Dependencies fixture

Dependencies thường có direction file-to-file:

```text
source_file_id -> target_file_id
```

Fixture phải kiểm tra:

```text
relation = dependency
target_specifier là candidate input
resolved target_file_id đến từ graph reconciliation
target path/checksum snapshot đúng
```

Không dùng `target_specifier` làm current target nếu row chưa resolve.

Nếu import và dependency cùng chỉ tới một target:

```text
giữ hai relation riêng
không gộp mất relation kind
```

## 10. Tests relation

R8 không tự đưa tests relation vào default expansion nếu chưa xác minh schema.

Cần đọc migration/repository và xác nhận:

```text
test_file_id -> source_file_id
test_name
project_id
```

Nếu đã đủ evidence, thêm fixture và map response.

Nếu chưa đủ evidence, report phải ghi:

```text
Tests relation: DEFERRED — schema/direction chưa đủ xác minh.
```

Không suy đoán direction từ tên cột.

## 11. Multi-edge deterministic behavior

R7 ghi deterministic nền PASS nhưng chưa có fixture đầy đủ. R8 cần bổ sung fixture có:

```text
nhiều edge tới cùng target
imports và dependencies tới cùng target
duplicate candidate rows nếu schema cho phép
```

Deduplicate theo:

```text
project_id
relation
source_id
target_id
```

Giữ relation khác nhau riêng biệt.

Ordering:

```text
related score DESC
path ASC
symbol_key ASC
relation ASC
edge_id ASC
```

Thêm `edge_id` vào tie-breaker cuối để không phụ thuộc row order.

Tests:

```text
same_target_different_relations_are_preserved
duplicate_edges_have_stable_output
related_limit_is_stable
edge_id_is_stable_tie_breaker
```

SQL related query phải có `ORDER BY` rõ ràng.

## 12. Live watcher revision

Nếu test harness có worker live, chạy:

```text
1. index source A và target B;
2. publish graph revision N;
3. search A -> B current;
4. sửa B hoặc relation A;
5. watcher enqueue job;
6. worker index revision N+1;
7. reconciliation publish revision mới;
8. search lại.
```

Assertions:

```text
checksum mới khác checksum cũ
index/graph version thay đổi
edge cũ không còn current
edge mới có target/version/checksum đúng
```

Nếu không chạy được live watcher:

```text
repository/reconciliation stale mutation: PASS
live watcher revision: DEFERRED
```

Không gọi repository mutation là watcher integration.

## 13. Publication guard regression

Giữ nguyên các gate đã PASS:

```text
metadata.status = stale -> không exact related
metadata.graph_index_version != metadata.index_version -> không exact related
edge.index_version cũ -> không exact related
edge.is_broken = true -> không exact related
resolver_version khác -> không current exact
```

Debug mode chỉ hiển thị evidence, không nâng cấp status:

```text
ambiguous != resolved
unresolved != resolved
stale != resolved
unsupported != resolved
```

## 14. Acceptance matrix R8

| Capability | R7 | R8 PASS khi |
|---|---|---|
| Phase 1 search | PASS | Không regression |
| Resolved imports | PASS | Fixture hiện tại tiếp tục PASS |
| Publication guard | PASS | Mutation tests tiếp tục PASS |
| Candidate status/reason | PARTIAL | Status/reason + scoped test |
| Candidate list/rank/snapshot | DEFERRED | RelatedCandidate + integration test |
| Calls | PARTIAL/DEFERRED | Fixture thật và status đúng |
| References | PARTIAL/DEFERRED | Fixture thật và status đúng |
| Dependencies | PARTIAL/DEFERRED | Direction/evidence đúng |
| Tests relation | DEFERRED | Schema mapping rõ hoặc giữ deferred |
| CLI JSON process smoke | PENDING | Binary process test PASS |
| Cross-project candidate debug | PENDING | Negative test PASS |
| Multi-edge deterministic | PASS nền | Multi-edge fixture PASS |
| Live watcher revision | DEFERRED | Live PASS hoặc deferred rõ |
| HTTP API | DEFERRED | Ngoài scope R8 |

## 15. Thứ tự triển khai R8

```text
1. Đọc schema thật của code_index_edge_candidates.
2. Implement RelatedCandidate và repository candidate query.
3. Thêm ambiguous candidate production-path fixture.
4. Thêm cross-project candidate negative test.
5. Thêm CLI JSON process-level smoke test.
6. Thêm calls fixture.
7. Thêm references fixture.
8. Thêm dependencies fixture.
9. Xác minh tests relation hoặc ghi deferred.
10. Thêm multi-edge fixture và stable ordering assertions.
11. Chạy live watcher revision nếu harness hỗ trợ.
12. Chạy cargo fmt/check/test toàn bộ.
13. Ghi `docs/search-code/phase-2-r8-rp.md` với evidence từng capability.
```

## 16. Release rule R8

R8 chỉ được gọi là **Full Phase 2 CLI/tool acceptance** khi tối thiểu đạt:

```text
resolved import production fixture PASS
publication/version guard PASS
candidate status/reason policy PASS
candidate list hoặc deferred decision chính thức
cross-project candidate isolation PASS
CLI JSON process smoke PASS
multi-edge deterministic fixture PASS
calls/references/dependencies được phân loại bằng fixture thật
```

Nếu chỉ imports có resolved evidence:

```text
Resolved imports: PASS
Other relations: PARTIAL/DEFERRED
Full Phase 2 acceptance: NOT COMPLETE
```

Không dùng `cargo test` tổng thể pass để tuyên bố mọi capability đã hoàn tất.

## 17. Kết luận

R7 đã giữ vững verified imports, publication guard, stale filtering và deterministic related foundation. R8 cần viết code/test thực tế cho các phần còn thiếu:

```text
RelatedCandidate evidence
CLI JSON process output
cross-project candidate isolation
calls/references/dependencies capability fixtures
multi-edge deterministic behavior
live watcher classification
```

Nguyên tắc cuối cùng:

```text
Dùng code/index/database ForgeRust thật.
Relation phải đến từ graph row đã reconcile.
Candidate chỉ là evidence, không phải resolved target.
Ambiguous/unresolved/stale không được biến thành resolved.
Mỗi capability chỉ PASS khi có fixture và evidence tương ứng.
```
