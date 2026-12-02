# R3 — Kiểm tra nghiệm thu Phase 2 Verified Graph Expansion

> Ngày kiểm tra: 2026-12-01
>
> Tài liệu đối chiếu: `docs/search-code/phase-2-rp.md`, `docs/search-code/plan-2.md`, code hiện tại và test report.
>
> Kết luận: **PHASE 2 CODE IMPLEMENTED / ACCEPTANCE PARTIAL / CHƯA PRODUCTION COMPLETE**

## 1. Kết luận tổng quát

Phase 2 đã có code verified graph expansion và đã nối vào search request/CLI. Tuy nhiên evidence nghiệm thu chưa đủ để đánh dấu Phase 2 hoàn tất.

Trạng thái chính xác:

```text
Phase 1 search foundation: PASS
Phase 1 database scope/stale/ranking regression: PASS
Phase 2 graph expansion code: IMPLEMENTED
Phase 2 relation query: IMPLEMENTED
Phase 2 production-path graph fixture: THIẾU
Phase 2 related assertion: THIẾU
Phase 2 acceptance: PARTIAL
HTTP search API: DEFERRED
```

Điểm quan trọng: code có thể compile và test tổng thể pass, nhưng hiện chưa chứng minh được một `resolved` related edge thật sự đi xuyên qua production indexing → reconciliation → search expansion.

## 2. Phần đã đạt

### 2.1. Contract Phase 2 đã mở rộng

`SearchRequest` đã có:

```text
include_related
relation
related_limit
include_non_resolved
```

`RelatedResult` giữ được evidence cần thiết:

```text
relation
source path/symbol
target path/symbol
resolution_status
resolution_reason
resolution_method
confidence
source_sha256
target_sha256
index_version
graph_version
```

Đây là contract phù hợp với mục tiêu grounded graph search.

### 2.2. Repository đã có graph lookup

Đã thêm:

```text
SearchRepository::fetch_related()
```

Graph expansion đọc các bảng thật:

```text
code_index_imports
code_index_dependencies
code_index_calls
code_index_references
```

Không có bằng chứng cho thấy search tự tạo path hoặc tự dựng relation từ tên symbol.

### 2.3. Default policy đúng hướng an toàn

Mặc định chỉ trả edge:

```text
resolution_status = resolved
is_broken = false
```

Khi bật `include_non_resolved`, debug có thể giữ:

```text
ambiguous
unresolved
stale
```

Đây là chính sách đúng: status không được thay bằng điểm score và edge không được nâng cấp từ ambiguous/unresolved thành resolved.

### 2.4. Project scope được giữ

Báo cáo xác nhận related results vẫn giới hạn project và có giới hạn số lượng. Đây là release gate bắt buộc, nhưng cần thêm assertion integration riêng để chứng minh runtime behavior.

### 2.5. CLI đã expose Phase 2 options

CLI đã có:

```text
--include-related
--relation
--related-limit
--include-non-resolved
```

Ví dụ:

```bash
forgerust project search \
  --project-id 10 \
  --query "đăng ký user" \
  --include-related \
  --relation calls \
  --related-limit 10
```

## 3. Các thiếu sót phải xử lý

## 3.1. Thiếu fixture production-path cho resolved edge — P0

Đây là thiếu sót lớn nhất.

Báo cáo ghi rõ chưa có fixture chứng minh related resolved edge trên Rust fixture đầy đủ. Vì vậy chưa chứng minh được flow:

```text
Rust source fixture
  -> ParserRegistry
  -> replace_file
  -> graph candidate rows
  -> reconciliation
  -> resolved graph row
  -> SearchRepository::fetch_related()
  -> RelatedResult
```

Cần thêm fixture thực tế đi qua parser/index/reconciliation, không insert trực tiếp result cuối cùng.

Fixture phải có tối thiểu:

