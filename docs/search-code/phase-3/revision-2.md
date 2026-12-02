# Revision 2 — Hướng dẫn hoàn thiện nghiệm thu Phase 3

> Ngày: 2026-12-01
>
> Tài liệu đối chiếu: `docs/search-code/phase-3/revision-1-rp.md`, `docs/search-code/phase-3/revision-1.md`, `docs/search-code/phase-3/README.md`.
>
> Kết luận Revision 1: **AUTHENTICATED HTTP SEARCH MVP PASS THEO VERIFIED SCOPE / FULL PHASE 3 PARTIAL**.

## 1. Đánh giá Revision 1

Revision 1 đã đóng các gate productization quan trọng:

```text
Authenticated HTTP search: PASS
Shared CLI/HTTP CodeSearchTool: PASS
CLI/HTTP domain parity: PASS
Authentication negative: PASS
Cross-project isolation: PASS
Query/limit/relation bounds: PASS
Empty result contract: PASS
Structured observability MVP: PASS
```

Các phần còn deferred có lý do rõ:

```text
Metrics backend counters
Cursor pagination
Cache
Benchmark/FULLTEXT
Tests relation semantics
Live graph revision sau watcher
LLM/embedding
```

Trạng thái chính xác:

```text
Authenticated HTTP Search MVP: PASS theo verified scope
Full Phase 3 product acceptance: PARTIAL
```

Không cần viết lại HTTP MVP. Revision 2 chỉ bổ sung các capability khi có requirement/evidence phù hợp.

## 2. Mục tiêu Revision 2

R2 cần phân loại từng deferred item thành một trong các trạng thái:

```text
IMPLEMENTED + TESTED
DEFERRED chính thức với lý do và scope
BLOCKED nếu có dependency hoặc security gap
```

Không triển khai tất cả deferred cùng lúc. Ưu tiên theo product need:

```text
P0: security/reliability hardening
P1: benchmark và performance decision
P2: pagination/cache/metrics nếu có requirement
P3: Phase 2 deferred graph capabilities
```

## 3. P0 — Security và reliability hardening

### 3.1. Authorization scope

Revision 1 đã có missing-token và cross-project coverage. Cần xác nhận rõ middleware hiện tại đang chứng minh mức nào:

```text
Admin-only authorization: PASS
per-user project authorization: PASS chỉ khi có fixture role/project membership
per-user project authorization: DEFERRED nếu chưa có policy/database fixture
```

Không tuyên bố project authorization đầy đủ chỉ dựa trên Admin RBAC.

Test bổ sung nếu product cần per-user scope:

```text
admin có thể search project được phép
user project A không đọc project B
user không có membership bị reject
include_non_resolved bị kiểm tra permission riêng
candidate snapshot không leak project khác
```

### 3.2. Input boundary

Giữ và mở rộng test:

```text
query > 512 -> 400
query rỗng/whitespace -> 400
limit = 0 -> 400
limit > 50 -> 400
related_limit > 50 -> 400
relation không whitelist -> 400
path traversal/absolute path filter -> 400
```

Error response phải theo convention HTTP hiện tại và không lộ thông tin project trái phép.

### 3.3. Timeout/cancellation

10-second timeout không nên chỉ là implementation claim. Nếu test harness hỗ trợ, thêm controlled test:

```text
database/search chậm hơn timeout
HTTP trả timeout error chuẩn hóa
request cancellation không mutate index
không retry vô hạn
worker/index transaction không bị rollback sai do request read
```

Nếu chưa tạo được controlled slow query, report ghi:

```text
timeout bound: PASS implementation
runtime timeout injection: DEFERRED
```

## 4. P1 — Benchmark trước khi quyết định FULLTEXT

Không thêm FULLTEXT projection trước khi đo.

### 4.1. Benchmark matrix

Chạy trên fixture nhỏ và project lớn nếu có:

```text
exact Rust symbol query
Vietnamese alias query
path-filtered query
language-filtered query
empty result
include_related=false
include_related=true
ambiguous debug query
```

### 4.2. Metrics cần ghi

