# Phase 3 — Product Search API và mở rộng semantic có kiểm chứng

> Ngày lập kế hoạch: 2026-12-01
>
> Tiền đề: Phase 1 search foundation đã PASS; Phase 2 graph expansion và CLI/tool acceptance đã PASS theo verified scope. `tests relation` và live graph publication sau watcher mutation vẫn DEFERRED và không được giả định là đã hoàn tất.
>
> Nguyên tắc: Phase 3 chỉ mở rộng capability trên nền Code Index/Code Graph thật của ForgeRust. Không dùng LLM để phát minh path, symbol hoặc relation.

## 1. Mục tiêu Phase 3

Phase 3 chuyển search từ CLI/tool đã kiểm chứng thành capability có thể tích hợp vào product:

```text
Human query
  -> deterministic indexed search
  -> verified graph expansion
  -> optional product API
  -> explainable JSON response
  -> authorization/project scope/audit
```

Mục tiêu chính:

```text
1. HTTP search API dùng chung CodeSearchTool.
2. Contract API ổn định và backward-compatible.
3. Authentication/authorization/project isolation đầy đủ.
4. Pagination/limit/timeout/rate limit rõ ràng.
5. Search response có checksum/index/graph publication evidence.
6. Observability và audit cho query/result status.
7. Đo hiệu năng trước khi thêm FULLTEXT projection.
8. Chuẩn bị semantic expansion cho ngôn ngữ khác chỉ khi có evidence thật.
```

## 2. Trạng thái đầu vào và điều kiện trước khi bắt đầu

### Đã có thể dùng

```text
Phase 1 keyword/human-language search
Phase 2 resolved imports/dependencies/calls/references theo verified fixtures
Candidate evidence
Project-scoped graph query
Publication/version guard
CLI JSON process smoke
Cross-project candidate isolation
Multi-relation deterministic output
```

### Chưa được coi là hoàn tất

```text
Tests relation semantics
Live watcher graph publication N -> N+1
HTTP search endpoint
Cross-language semantic graph
Embedding/LLM query expansion
```

Trước mỗi Phase 3 release, phải ghi rõ các capability còn `DEFERRED`; không đưa chúng vào API như tính năng đã verified.

## 3. Không nằm trong Phase 3 MVP

```text
- LLM tự tạo file path hoặc graph relation;
- embedding bắt buộc;
- vector database bắt buộc;
- source-content retrieval vượt FileService policy;
- mutation/index rebuild từ search request;
- authorization dựa trên một relation ambiguous;
- semantic support cho JS/TS/JSX/TSX/PHP/CSS nếu chưa có production-path evidence;
- đưa tests relation vào default nếu chưa xác minh direction/publication semantics.
```

Phase 3 MVP ưu tiên API productization, không mở rộng semantic một cách thiếu kiểm chứng.

## 4. Kiến trúc Phase 3

```text
HTTP request
  -> authentication middleware
  -> project authorization
  -> query DTO validation
  -> CodeSearchTool
       -> SearchRepository
       -> graph publication guard
       -> deterministic ranking/expansion
  -> response policy/filtering
  -> JSON response
  -> metrics/audit
```

Code boundary:

```text
src/modules/tools/code_search.rs
  - shared search orchestration

src/modules/code_index/search_repository.rs
  - database access

src/modules/code_index/model.rs hoặc search models
  - domain/index contracts

src/server/routes hoặc module API hiện có
  - HTTP route/adapter

src/server/middleware
  - authentication/authorization đã có
```

HTTP handler không được tạo SQL hoặc graph logic riêng. CLI và HTTP phải gọi chung `CodeSearchTool` để tránh hai behavior khác nhau.

## 5. HTTP API contract

### 5.1. Endpoint đề xuất

```http
GET /api/projects/{project_id}/search?q=...
```

Nếu API convention hiện tại dùng route khác, phải đối chiếu route thật trước khi code; không tạo endpoint trùng hoặc bỏ qua module routing hiện có.

### 5.2. Query parameters

```text
q                  required human query
language           optional exact language filter
path               optional relative path prefix
kind               optional symbol kind filter
limit              optional, bounded server-side
include_related    optional boolean, default false
relation           optional relation filter
related_limit     optional, bounded server-side
include_non_resolved optional debug permission-controlled flag
```

`project_id` chỉ lấy từ route parameter và authorization context. Không cho `q` hoặc query parameter khác override project scope.

### 5.3. Response

Response dùng lại `SearchResponse` đã được CLI kiểm chứng:

```json
{
  "project_id": 10,
  "query": "đăng ký user",
  "terms": ["register", "registration", "signup", "user"],
  "index_version": 3,
  "results": [
    {
      "path": "src/auth/service.rs",
      "symbol_key": "src/auth/service.rs::AuthService::register",
      "name": "register",
      "kind": "method",
      "language": "rust",
      "score": 180,
      "matched_fields": ["symbol_name", "path"],
      "sha256": "...",
      "index_version": 3,
      "status": "current",
      "related": [
        {
          "edge_id": 12,
          "relation": "import",
          "resolution_status": "resolved",
          "resolution_reason": null,
          "candidates": []
        }
      ]
    }
  ]
}
```

