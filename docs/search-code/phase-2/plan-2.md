# Kế hoạch Phase 2 — Verified Graph Expansion cho Code Search

> Ngày: 2026-12-01
>
> Tiền đề: Phase 1 search foundation và database integration đã PASS; production release vẫn PARTIAL theo `docs/search-code/phase-1-r2-rp.md`.
>
> Mục tiêu Phase 2: từ các file/symbol search result, mở rộng sang các file liên quan bằng **graph edge thật đã được ForgeRust reconcile và publish**, không suy luận quan hệ từ tên file hoặc tên symbol.

## 1. Quyết định phạm vi

Phase 2 bắt đầu với **verified graph expansion**:

```text
human query
  -> Phase 1 indexed search
  -> top file/symbol results
  -> query current graph edges trong cùng project
  -> chỉ lấy relation có evidence phù hợp
  -> trả related files/symbols kèm status/checksum/version
```

Phase 2 không bắt đầu bằng:

```text
- LLM;
- embedding;
- vector database;
- semantic search mới cho JS/TS/PHP/CSS;
- tự tạo graph edge;
- đổi ambiguous thành resolved;
- đoán relation từ cùng tên symbol;
- HTTP endpoint nếu chưa có quyết định release riêng.
```

## 2. Evidence code hiện có

Graph reconciliation hiện tại đã có các relation table:

```text
code_index_imports
code_index_dependencies
code_index_calls
code_index_references
code_index_tests
code_index_edge_candidates
```

Graph edge được reconcile trong:

```text
src/modules/code_index/graph_reconciliation.rs
```

Graph candidate/path resolver nằm trong:

```text
src/modules/code_index/graph_resolver.rs
```

Graph reconciliation hiện ghi các metadata chính:

```text
resolution_status
resolution_reason
resolution_method
is_broken
confidence
resolver_version
index_version
source_sha256
target_sha256
target_path_snapshot
target_symbol_key_snapshot
```

Các status được code hiện tại sử dụng:

```text
resolved
ambiguous
unresolved
stale
unsupported
```

Khi có nhiều target, implementation lưu candidate vào:

```text
code_index_edge_candidates
```

với reason:

```text
multiple_matching_targets
```

Khi thiếu bằng chứng semantic, reason hiện có thể là:

```text
missing_type_evidence
semantic_evidence_required
```

Search Phase 2 phải dùng các field này làm evidence, không tự tính lại resolution.

## 3. Kiến trúc code

Tổ chức code giữ nguyên quyết định `modules/tools`:

```text
src/modules/tools/
├── mod.rs
└── code_search.rs
```

Phase 2 bổ sung trong cùng tool hoặc tách module private khi cần:

```text
src/modules/tools/code_search.rs
src/modules/code_index/search_repository.rs
```

Đề xuất boundary:

```text
CodeSearchTool
  - validate request
  - normalize query
  - gọi Phase 1 search
  - gọi graph expansion
  - format SearchResponse

SearchRepository
  - SQL search files/symbols
  - SQL đọc graph edges
  - SQL đọc candidate evidence
  - bind project scope và version scope

Graph expansion logic
  - lọc status
  - kiểm tra version/checksum
  - deduplicate related files
  - map edge row thành response model
```

Không đặt SQL trực tiếp vào CLI handler. Không để CLI có graph traversal riêng.

## 4. Contract Phase 2

Mở rộng `SearchRequest` sau khi giữ backward compatibility với Phase 1:

```rust
pub struct SearchRequest {
    pub project_id: u64,
    pub query: String,
    pub language: Option<String>,
    pub path_prefix: Option<String>,
    pub kind: Option<String>,
    pub limit: u32,
    pub include_related: bool,
    pub relation: Option<RelationKind>,
    pub related_limit: u32,
    pub include_non_resolved: bool,
}
```

MVP Phase 2 nên mặc định:

```text
include_related = false
relation = all supported relations
related_limit = bounded server-side
include_non_resolved = false
```

### 4.1. Related result

```rust
pub struct RelatedResult {
    pub path: String,
    pub symbol_key: Option<String>,
    pub relation: String,
    pub source_path: String,
    pub source_symbol_key: Option<String>,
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
}
```

`RelatedResult` phải phản ánh row graph thật. Nếu target hiện không còn join được với file/symbol hiện tại, vẫn có thể trả snapshot evidence với `stale`, nhưng không được trả như current resolved target.

### 4.2. Response

```rust
pub struct SearchResult {
    // Phase 1 fields
    pub path: String,
    pub symbol_key: Option<String>,
    pub name: Option<String>,
    pub kind: Option<String>,
    pub language: Option<String>,
    pub score: i64,
    pub matched_fields: Vec<MatchedField>,
    pub sha256: String,
    pub index_version: u64,
    pub status: SearchResultStatus,

    // Phase 2
    pub related: Vec<RelatedResult>,
}
```

`related` mặc định là mảng rỗng để JSON contract không thay đổi bất ngờ khi `include_related=false`.

## 5. Relation được hỗ trợ

Phase 2 chỉ triển khai các bảng đã có evidence trong source/reconciliation:

```text
imports       -> code_index_imports
 dependencies -> code_index_dependencies
calls         -> code_index_calls
references    -> code_index_references
```

`tests` cần kiểm tra schema và key semantics riêng trước khi đưa vào default expansion vì bảng test dùng `test_file_id/source_file_id`, khác với các edge table còn lại.

Không thêm `exports` hoặc `impact` nếu chưa có bảng/repository/source evidence thật.

### 5.1. Relation direction

Response phải ghi rõ hướng:

```text
source -> target
```

Quy ước:

```text
imports/dependencies:
  source_file_id -> target_file_id

calls/references:
  source_file_id -> target_symbol_id
```

Với `calls`, `caller_symbol_id` phải được trả nếu có. Không suy ra caller từ path nếu database row không có caller symbol.

## 6. Current graph publication guard

Graph expansion chỉ được coi là current khi kiểm tra đủ evidence cần thiết:

```text
edge.project_id == request.project_id
edge.resolution_status == 'resolved'
edge.is_broken == false
edge.index_version == metadata.index_version
edge.resolver_version == metadata.resolver_version
metadata.status == 'ready'
metadata.graph_index_version == metadata.index_version
```

Nếu edge có target checksum, target checksum phải khớp file/symbol target hiện tại.

Nếu graph metadata không chứng minh được điều kiện trên:

```text
không trả edge trong danh sách exact related;
hoặc trả edge debug với status rõ ràng là stale/unresolved.
```

Không dùng `graph_version` hoặc `index_version` tự tạo trong tool. Lấy từ row metadata/reconciliation thật.

## 7. Status policy

### 7.1. Default exact related

Chỉ đưa vào `related` mặc định:

```text
resolved
is_broken = false
current publication/version
```

`confidence` nên hiển thị, nhưng confidence không được thay thế `resolution_status`.

### 7.2. Non-resolved debug evidence

Có thể hỗ trợ option debug sau:

```text
--include-non-resolved
```

Khi bật, kết quả phải giữ nguyên:

```text
ambiguous
unresolved
stale
unsupported
```

Và phải trả reason/candidate evidence nếu có. Không xếp các edge này vào nhóm exact related.

### 7.3. Ambiguous

Với edge `ambiguous`:

```text
related.status = ambiguous
related.reason = multiple_matching_targets
```

Có thể đọc `code_index_edge_candidates` để hiển thị candidate paths/symbol snapshots, nhưng không chọn một candidate làm target chính.

### 7.4. Unresolved

Với `unresolved`:

```text
related.status = unresolved
related.reason = missing_type_evidence hoặc semantic_evidence_required
```

Không tạo target file bằng global symbol name.

### 7.5. Stale

Với `stale`:

```text
related.status = stale
related.target_sha256 = checksum snapshot nếu có
```

Không gọi stale target là current.

## 8. Query strategy

### 8.1. Seed results

Phase 1 search trả top `limit` file/symbol. Chỉ các seed nằm trong `request.project_id` được dùng để expansion.

### 8.2. Edge lookup

Repository cần query theo seed file/symbol và project scope. Không load toàn graph project nếu chỉ cần related của top results.

Pseudo-flow:

```text
for seed in top_results:
    query imports/dependencies where source_file_id = seed.file_id
    query calls/references where source_file_id = seed.file_id
    filter current resolved edges
    map target ids to current files/symbols
```

Nếu seed là symbol, cần quyết định rõ:

```text
- lấy edge của file chứa symbol;
- hoặc filter calls theo caller_symbol_id/target_symbol_id;
```

Không dùng heuristic. Quy tắc phải khớp relation semantics trong schema.

### 8.3. Deduplication

Một related file có thể được nối bởi nhiều edge. Không xóa evidence quan trọng. Response nên deduplicate theo:

```text
(project_id, relation, source_id, target_id)
```

và giữ nhiều relation riêng nếu target có nhiều loại edge.

## 9. Ranking related files

Phase 2 không được làm thay đổi score seed Phase 1.

Related ranking riêng:

```text
resolved edge                 +100
confidence high                +20
same relation requested        +15
same target file via multiple edges +10
stale                         excluded by default
ambiguous                     excluded from exact list
unresolved                    excluded from exact list
```

Tie-breaker:

```text
related score giảm dần
path tăng dần
symbol_key tăng dần
relation tăng dần
```

`related_score` phải tách khỏi `SearchResult.score` để không làm mờ lý do seed match.

## 10. CLI Phase 2

Mở rộng command hiện tại:

```bash
forgerust project search \
  --project-id 10 \
  --query "đăng ký user" \
  --include-related \
  --relation calls \
  --related-limit 10
```

Options đề xuất:

```text
--include-related
--relation <imports|dependencies|calls|references|tests|all>
--related-limit <n>
--include-non-resolved
```

Default output phải phân biệt:

```text
Results
  seed result
  Related (resolved/current)

Debug relations
  ambiguous/unresolved/stale nếu được opt-in
```

JSON phải giữ các field:

```json
{
  "relation": "call",
  "resolution_status": "resolved",
  "resolution_reason": null,
  "resolution_method": "qualified_module_path",
  "confidence": "high",
  "source_sha256": "...",
  "target_sha256": "...",
  "index_version": 3,
  "graph_version": 4
}
```

Không in `ambiguous` như một file liên quan chắc chắn.

## 11. Test plan

### 11.1. Unit tests

```text
related_default_excludes_ambiguous
related_default_excludes_unresolved
related_default_excludes_stale
resolved_edge_requires_current_publication
ambiguous_preserves_reason
unresolved_preserves_reason
related_deduplication_is_deterministic
related_tie_breaker_is_deterministic
```

### 11.2. Rust production-path fixture

Fixture phải dùng source/index/graph thật:

```text
Rust source fixture
  -> ParserRegistry
  -> replace_file
  -> reconcile_project/process_reconciliation_once
  -> published graph rows
  -> CodeSearchTool include_related
```

Case bắt buộc:

```text
1. resolved Rust module/import relation xuất hiện trong related.
2. resolved call relation xuất hiện khi target evidence đủ.
3. ambiguous register relation vẫn là ambiguous.
4. unresolved relation có reason thật.
5. stale target không xuất hiện trong exact related.
6. target checksum/version được trả.
7. project B không xuất hiện trong project A.
8. nhiều edge tới cùng target được deduplicate đúng.
```

Không dùng ví dụ conceptual thay cho row database thật. Nếu fixture không tạo được resolved edge thật, phải ghi `DEFERRED`, không đánh dấu PASS.

### 11.3. Candidate evidence test

Tạo fixture có nhiều target phù hợp và xác nhận:

```text
code_index_edge_candidates có nhiều rows
related debug trả candidates
resolution_status = ambiguous
không chọn candidate đầu tiên làm resolved
```

### 11.4. Watcher/index revision test

```text
source thay đổi
index_version tăng
old graph edge stale hoặc bị thay thế
reconciliation publish revision mới
search không trả graph edge cũ như current
```

### 11.5. CLI JSON test

```text
--include-related --json trả JSON hợp lệ
related[].resolution_status tồn tại
stdout không chứa text log ngoài JSON
```

## 12. Release gates Phase 2

### PASS foundation

```text
[ ] include_related dùng cùng CodeSearchTool
[ ] repository query có project scope
[ ] resolved/current relation trả đúng target
[ ] relation status/reason/method/confidence được giữ
[ ] checksum/version evidence được trả
[ ] ambiguous không bị chọn thành exact
[ ] unresolved không bị đoán target
[ ] stale không bị trả current
[ ] candidate evidence có thể audit
[ ] cross-project isolation PASS
[ ] deterministic ordering PASS
[ ] Rust production-path fixture PASS
```

### BLOCKED

```text
- graph expansion query không bind project_id;
- target path do tool tự tạo;
- ambiguous edge được trả như resolved;
- unresolved edge được resolve bằng tên global;
- stale edge không bị nhận diện;
- checksum/version bị bỏ qua;
- relation status bị thay bằng score;
- chỉ có parser smoke, không có database graph evidence;
- Phase 2 làm thay đổi hoặc enqueue index job;
- LLM tạo relation/path.
```

## 13. Thứ tự triển khai

```text
1. Chốt schema/field mapping của từng graph relation từ migration và code hiện tại.
2. Chốt SearchResponse/RelatedResult backward-compatible.
3. Implement repository query cho resolved/current imports và dependencies.
4. Implement repository query cho calls và references.
5. Implement expansion từ seed file/symbol.
6. Thêm status/reason/checksum/version evidence.
7. Thêm deterministic related ranking/deduplication.
8. Thêm CLI options và formatter.
9. Thêm Rust production-path graph fixture.
10. Thêm ambiguous/unresolved/stale candidate tests.
11. Thêm watcher revision regression.
12. Chạy toàn bộ test và viết `phase-2-rp.md`.
```

HTTP endpoint chỉ triển khai sau khi tool/CLI Phase 2 pass. HTTP không được tạo graph logic riêng.

## 14. Handoff sang Phase 3

Chỉ xem xét Phase 3 sau khi Phase 2 đạt release gates:

```text
- HTTP search API nếu còn cần;
- full-text projection nếu query performance cần;
- cross-language semantic resolution khi có fixture thật;
- optional local embedding/query expansion;
- optional LLM chỉ để tạo terms/filter, không tạo evidence.
```

Mọi Phase 3 enhancement vẫn phải fallback về Phase 1 keyword search và Phase 2 graph evidence.

## 15. Kết luận

Phase 2 của ForgeRust là **verified graph expansion**, không phải suy luận quan hệ.

Kiến trúc đích:

```text
Phase 1 indexed search
  -> seed files/symbols
  -> project-scoped graph rows
  -> current/resolved publication guard
  -> related files/symbols
  -> resolution status/reason
  -> checksum/version evidence
```

Điều kiện quan trọng nhất:

```text
Dùng đúng code/index/database ForgeRust.
Không tự suy ra relation từ tên giống nhau.
Không biến ambiguous/unresolved/stale thành resolved.
Không đánh dấu semantic support cho ngôn ngữ chưa có production-path evidence.
```