```text
p50 latency
p95 latency
p99 latency
rows scanned
result count
related count
database CPU/memory nếu có
cold-cache/warm-cache behavior
```

Kết quả phải gắn với:

```text
project size
query shape
database/schema version
index_version/graph_version nếu liên quan
```

### 4.3. Quyết định

Giữ `LIKE`/token strategy nếu latency nằm trong budget. Chỉ thêm `code_index_search` FULLTEXT projection khi:

```text
query plan cho thấy bottleneck rõ;
latency vượt budget;
projection có checksum/index/version invalidation;
upsert/delete atomic với index revision;
search evidence contract không đổi;
rollback/backfill strategy đã có.
```

Nếu chưa đủ ngưỡng đo, ghi:

```text
FULLTEXT: DEFERRED — chưa có evidence performance cần projection.
```

## 5. P1 — Metrics backend counters

Structured logs hiện là observability MVP và đã PASS theo scope. Chỉ thêm metrics backend nếu repository đã có convention.

Nếu implement, tối thiểu có:

```text
code_search_requests_total
code_search_request_duration_ms
code_search_results_count
code_search_empty_results_total
code_search_related_count
code_search_timeout_total
code_search_db_error_total
code_search_stale_filtered_total
```

Tags phải bounded:

```text
status class
relation kind
language
result state
```

Không dùng raw query, path tùy ý hoặc project ID không được policy cho phép làm cardinality không giới hạn.

Test:

```text
success increments request/result counters
400 increments validation counter nếu convention có
401/403 không ghi secret
timeout increments timeout counter
DB error increments DB error counter
```

Nếu không có telemetry backend convention:

```text
Metrics backend: DEFERRED
Structured logs: PASS MVP
```

## 6. P2 — Cursor pagination

Không thêm pagination chỉ vì danh sách có thể lớn nếu bounded top-N đáp ứng MVP.

Chỉ triển khai khi có requirement hoặc benchmark chứng minh cần.

Cursor phải chứa/được bind với:

```text
project_id
query/filter fingerprint
sort tuple
index_version
graph_version
resolver_version
authorization scope
```

Rules:

```text
cursor project khác -> reject
cursor filter khác -> reject
cursor revision cũ -> restart hoặc reject theo contract
không dùng offset lớn nếu benchmark cho thấy degradation
```

Test:

```text
page 1/page 2 không duplicate
page 2 không bỏ result
cursor tampered bị reject
cursor khác project bị reject
revision đổi invalidates cursor
```

Nếu không có requirement:

```text
Cursor pagination: DEFERRED — bounded top-N MVP đủ dùng.
```

## 7. P2 — Cache

Chưa nên thêm cache trước khi revision safety hoàn chỉnh.

Cache key tối thiểu:

```text
project_id
normalized query
language/path/kind
include_related/relation/related_limit/include_non_resolved
index_version
graph_version
resolver_version
authorization scope
```

Invalidation:

```text
index_version đổi
graph_version đổi
resolver_version đổi
permission scope đổi
```

Rules:

```text
cache không bypass authorization
cache không trả stale như current
cache không làm mất candidate status/reason
cache error không làm search fail nếu fallback an toàn
```

Test:

```text
same request same cached domain result
new index revision không dùng cache cũ
new graph revision không dùng related cache cũ
permission change không dùng cache cũ
```

Nếu chưa có requirement/benchmark:

```text
Cache: DEFERRED — không thêm speculative cache.
```

## 8. P2 — Tests relation và live graph revision

Đây là dependency chưa đóng từ Phase 2.

### Tests relation

Chỉ triển khai khi đã xác minh:

```text
test_file_id -> source_file_id direction
project_id scope
publication/version semantics
RelatedResult mapping
checksum/status policy
```

Nếu chưa xác minh:

```text
Tests relation: DEFERRED
```

Không đưa relation này vào HTTP default response như capability verified.

### Live graph revision

Chỉ đánh dấu PASS khi có end-to-end:

```text
filesystem mutation
watcher enqueue
worker index
reconciliation publish
HTTP/CLI search reads new graph publication
old edge not current
```

Nếu chỉ có repository/reconciliation mutation:

```text
repository stale mutation: PASS
live watcher graph revision: DEFERRED
```

HTTP API không che lấp thiếu live graph evidence.

## 9. CLI/HTTP parity regression

Parity đã PASS ở Revision 1 và phải giữ qua mọi thay đổi:

```text
same request fixture
same result order
same score/matched_fields
same checksum/index/graph/resolver evidence
same related status/reason/candidates
```

Các thay đổi pagination/cache/metrics không được làm domain response CLI và HTTP lệch nhau.

## 10. Acceptance matrix Revision 2

| Capability | Revision 1 | Điều kiện Revision 2 |
|---|---|---|
| Authenticated HTTP search | PASS | Không regression |
| Shared CLI/HTTP tool | PASS | Không tạo logic riêng |
| CLI/HTTP parity | PASS | Regression test pass |
| Authentication | PASS | 401/negative tests giữ nguyên |
| Project authorization | PASS theo middleware | Per-user scope được phân loại rõ |
| Bounds/error contract | PASS | Bổ sung boundary/security cases |
| Timeout | PASS implementation | Runtime injection PASS hoặc deferred rõ |
| Evidence fields | PASS | Không regression |
| Structured observability | PASS MVP | Giữ logs không lộ secret |
| Metrics backend | DEFERRED | Implement theo convention hoặc giữ deferred |
| Cursor pagination | DEFERRED | Requirement/benchmark-driven |
| Cache | DEFERRED | Revision-safe test trước khi enable |
| Benchmark/FULLTEXT | DEFERRED | Benchmark và decision report |
| Tests relation | DEFERRED | Verified semantics hoặc giữ deferred |
| Live graph revision | DEFERRED | E2E watcher/reconciliation/search hoặc giữ deferred |
| LLM/embedding | Not implemented | Ngoài MVP |

## 11. Thứ tự thực hiện Revision 2

```text
1. Chạy security/authorization/boundary regression.
2. Thêm controlled timeout test nếu harness hỗ trợ.
3. Xác minh per-user project authorization scope.
4. Chạy benchmark matrix.
5. Ghi quyết định giữ LIKE hay thêm FULLTEXT.
6. Chỉ thêm metrics backend nếu có convention/requisite.
7. Chỉ thêm cursor pagination nếu có requirement.
8. Chỉ thêm cache sau khi revision-safe design/test PASS.
9. Giữ tests relation/live graph revision ở trạng thái đúng evidence.
10. Chạy CLI/HTTP parity regression.
11. Chạy full validation.
12. Ghi `docs/search-code/phase-3/revision-2-rp.md` theo capability matrix.
```

## 12. Release decision

Revision 2 không bắt buộc phải triển khai mọi deferred capability. Có thể kết luận:

```text
Authenticated HTTP Search MVP: PASS
Phase 3 bounded product API: PASS nếu security/reliability/parity giữ PASS
Pagination/cache/metrics/FULLTEXT: DEFERRED có lý do
Tests relation/live graph: DEFERRED có evidence rõ
```

Chỉ gọi `Full Phase 3 product acceptance` khi product requirement yêu cầu và đã có evidence cho pagination/cache/metrics/benchmark cùng các dependency Phase 2.

## 13. Không triển khai speculative

```text
Không thêm FULLTEXT nếu benchmark chưa chứng minh cần.
Không thêm cache nếu chưa có invalidation/version contract.
Không thêm cursor nếu top-N bounded đủ đáp ứng.
Không thêm metrics backend nếu chưa có telemetry convention.
Không đưa Tests relation/live graph thành PASS khi thiếu evidence.
Không thêm LLM/embedding vào core API.
```

## 14. Kết luận

Revision 1 đã đạt một HTTP Search MVP có thể dùng theo verified scope. Revision 2 nên là hardening và decision milestone:

```text
security/authorization
bounds/timeout
CLI/HTTP parity regression
benchmark
metrics decision
pagination/cache decision
Phase 2 deferred dependency classification
```

Mục tiêu là phát triển có đo đạc, không mở rộng feature theo suy đoán. Code Index/Graph và publication evidence vẫn là source of truth duy nhất cho kết quả search.
