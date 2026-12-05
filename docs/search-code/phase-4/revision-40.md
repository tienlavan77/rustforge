# Giai đoạn 4 — Revision 40
## Kế hoạch code Phần 3 và Phần 4

> Ngày: 2026-12-03
>
> Phạm vi: triển khai tiếp **Phần 3 — scale baseline/query-plan evidence** và **Phần 4 — cursor pagination/cache** của Phase 4.
>
> Tạm gác hoàn toàn **Phần 5 — semantic extensions** gồm embedding, LLM query expansion và cross-language semantic work. Không thêm dependency model, LLM, embedding, MCP hoặc semantic resolver trong R40.

## 1. Xác nhận cấu trúc Phase 4

Phase 4 gồm năm phần:

```text
1. Live graph revision E2E
2. Tests relation semantics
3. Scale baseline và query-plan evidence
4. Cursor pagination và cache
5. Semantic extensions: embedding/LLM/cross-language
```

Trạng thái hiện tại:

```text
Phần 1: PASS theo verified in-process/domain scope
Phần 2: PASS theo verified in-process/domain scope
Phần 3: CHƯA hoàn tất
Phần 4: CHƯA triển khai production
Phần 5: TẠM GÁC — không code trong R40
```

Release contract của phần 1–2 phải được bảo vệ:

```text
project_id isolation
FileService boundary
explicit evidence-backed relation resolution
checksum/index_version/graph_version guards
stale/ambiguous/unresolved/deleted filtering
worker complete sau transaction commit
retry idempotency
CLI/HTTP shared domain search path
```

## 2. Mục tiêu R40

### Phần 3 — Scale baseline/query-plan

Tạo workload đại diện và đo được:

```text
p50/p95/p99 latency
error/timeout rate
result count
related count
rows examined hoặc EXPLAIN evidence
cold/warm behavior
bounded concurrent behavior
```

Không được kết luận FULLTEXT, projection hoặc query rewrite chỉ từ dự đoán. Mọi thay đổi query phải có trước/sau evidence.

### Phần 4 — Cursor/cache

Chỉ thêm cursor và cache sau khi:

1. baseline Phần 3 đã được ghi nhận;
2. có degradation hoặc requirement chứng minh top-N hiện tại chưa đủ;
3. đã chốt cursor ordering và cache invalidation contract;
4. không làm mất project scope, authorization, publication hoặc stale guards.

Nếu baseline vẫn đáp ứng contract, kết quả hợp lệ là:

```text
cursor: DEFERRED — top-N bounded contract vẫn đủ
cache: DEFERRED — chưa có requirement hoặc measured bottleneck
```

Không code để tạo capability giả.

## 3. Phase 3A — Scale baseline implementation

### 3.1 Audit code path trước khi sửa

Đọc và giữ source of truth:

```text
src/modules/tools/code_search.rs
src/modules/code_index/search_repository.rs
src/modules/projects/search_handler.rs
src/cli/commands/project.rs
tests/search_code.rs
tests/search_api.rs
tests/search_benchmark.rs
```

Không thêm SQL vào HTTP handler hoặc CLI. Benchmark có thể gọi shared `code_search::search`, nhưng mọi seed/index fixture phải tách rõ với production query path.

### 3.2 Sửa benchmark fixture

Mở rộng `tests/search_benchmark.rs` từ fixture 20 file lên workload có kích thước cấu hình được:

```text
SEARCH_BENCHMARK_FILES=...
SEARCH_BENCHMARK_SYMBOLS_PER_FILE=...
SEARCH_BENCHMARK_REPETITIONS=...
SEARCH_BENCHMARK_CONCURRENCY=...
```

Nếu environment variable không có, dùng default nhỏ cho local smoke test. Benchmark không được mặc định tạo workload quá lớn gây DoS môi trường CI.

Fixture cần có distribution thực tế hơn:

```text
nhiều directory/path prefix
nhiều language/kind
exact symbol và symbol gần giống
Vietnamese alias
file không match
file có relation
ambiguous candidate
project A và project B để kiểm tra isolation
```

Mọi query seed, update và cleanup bind `project_id`. Không dùng tên project hoặc path để suy luận relation.