Không trả source bytes trong API MVP. Nếu cần source excerpt, phải có endpoint/policy riêng qua FileService và authorization riêng.

## 6. Authentication và authorization

### 6.1. Project scope

Mỗi request phải kiểm tra:

```text
user/session có quyền xem project_id
project_id tồn tại
project không bị archived/disabled theo policy hiện tại
```

Không dựa vào:

```text
path
symbol_key
target snapshot
```

để thay thế authorization.

### 6.2. Non-resolved debug data

`include_non_resolved` có thể làm lộ thông tin graph candidate và chỉ nên cho:

```text
role/permission phù hợp;
internal/debug request;
hoặc feature flag được audit.
```

Người dùng thông thường mặc định chỉ thấy exact resolved/current related.

### 6.3. Error policy

Không tiết lộ cross-project existence qua error message.

Ví dụ:

```text
project không được phép xem -> response policy thống nhất
project không tồn tại -> không suy ra từ unauthorized response
```

Đối chiếu với error convention hiện có trước khi thêm status code mới.

## 7. Request limits và reliability

MVP phải có giới hạn:

```text
query length tối đa
limit tối đa
related_limit tối đa
số relation filter hợp lệ
request timeout
```

Query không được:

```text
scan toàn bộ source filesystem;
load toàn bộ graph project khi chỉ cần top results;
mutate index;
chặn worker/indexing transaction quá lâu.
```

Nếu database query timeout:

```text
trả lỗi chuẩn hóa;
log query metadata không chứa secret;
không retry vô hạn;
không trả partial result như complete nếu contract không cho phép.
```

## 8. Pagination và kết quả lớn

Phase 3 MVP có thể dùng bounded limit trước. Nếu cần pagination:

```text
cursor dựa trên score/path/symbol_key ổn định;
không dùng offset lớn nếu benchmark cho thấy degradation;
cursor không chứa secret;
cursor bị bind project_id và query/filter fingerprint.
```

Related pagination phải tách khỏi seed pagination hoặc ghi rõ contract. Không để `limit` seed vô tình giới hạn sai related results.

## 9. Caching và revision safety

Chỉ cache khi key chứa đầy đủ:

```text
project_id
normalized query
language/path/kind filters
include_related/relation
index_version
graph_version
resolver_version
authorization scope
```

Cache result phải invalid khi:

```text
index_version đổi
graph publication version đổi
resolver version đổi
permission đổi
```

Không cache stale/ambiguous exact như current. Cache không được bỏ qua project authorization.

## 10. Observability và audit

Metrics đề xuất:

```text
code_search_requests_total
code_search_request_duration_ms
code_search_results_count
code_search_empty_results_total
code_search_related_count
code_search_stale_filtered_total
code_search_ambiguous_debug_total
code_search_db_error_total
code_search_timeout_total
```

Log structured fields:

```text
project_id
query fingerprint, không nhất thiết raw query
language/filter
limit
include_related
result count
index_version
graph_version
resolver_version
duration
status code
```

Không log:

```text
password/token
source secret
full source content không cần thiết
authorization credential
```

Audit phải phân biệt:

```text
query returned current exact
query returned debug candidate evidence
query returned empty result
query failed due to unauthorized/not found/database error
```

## 11. Performance benchmark trước FULLTEXT

Không thêm MariaDB FULLTEXT projection chỉ vì dự đoán.

Đo trước:

```text
p50/p95/p99 latency
rows scanned
seed result count
related edge count
query length distribution
cold/warm database behavior
```

Benchmark matrix:

```text
short exact symbol query
Vietnamese alias query
path-filtered query
large project query
include_related false
include_related true
ambiguous debug query
```

Chỉ cân nhắc `code_index_search` FULLTEXT projection nếu:

```text
LIKE/token query vượt latency budget;
query plan cho thấy bottleneck rõ;
projection có checksum/index/version invalidation rõ;
upsert/delete cùng transaction/revision semantics;
search response không thay đổi evidence contract.
```

## 12. Test plan Phase 3

### 12.1. HTTP contract tests

```text
GET search returns valid SearchResponse
required q validation
limit bound
invalid relation rejected
project_id from route cannot be overridden
JSON fields match CLI contract
empty result is valid
```

### 12.2. Authorization tests

```text
authorized project search PASS
unauthorized project rejected
cross-project result never leaks
include_non_resolved permission checked
candidate snapshots do not leak other project
```

### 12.3. Parity tests

Cùng fixture, cùng request semantics:

```text
CLI --json result == HTTP JSON result
same ordering
same score/matched_fields
same related status/reason
same checksum/index/graph evidence
```

