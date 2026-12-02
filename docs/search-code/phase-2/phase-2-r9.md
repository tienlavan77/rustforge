# R9 — Hướng dẫn nghiệm thu tiếp theo cho Search Phase 2

> Ngày: 2026-12-01
>
> Tài liệu đối chiếu: `docs/search-code/phase-2-r8-rp.md`, `docs/search-code/phase-2-r8.md`, `docs/search-code/plan-2.md`.
>
> Kết luận R8: **CANDIDATE EVIDENCE PASS / FULL PHASE 2 ACCEPTANCE PARTIAL**.

## 1. Đánh giá R8

R8 đã đóng được phần candidate evidence quan trọng:

```text
RelatedCandidate model: PASS
candidate query từ code_index_edge_candidates: PASS
project_id + edge_type + edge_id scope: PASS
candidate ordering deterministic: PASS
ambiguous candidate production fixture: PASS
candidate không bị nâng thành resolved: PASS
resolved edge trả candidates=[]: PASS
publication/version guard: PASS
```

R8 chưa đủ để gọi full Phase 2 vì còn:

```text
calls fixture capability-specific: PARTIAL
references fixture capability-specific: PARTIAL
dependencies fixture capability-specific: PARTIAL
tests relation: DEFERRED
CLI JSON process smoke: DEFERRED
cross-project candidate negative fixture: chưa có dedicated fixture
multi-edge fixture: PARTIAL
live watcher revision: DEFERRED
```

Trạng thái chính xác:

```text
Phase 2 graph foundation: PASS
Resolved imports: PASS
Candidate evidence: PASS
Full Phase 2 CLI/tool acceptance: NOT COMPLETE
```

## 2. Mục tiêu R9

R9 phải hoàn thiện bằng chứng runtime còn thiếu, không viết lại candidate implementation đã PASS.

Ưu tiên R9:

```text
P0. CLI JSON process-level smoke test.
P0. Dedicated cross-project candidate isolation fixture.
P0. Multi-edge deterministic fixture.
P1. Calls/references/dependencies capability-specific fixtures.
P1. Quyết định chính thức cho tests relation.
P2. Live watcher revision test hoặc phân loại deferred bằng lý do kỹ thuật.
```

R9 không triển khai:

```text
HTTP search API
LLM query expansion
embedding/vector search
semantic graph JS/TS/JSX/TSX/PHP/CSS
```

## 3. P0 — CLI JSON process-level smoke test

### 3.1. Mục tiêu

R8 chỉ ghi CLI JSON deferred vì chưa chạy binary/process thật. R9 cần chứng minh command thực tế trả JSON hợp lệ.

Command mẫu:

```bash
forgerust project search \
  --project-id <fixture-project-id> \
  --query "đăng ký user" \
  --include-related \
  --relation imports \
  --related-limit 10 \
  --json
```

### 3.2. Test flow

```text
1. Tạo hoặc chọn project fixture.
2. Index source bằng production path.
3. Reconcile và publish graph.
4. Chạy binary `forgerust project search`.
5. Capture exit code, stdout và stderr riêng.
6. Parse stdout bằng JSON parser.
7. Assert response contract.
```

Không tạo một chuỗi JSON giả để test formatter. Phải chạy command thật với database fixture.

### 3.3. Assertions

```text
exit code = 0
stdout parse được JSON
stdout không có text formatter
response.project_id đúng fixture
results là array
related là array
related[].edge_id tồn tại
related[].relation tồn tại
related[].resolution_status tồn tại
related[].resolution_reason tồn tại hoặc null
related[].candidates là array
checksum/index_version/graph_version đúng contract
```

Các case bổ sung:

```text
include_related=false -> related=[]
related_limit=1 -> tối đa 1 related
relation=imports -> không trả call/reference
include_non_resolved -> giữ nguyên status/reason/candidates
empty result -> JSON hợp lệ và exit code 0
```

Nếu tracing ghi stderr, test chỉ parse stdout và không gộp hai stream.