### 3.3 Ma trận workload bắt buộc

Đo tối thiểu các case:

```text
exact_symbol
vietnamese_alias
path_prefix
language_filter
kind_filter
combined_filters
empty_result
large_project
include_related_false
include_related_true
relation_imports
relation_tests
ambiguous_candidate_debug
```

Mỗi case phải ghi fingerprint cấu hình, không ghi source content hoặc secret.

### 3.4 Thống kê latency đúng

Không gọi 10 mẫu là p99 đáng tin. Benchmark phải:

- có warm-up samples riêng;
- chạy số repetitions cấu hình được;
- tính p50/p95/p99 từ samples sau warm-up;
- ghi min/max và timeout/error count;
- ghi result/related counts;
- không trộn cold và warm samples trong cùng một percentile.

Output deterministic về field order và case order:

```text
case
mode=cold|warm|concurrent
samples
p50_us
p95_us
p99_us
min_us
max_us
errors
timeouts
results
related
```

Không log query raw nếu có nguy cơ chứa dữ liệu nhạy cảm; dùng case label và fingerprint.

### 3.5 Cold/warm/concurrent modes

#### Cold

- tạo pool/connection mới hoặc clear đúng cache boundary đã xác định;
- ghi rõ cold mode không đồng nghĩa với xóa database buffer pool nếu không kiểm soát được;
- không claim cold database evidence nếu chỉ tạo `Instant` mới.

#### Warm

- warm-up trước khi lấy samples;
- giữ cùng fixture và publication revision;
- ghi pool/concurrency configuration.

#### Concurrent

- dùng bounded Tokio concurrency;
- không spawn vô hạn task;
- mỗi task dùng project-scoped request;
- ghi total requests, concurrency, errors và timeout rate;
- không biến benchmark thành production load test không giới hạn.

### 3.6 Query-plan evidence

Thêm một benchmark/audit command hoặc test-only helper để chạy `EXPLAIN`/`EXPLAIN ANALYZE` phù hợp với MariaDB version đã dùng trong CI.

Bắt buộc:

```text
ghi query shape, không ghi secret
ghi table/index/access type
ghi rows estimate hoặc rows examined nếu database cung cấp
ghi filesort/temporary nếu có
ghi relation query plan riêng khi include_related=true
```

Không sửa query hoặc thêm index chỉ vì một field `rows` đơn lẻ. Chỉ đề xuất optimization khi:

```text
workload representative
latency degradation measurable
query plan chỉ rõ bottleneck
correctness guards vẫn giữ nguyên
```

### 3.7 Deliverable Phần 3

Tạo report riêng sau khi chạy benchmark:

```text
docs/search-code/phase-4/revision-40-3-rp.md
```

Report phải có:

```text
commit
benchmark command
fixture size/distribution
DB/runtime version
cold/warm/concurrent methodology
p50/p95/p99
errors/timeouts
EXPLAIN evidence
bottleneck decision
FULLTEXT/projection decision
```

Kết quả có thể là:

```text
PASS — baseline recorded, no optimization needed
PARTIAL — baseline recorded, query bottleneck identified
DEFERRED — workload/requirement insufficient
BLOCKED — environment cannot produce trustworthy evidence
```

## 4. Phase 3B — Cursor pagination design và implementation

### 4.1 Gate trước khi code cursor

Chỉ code cursor nếu report Phần 3 hoặc product requirement chứng minh:

```text
top-N bounded response không đủ
hoặc
pagination requirement đã được chấp nhận
```

Nếu chưa có gate này, ghi cursor `DEFERRED` và không thêm request/response field speculative.

### 4.2 Cursor contract

Cursor phải encode hoặc bind đầy đủ:

```text
project_id
normalized query terms
language
path_prefix
kind
relation
include_related
related_limit
include_non_resolved
authorization scope
sort contract
last score
last path
last symbol_key
expiry nếu có
index_version
graph_version
graph_index_version
resolver_version
```

Không dùng cursor chỉ chứa offset. Offset pagination có thể skip/duplicate khi rows thay đổi và không chứng minh revision consistency.

Cursor phải:

- opaque với client;
- có version/schema version;
- validate signature hoặc integrity protection;
- từ chối cursor sai project/query/filter/sort;
- từ chối cursor hết hạn hoặc revision không còn tương thích nếu contract yêu cầu;
- không chứa secret hoặc raw source content;
- có giới hạn kích thước decode.

### 4.3 Stable ordering

Shared domain search phải có total ordering ổn định:

```text
score DESC
path ASC
symbol_key ASC NULLS FIRST/LAST theo contract cố định
stable final identifier ASC nếu cần
```

Cursor predicate phải khớp chính xác ordering. Không triển khai cursor ở HTTP adapter riêng; `SearchRequest` và `SearchResponse` domain phải mang cùng semantic cho CLI/HTTP.

Cần test:

```text
page 1 + page 2 không duplicate
không mất row giữa pages
same request + same revision cho kết quả lặp lại
cursor khác project bị từ chối
cursor khác query/filter bị từ chối
cursor invalid/tampered bị từ chối
revision đổi xử lý đúng theo contract
```

### 4.4 Response contract

Chỉ thêm field có evidence/contract:

```text
next_cursor: Option<String>
has_more: bool
```

Không đổi ý nghĩa `limit`, `related_limit`, `results`, `related` hiện tại nếu không có compatibility plan. Related expansion vẫn bounded riêng cho từng seed.

### 4.5 Cursor acceptance

Cursor chỉ PASS khi có:

```text
production shared-domain implementation
CLI/HTTP parity
stable ordering tests
no duplicate/missing rows tests
project/filter/query binding tests
invalid/tampered/revision mismatch tests
bounded cursor size and decode behavior
```

## 5. Phase 3C — Cache design và implementation

### 5.1 Gate trước khi code cache

Chỉ code cache khi có:

```text
measured query bottleneck
hoặc product latency/throughput requirement
hoặc explicit cache requirement
```

Không cache vì benchmark nhỏ hoặc vì dự đoán database chậm.

### 5.2 Cache key

Cache key phải bao gồm toàn bộ semantic input:

```text
project_id
normalized query
language
path_prefix
kind
limit
include_related
relation
related_limit
include_non_resolved
authorization scope
index_version
graph_version
graph_index_version
resolver_version
cache schema version
```

Không dùng raw URL thiếu project/authorization fingerprint. Không dùng global cache key cho các project khác nhau.

### 5.3 Cache value và safety

Cache value phải là domain `SearchResponse` hoặc một representation tương đương có đầy đủ evidence:

```text
project_id
index_version
graph_version
resolver_version
results
related evidence
```

Trước khi trả cache hit phải kiểm tra:

```text
project scope
authorization scope
current index/publication revision
resolver version
expiry/TTL
```

Cache hit không được bypass `SearchRepository` current/stale/delete guards nếu value chưa được chứng minh revision-safe.

### 5.4 Invalidation

Invalidation phải xảy ra hoặc cache phải tự miss khi:

```text
file checksum/index version đổi
graph publication đổi
resolver version đổi
permission/authorization scope đổi
cache schema đổi
TTL hết hạn
```

Ưu tiên versioned key/cache miss trước global invalidation. Không thêm invalidation hook production nếu chưa có test chứng minh mutation path.

### 5.5 Cache implementation boundary

Cache phải nằm dưới shared domain search path hoặc trong một domain service dùng chung:

```text
CLI -> shared search service -> cache/current search repository
HTTP -> shared search service -> cache/current search repository
```

Không đặt cache riêng trong HTTP handler. Không để CLI và HTTP có cache semantics khác nhau.

Cache backend có thể bắt đầu bằng bounded in-memory cache chỉ khi contract chấp nhận:

```text
bounded entry count/bytes
bounded TTL
bounded key/value size
explicit eviction
no secret/source leakage in logs
```

Nếu dùng distributed cache, cần thêm authorization, serialization, namespace và operational evidence riêng; không thêm dependency chỉ để thử nghiệm.

### 5.6 Cache acceptance

Cache chỉ PASS khi có test:

```text
same request + same revision -> cache hit
project A không nhận cache của project B
query/filter/limit khác -> cache miss
index version đổi -> miss
graph publication đổi -> miss
resolver version đổi -> miss
permission scope đổi -> miss
TTL/size bound hoạt động
stale/deleted relation không trở thành current từ cache
CLI/HTTP parity
```