```text
source file A có import/call rõ ràng tới source file B
A và B được index cùng project
reconciliation publish resolved edge
search seed A
include_related trả B
status = resolved
is_broken = false
checksum target khớp code_index_files
index_version/graph_version có evidence thật
```

Nếu resolver hiện tại không thể tạo resolved edge cho một quan hệ cụ thể, phải ghi relation đó `DEFERRED`, không đánh dấu PASS bằng mock row.

## 3.2. `tests/search_code.rs` chưa assert `include_related` — P0

Test search hiện vẫn chủ yếu chứng minh Phase 1. Cần thêm assertion:

```text
include_related = true
related không rỗng với fixture resolved
related path đúng target thật
relation đúng loại
resolution_status = resolved
```

Cần thêm negative assertions:

```text
include_related = false -> related rỗng
related_limit được tôn trọng
relation filter chỉ trả relation được chọn
```

## 3.3. Chưa chứng minh candidate debug từ `code_index_edge_candidates` — P1

Báo cáo nêu chưa có candidate debug API/CLI chi tiết. Kế hoạch Phase 2 yêu cầu ambiguous phải giữ reason và candidate evidence.

Cần kiểm tra:

```text
ambiguous edge có nhiều candidate rows
include_non_resolved = true
related status = ambiguous
reason = multiple_matching_targets
candidate path/symbol snapshot không bị chọn thành resolved
```

Nếu Phase 2 chưa expose candidate list trong `RelatedResult`, có thể ghi candidates ở field riêng:

```rust
pub candidates: Vec<RelatedCandidate>
```

hoặc đánh dấu candidate detail là Phase 2.1, nhưng phải ghi rõ trong acceptance scope.

## 3.4. Chưa có watcher revision regression cho stale related — P1

Cần test source change thật:

```text
1. Index và publish graph revision N.
2. Search trả related edge current.
3. Sửa target source.
4. Watcher enqueue job mới.
5. Worker index revision mới.
6. Graph reconciliation tạo/publish revision mới.
7. Edge cũ không còn được trả như current.
```

Test phải kiểm tra checksum/version, không chỉ kiểm tra số lượng rows.

Không được coi `cargo test` tổng thể pass là bằng chứng watcher stale behavior đã pass nếu chưa có test case riêng.

## 3.5. Chưa kiểm tra đầy đủ `graph_version` và publication guard — P0/P1

Related query phải chứng minh các điều kiện đã nêu trong plan:

```text
project_id đúng
resolution_status = resolved
is_broken = false
edge.index_version = metadata.index_version
resolver_version khớp metadata.resolver_version
metadata.status = ready
metadata.graph_index_version = metadata.index_version
```

Báo cáo hiện chỉ nói relation lấy từ graph row đã reconcile, nhưng chưa liệt kê assertion cho từng guard.

Cần thêm test mutation:

```text
metadata.status = stale -> không trả exact related
edge index_version cũ -> không trả exact related
resolver_version khác -> không trả exact related
is_broken = true -> không trả exact related
```

## 3.6. Chưa xác nhận relation direction và seed semantics

Cần tài liệu hóa/test rõ:

```text
imports/dependencies: source_file_id -> target_file_id
calls/references: source_file_id -> target_symbol_id
```

Nếu seed là symbol thay vì file, phải xác định bằng code/database thật:

```text
- lọc caller_symbol_id/target_symbol_id;
- hay mở rộng từ file chứa symbol.
```

Không được chọn behavior bằng heuristic.

Cần test:

```text
seed symbol A
related target đúng theo relation direction
không trả nhầm reverse edge
```

## 3.7. Chưa có test deterministic deduplication/ranking

Plan Phase 2 yêu cầu related result deterministic. Cần thêm test:

```text
nhiều edge cùng source-target
related được deduplicate đúng
nhiều relation khác nhau được giữ riêng
related_limit ổn định
path/symbol/relation tie-breaker ổn định
```

Không được phụ thuộc vào thứ tự tự nhiên của MariaDB.