Cho phép khác wrapper metadata như HTTP headers, nhưng không khác domain result.

### 12.4. Revision tests

```text
index revision changes -> old cached result invalid
published graph revision changes -> old related cache invalid
resolver version changes -> old related cache invalid
stale edge excluded from exact API
```

### 12.5. Load/timeout tests

```text
large query bounded
related expansion bounded
DB timeout handled
request cancellation does not mutate index
```

## 13. Semantic expansion roadmap sau API MVP

Chỉ bắt đầu sau HTTP/CLI parity và benchmark PASS.

### 13.1. Local semantic/embedding option

Nếu thêm embedding:

```text
embedding row gắn project_id
content_checksum
index_version
embedding_model
status
```

Source checksum đổi thì embedding stale. Embedding chỉ rerank/index candidate đã tồn tại; không tạo path/relation mới.

### 13.2. Optional LLM query expansion

Nếu thêm LLM:

```text
LLM chỉ tạo terms/filter;
SearchRepository vẫn là source of truth;
LLM không tạo path/symbol/relation evidence;
LLM unavailable -> deterministic search fallback;
model/version/expanded terms được audit;
không gửi secret/source không cần thiết.
```

LLM không được trở thành dependency bắt buộc của search API.

### 13.3. Cross-language semantic support

JS/TS/JSX/TSX/PHP/CSS chỉ được đánh dấu PASS khi có:

```text
real source fixture
parser production path
index rows thật
reconciliation rows thật
resolution status/checksum/version evidence
integration test riêng
```

Parser smoke test không đủ.

## 14. Tests relation và live graph revision

Hai capability đang deferred từ Phase 2 phải được xử lý riêng:

### Tests relation

```text
không đưa vào Phase 3 API default nếu chưa xác minh direction/publication semantics;
hoặc triển khai contract riêng sau khi schema evidence PASS.
```

### Live watcher graph revision

```text
API phải đọc publication hiện hành;
cache invalidation phải dựa index/graph version;
chỉ gọi live revision PASS khi worker/watcher/reconciliation/search flow được test end-to-end.
```

Không dùng HTTP API để che lấp thiếu sót của live graph evidence.

## 15. Thứ tự triển khai

```text
1. Đối chiếu route/auth conventions hiện có.
2. Tách HTTP DTO/adapter dùng SearchRequest/SearchResponse chung.
3. Implement authenticated GET project search.
4. Thêm validation/error/limit/timeout policy.
5. Thêm authorization và non-resolved debug policy.
6. Thêm HTTP contract/integration tests.
7. Thêm CLI/HTTP parity test.
8. Thêm metrics/audit fields.
9. Benchmark query/related expansion.
10. Đánh giá pagination/cache.
11. Chỉ thêm FULLTEXT nếu benchmark chứng minh cần.
12. Viết Phase 3 acceptance report.
13. Sau API PASS mới mở semantic/embedding/LLM optional.
```

## 16. Release gates Phase 3 MVP

### PASS

```text
HTTP route tồn tại và authenticated;
project authorization PASS;
CLI và HTTP dùng cùng CodeSearchTool;
JSON domain result parity;
project/candidate isolation PASS;
related status/reason/checksum/version evidence giữ nguyên;
limit/timeout/error policy có test;
metrics/audit không lộ secret;
benchmark có kết quả ghi nhận;
không LLM/embedding bắt buộc.
```

### PARTIAL

```text
HTTP API hoạt động nhưng pagination/cache/benchmark còn deferred;
hoặc semantic extension chưa triển khai nhưng MVP API đã PASS.
```

### BLOCKED

```text
HTTP handler có SQL/graph logic riêng;
project authorization thiếu;
CLI và HTTP trả relation khác nhau;
candidate cross-project leak;
stale edge trả như current;
API làm mutate index;
LLM tự tạo path/relation;
query không bounded;
secret bị ghi log.
```

## 17. Handoff sang Phase 4

Chỉ xem xét Phase 4 sau khi Phase 3 MVP đạt PASS:

```text
search API ổn định
parity CLI/HTTP
performance baseline
cache/version policy
auth/audit/observability
```

Phase 4 có thể xem xét:

```text
FULLTEXT projection theo benchmark
pagination/cursor nâng cao
local embeddings
optional LLM query expansion
cross-language semantic resolution
context/excerpt integration
```

Mọi Phase 4 capability vẫn phải fallback về deterministic Code Index/Graph search.

## 18. Kết luận

Phase 3 nên ưu tiên productization an toàn:

```text
verified CLI/tool
  -> authenticated HTTP API
  -> same SearchTool
  -> same graph evidence
  -> same checksum/version guards
  -> observable and bounded product capability
```

Không nhảy ngay vào LLM hoặc embedding. ForgeRust chỉ nên mở rộng semantic search sau khi API contract, authorization, parity, performance và revision safety đã được kiểm chứng trên code/index/database thật.