## 6. Thứ tự triển khai code

Không triển khai cursor và cache song song ngay từ đầu. Thứ tự bắt buộc:

```text
1. Freeze phần 1–2 contract và tạo baseline commit.
2. Cải thiện benchmark fixture/methodology.
3. Chạy scale baseline cold/warm/concurrent.
4. Thu thập EXPLAIN/query-plan evidence.
5. Viết revision-40-3-rp.md và quyết định optimization.
6. Nếu có gate hợp lệ, thiết kế domain cursor contract.
7. Implement cursor trong shared search path.
8. Chạy cursor ordering/invalid/revision/parity tests.
9. Nếu có cache gate hợp lệ, chốt cache key/value/invalidation contract.
10. Implement cache dưới shared domain path.
11. Chạy cache isolation/invalidation/stale/parity tests.
12. Chạy local validation và remote CI exact SHA.
13. Viết report riêng cho Phần 3 và Phần 4.
```

Nếu bước 3 không chứng minh bottleneck và không có product requirement:

```text
Phần 3: PASS — baseline recorded
Cursor: DEFERRED
Cache: DEFERRED
```

Đó là kết quả hợp lệ, không phải failure.

## 7. Validation bắt buộc

### Trước mọi thay đổi

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

### Khi benchmark thay đổi

```bash
cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1
```

Report phải phân biệt benchmark output với test PASS; latency output không tự là capability PASS.

### Khi cursor thay đổi

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

### Khi cache thay đổi

Ngoài search/API suite, phải chạy worker/revision tests vì invalidation phụ thuộc index/publication:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
cargo test --test worker_watcher --no-fail-fast -- --nocapture --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
./scripts/validate-search-phase3.sh
```

Nếu thay đổi production code, cần remote CI evidence khớp exact commit SHA. Không tính ignored test là PASS.

## 8. Review gates theo ForgeRust skills

### Must fix

- cache/cursor bỏ qua `project_id` hoặc authorization scope;
- cursor chấp nhận filter/query khác với request tạo cursor;
- cache trả stale/deleted/ambiguous relation như current;
- cache hit bypass checksum/version/publication guards;
- ordering không deterministic gây duplicate/missing page;
- unbounded benchmark concurrency/cache memory/cursor decode;
- query optimization làm mất relation hoặc project guard;
- benchmark/report log secret hoặc source content nhạy cảm;
- thêm SQL riêng trong CLI/HTTP adapter.

### Should fix

- percentile không tách cold/warm;
- benchmark fixture không đại diện nhưng claim SLO;
- cache invalidation không test theo mutation path;
- response field không có contract;
- test chỉ assert latency mà không assert correctness/parity.

### Consider

- benchmark output khó parse hoặc không có schema;
- thiếu bilingual documentation cho code touched;
- cache metrics thiếu nhưng chưa có observability requirement;
- query plan report chưa ghi rõ DB version/methodology.

## 9. Tạm gác Phần 5

R40 không code:

```text
embedding
LLM query expansion
cross-language semantic resolution
MCP semantic adapter
```

Không thêm dependency hoặc schema cho các phần trên. Chỉ mở lại sau khi Phần 3–4 có contract ổn định và có product/privacy/model requirement riêng.

## 10. Deliverables R40

```text
docs/search-code/phase-4/revision-40.md
  -> kế hoạch code Phần 3 và Phần 4

docs/search-code/phase-4/revision-40-3-rp.md
  -> scale/query-plan evidence report

docs/search-code/phase-4/revision-40-4-rp.md
  -> cursor/cache implementation and acceptance report
```

Không ghi `revision-40-4-rp.md` là PASS nếu cursor/cache được deferred theo gate. Report phải ghi chính xác:

```text
implemented
verified
deferred
blocked
not opened
```

## 11. Quyết định R40

```text
R40: IMPLEMENTATION PLAN — PHASE 4 PART 3 AND PART 4
Part 3: scale/query-plan baseline first
Part 4: cursor/cache only after requirement or measured degradation
Part 5: embedding/LLM/cross-language temporarily deferred
```