## 3.8. Chưa có CLI JSON integration smoke test Phase 2

CLI đã có options, nhưng cần chạy command thật với database fixture và parse stdout:

```text
--include-related --json
stdout là JSON hợp lệ
related[].resolution_status tồn tại
graph evidence fields tồn tại
không có text log trộn vào stdout
```

`--help` PASS chỉ chứng minh Clap parse option, chưa chứng minh query/formatter runtime.

## 3.9. HTTP vẫn deferred

Không phải blocker cho graph tool/CLI nếu release scope ghi rõ:

```text
Phase 2 CLI/tool acceptance: có thể nghiệm thu độc lập.
HTTP adapter: Phase 2.1 hoặc milestone riêng.
```

Nếu product requirement bắt buộc HTTP thì Phase 2 production vẫn pending cho tới khi endpoint có authentication và gọi chung `CodeSearchTool`.

## 4. Chính sách không được thay đổi

Các nguyên tắc sau phải giữ nguyên:

```text
- Không suy ra relation từ tên file/symbol.
- Không dùng global symbol name để resolve target.
- Không biến ambiguous thành resolved.
- Không biến unresolved thành resolved.
- Không trả stale như current.
- Không bỏ project_id khỏi bất kỳ graph query nào.
- Không tự enqueue/rebuild/mutate index từ search.
- Không dùng LLM/embedding để tạo path hoặc relation.
- Không đánh dấu semantic support cho ngôn ngữ chỉ mới parser-smoke.
```

## 5. Thứ tự sửa đề xuất

### P0 — bắt buộc trước Phase 2 acceptance

```text
1. Tạo Rust production-path fixture có resolved edge thật.
2. Thêm assertion include_related trong tests/search_code.rs.
3. Kiểm tra project scope và exact related target.
4. Kiểm tra publication guard/status/version.
5. Kiểm tra target checksum evidence.
```

### P1 — hoàn thiện graph evidence

```text
6. Thêm ambiguous candidate fixture.
7. Thêm watcher revision/stale related test.
8. Thêm relation direction và seed symbol test.
9. Thêm deduplication/ranking deterministic test.
10. Thêm CLI JSON integration smoke test.
```

### Deferred

```text
11. HTTP search endpoint.
12. Graph expansion cho relation chưa có evidence đủ.
13. JS/TS/JSX/TSX/PHP/CSS semantic graph.
14. Embedding/LLM.
```

## 6. Acceptance checklist R3

```text
[x] Phase 2 request options đã có.
[x] RelatedResult có relation/status/reason/evidence fields.
[x] Repository graph lookup đã có.
[x] Default resolved + non-broken policy đã có.
[x] include_non_resolved debug option đã có.
[x] CLI options đã có.
[x] Phase 1 regression vẫn PASS.

[ ] resolved edge production-path fixture.
[ ] tests/search_code.rs assert related result.
[ ] candidate evidence test.
[ ] stale watcher revision test.
[ ] graph publication guard mutation test.
[ ] relation direction/seed semantics test.
[ ] deterministic dedup/ranking test.
[ ] CLI JSON runtime smoke test.
[ ] quyết định HTTP scope.
```

## 7. Kết luận R3

Phase 2 đã được implement ở mức code foundation, nhưng chưa đủ bằng chứng để gọi là nghiệm thu hoàn chỉnh.

Kết luận chính xác:

```text
Phase 2 code: PASS
Phase 2 graph query: PASS ở mức implementation
Phase 2 verified relation evidence: CHƯA ĐỦ
Phase 2 acceptance: PARTIAL
Production related-file search: CHƯA RELEASE
```

Việc cần làm tiếp theo không phải mở LLM hoặc thêm language mới. Cần tạo và chạy fixture Rust production-path để chứng minh một resolved graph edge thật sự đi từ indexed source đến kết quả `related`. Sau khi P0 pass, mới hoàn thiện candidate/stale/deterministic tests và quyết định HTTP milestone.