## 4. P0 — Cross-project candidate negative fixture

R8 mới chứng minh boundary bằng code/query. R9 cần dedicated runtime fixture.

### 4.1. Fixture

Tạo hai project:

```text
Project A:
  source path/symbol giống fixture ambiguous
  candidate path/symbol A

Project B:
  source path/symbol tương tự
  candidate path/symbol B
```

Hai project phải có rows thật trong:

```text
code_index_files
code_index_symbols
code_index_edge_candidates
```

### 4.2. Test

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
snapshot path của B không xuất hiện
```

Test cả:

```text
related[]
related[].candidates[]
```

Không chấp nhận chỉ kiểm tra seed result. Candidate evidence cũng phải project-scoped.

## 5. P0 — Multi-edge deterministic fixture

### 5.1. Mục tiêu

Chứng minh related output ổn định khi có nhiều edge tới cùng target hoặc nhiều relation khác nhau.

### 5.2. Fixture

Tạo các row thật:

```text
source A --imports------> target B
source A --dependencies-> target B
source A --imports------> target C
```

Nếu schema cho phép duplicate candidate/edge, thêm duplicate để kiểm tra dedup.

### 5.3. Quy tắc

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

Ordering phải có tie-breaker đầy đủ:

```text
score DESC
path ASC
symbol_key ASC
relation ASC
edge_id ASC
```

### 5.4. Assertions

```text
same_target_different_relations_are_preserved
duplicate_edges_have_stable_output
related_limit_is_stable
repeated_query_returns_same order
MariaDB row insertion/order thay đổi không làm output thay đổi
```

Nếu `edge_id` thay đổi do fixture insert lại, test phải so sánh theo contract ổn định phù hợp; không dùng ID tự sinh làm semantic identity.

## 6. P1 — Calls capability fixture

Không dùng import fixture để đánh dấu calls PASS.

### 6.1. Production path

```text
Rust source fixture
  -> ParserRegistry
  -> replace_file
  -> code_index_calls
  -> reconciliation
  -> published graph
  -> SearchTool include_related relation=call
```

### 6.2. Assertions

```text
relation = call
source_file_id đúng
caller_symbol_id đúng nếu có
target_symbol_id đúng nếu resolved
target_symbol_key_snapshot đúng
resolution_status/reason đúng database row
source_sha256/target_sha256 đúng
index_version/graph_version đúng
```

Nếu resolver thực tế trả:

```text
unresolved + missing_type_evidence
```

thì capability phải ghi `PARTIAL` hoặc `DEFERRED`. Không ép test thành resolved.

## 7. P1 — References capability fixture

Tạo source fixture có reference target thật và chạy production indexing/reconciliation.

Kiểm tra:

```text
relation = reference
source/target mapping đúng
resolution_status/reason đúng
target symbol snapshot đúng nếu có
checksum/version đúng
```

Nếu nhiều target cùng match:

```text
status = ambiguous
reason = multiple_matching_targets
candidates giữ đủ evidence
```

Không resolve bằng global symbol name.

## 8. P1 — Dependencies capability fixture

Dependencies phải kiểm tra hướng thật:

```text
source_file_id -> target_file_id
```

Assertions:

```text
relation = dependency
target_specifier chỉ là candidate input
target_file_id chỉ được exact khi graph row resolved
target path/checksum/version đúng
```

Nếu imports và dependencies cùng target:

```text
hai relation vẫn xuất hiện riêng
không gộp mất relation kind
```

## 9. Tests relation — quyết định scope

R9 phải đưa ra quyết định rõ, không để `DEFERRED` không có lý do.

### Option A — triển khai

Chỉ chọn nếu migration/repository đã xác minh:

```text
test_file_id -> source_file_id
project_id
resolution/publication semantics
```

Sau đó tạo fixture và map vào `RelatedResult`.

### Option B — tiếp tục deferred

Được chấp nhận nếu ghi rõ:

```text
Tests relation: DEFERRED
Reason: schema direction/response semantics chưa đủ xác minh trong code hiện tại.
```

Không suy đoán direction từ tên cột và không đưa tests vào default expansion khi chưa có evidence.

## 10. Live watcher revision

R8 đã ghi deferred vì chưa dùng live worker harness. R9 cần thử một lần theo flow:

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
edge mới phản ánh target/version/checksum mới
```

Nếu harness không cho phép chạy ổn định, report phải phân biệt:

```text
repository/reconciliation stale mutation: PASS
live watcher revision: DEFERRED
```

Không gọi mutation test là live watcher integration.

## 11. Giữ nguyên policy đã PASS

R9 không được regression các policy sau:

```text
resolved exact yêu cầu publication/version guard
stale exact bị loại
ambiguous không thành resolved
unresolved không thành resolved
candidate chỉ là evidence
mọi graph/candidate query bind project_id
search không mutate index
```

`include_non_resolved` chỉ mở debug evidence, không thay đổi graph status.

## 12. Acceptance matrix R9

| Capability | R8 | Điều kiện R9 |
|---|---|---|
| Phase 1 search | PASS | Không regression |
| Resolved imports | PASS | Fixture tiếp tục PASS |
| Publication guard | PASS | Mutation tests tiếp tục PASS |
| Candidate status/reason | PASS | Giữ integration test |
| Candidate list/rank/snapshot | PASS | Giữ ambiguous fixture |
| Cross-project candidate | Scoped SQL only | Dedicated negative fixture PASS |
| Calls | PARTIAL | Fixture thật + status đúng |
| References | PARTIAL | Fixture thật + status đúng |
| Dependencies | PARTIAL | Fixture thật + direction đúng |
| Tests relation | DEFERRED | Implement hoặc deferred reason rõ |
| CLI JSON process smoke | DEFERRED | Binary process test PASS |
| Multi-edge deterministic | PARTIAL | Multi-edge fixture PASS |
| Live watcher revision | DEFERRED | Live PASS hoặc deferred rõ |
| HTTP API | DEFERRED | Ngoài scope R9 |

## 13. Thứ tự triển khai R9

```text
1. Viết CLI JSON process-level smoke test.
2. Viết cross-project candidate negative fixture.
3. Viết multi-edge deterministic fixture.
4. Viết calls capability fixture.
5. Viết references capability fixture.
6. Viết dependencies capability fixture.
7. Chốt tests relation: implement hoặc deferred có lý do.
8. Chạy live watcher revision nếu harness hỗ trợ.
9. Chạy cargo fmt/check/test toàn bộ.
10. Ghi docs/search-code/phase-2-r9-rp.md theo capability matrix.
```

## 14. Release rule R9

R9 chỉ được gọi là **Full Phase 2 CLI/tool acceptance** khi tối thiểu đạt:

```text
resolved import production fixture PASS
publication/version guard PASS
candidate evidence PASS
cross-project candidate isolation PASS
CLI JSON process smoke PASS
multi-edge deterministic fixture PASS
calls/references/dependencies được phân loại bằng fixture thật
```

Nếu calls/references/dependencies chưa thể resolved do thiếu semantic evidence, có thể kết luận:

```text
Resolved imports: PASS
Candidate evidence: PASS
Other relations: PARTIAL/DEFERRED có lý do
Full Phase 2: PARTIAL
```

Không dùng `cargo test` chung để che lấp capability-specific coverage.

## 15. Kết luận

R8 đã đóng thành công candidate evidence. R9 cần đóng các gap còn lại bằng test runtime và fixture production-path:

```text
CLI JSON process
cross-project candidate isolation
multi-edge deterministic behavior
calls/references/dependencies
formal tests-relation decision
live watcher classification
```

Nguyên tắc bắt buộc:

```text
Dùng code/index/database ForgeRust thật.
Candidate không phải resolved target.
Relation phải đến từ graph row đã reconcile.
Mỗi capability chỉ PASS khi có fixture/evidence tương ứng.
```
