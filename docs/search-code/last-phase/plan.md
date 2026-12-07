# Code Search — Last Phase Plan
## Kế hoạch xử lý các vấn đề còn tồn đọng

> Ngày: 2026-12-06
>
> Phạm vi: hoàn thiện evidence và các capability còn thiếu của ForgeRust code search.
>
> Phạm vi không bao gồm: sửa lại capability đã PASS, skill search, embedding/LLM semantic search, hoặc MCP HTTP/Streamable HTTP.

## 1. Trạng thái hiện tại

Code-search MVP hiện đã có shared domain path và đang hoạt động:

```text
CLI  -> SearchRequest -> code_search::search -> SearchResponse
HTTP -> SearchRequest -> code_search::search -> SearchResponse
```

Đã có evidence local:

```text
search_code: 16 passed, 0 failed
search_api: 5 passed, 0 failed
search_benchmark: 1 passed, 0 failed
CLI `project search --help`: PASS
CLI/HTTP domain parity: PASS
project isolation: PASS
relation/stale/checksum tests: PASS theo fixture hiện có
```

Implementation chính:

```text
src/modules/tools/code_search.rs
src/modules/code_index/search_repository.rs
src/cli/commands/project.rs
src/modules/projects/search_handler.rs
```

Trạng thái tổng hợp:

```text
MVP shared search: PASS
CLI search: PASS theo targeted evidence
HTTP search: PASS theo targeted evidence
Scale/query-plan evidence: CHƯA hoàn tất
Cursor: CHƯA triển khai
Cache: CHƯA triển khai
MCP code-search adapter: CHƯA triển khai / OUT OF SCOPE hiện tại
Overall last phase: OPEN
```

## 2. Mục tiêu của last phase

Last phase chỉ xử lý những gap có evidence hoặc product gate rõ ràng:

```text
1. Làm benchmark đủ tin cậy để quyết định scale/query optimization.
2. Thu thập EXPLAIN/query-plan evidence mà không làm lộ secret/source.
3. Đồng bộ report với implementation và test evidence hiện tại.
4. Chỉ mở cursor khi top-N bounded contract không còn đủ hoặc có requirement.
5. Chỉ mở cache khi có bottleneck đo được hoặc requirement được chấp nhận.
6. Nếu MCP code_search được yêu cầu, thiết kế adapter mỏng dùng shared domain.
```

Không được code capability chỉ để làm report có vẻ đầy đủ.

## 3. Workstream A — Benchmark và scale baseline

### 3.1. Audit trước khi sửa

Đọc và đối chiếu:

```text
src/modules/tools/code_search.rs
src/modules/code_index/search_repository.rs
src/cli/commands/project.rs
src/modules/projects/search_handler.rs
tests/search_code.rs
tests/search_api.rs
tests/search_benchmark.rs
docs/search-code/phase-4/REPORT.md
docs/search-code/phase-4/revision-40.md
```

Giữ nguyên invariant:

```text
project_id bắt buộc ở mọi query
query không mutate index
limit/related_limit/concurrency đều bounded
CLI và HTTP dùng chung SearchRequest/domain search
current/stale/publication/checksum guards không bị bỏ
```

### 3.2. Nâng chất lượng fixture

Mở rộng `tests/search_benchmark.rs` theo cấu hình bounded:

```text
SEARCH_BENCHMARK_FILES
SEARCH_BENCHMARK_SYMBOLS_PER_FILE
SEARCH_BENCHMARK_REPETITIONS
SEARCH_BENCHMARK_CONCURRENCY
```

Default local phải nhỏ và an toàn cho CI. Fixture cần bao gồm:

```text
nhiều path prefix
nhiều language/kind
exact và near-match symbol
Vietnamese alias
empty result
related result
ambiguous candidate
project A và project B để xác minh isolation
```

Mọi seed/update/cleanup phải bind `project_id`. Không dùng tên/path để suy luận project hoặc relation.

### 3.3. Ma trận workload

Tối thiểu đo các case:

```text
exact_symbol
vietnamese_alias
path_prefix
language_filter
kind_filter
combined_filters
empty_result
include_related_false
include_related_true
relation_imports
relation_tests
ambiguous_candidate_debug
```

Mỗi case phải ghi label/fingerprint cấu hình, không ghi raw source, credential, DATABASE_URL hoặc query nhạy cảm.

### 3.4. Methodology

Tách rõ:

```text
warm-up samples
cold mode nếu cold boundary thực sự kiểm soát được
warm mode
bounded concurrent mode
```

Không gọi một tập 10 mẫu là p99 production evidence. Report phải ghi:

```text
samples
p50/p95/p99
min/max
errors/timeouts
result count
related count
fixture size/distribution
pool/concurrency configuration
MariaDB/runtime version
```

Nếu không kiểm soát được database buffer pool thì không được gọi kết quả là cold database evidence; chỉ ghi process/pool cold.

### 3.5. Deliverable

Benchmark evidence hiện có tại:

```text
docs/search-code/last-phase/benchmark-report.md
```

`report.md` vẫn là báo cáo tổng hợp/source-of-truth cho last phase và phải tham chiếu benchmark report này. Không tạo thêm benchmark report mới.

Benchmark report và report chính phải tách rõ:

```text
benchmark command/configuration
fixture size/distribution
samples/percentiles
errors/timeouts
result/related counts
methodology limitations
benchmark status
```

Kết luận chỉ được là một trong:

```text
PASS — baseline đủ tin cậy, chưa cần tối ưu
PARTIAL — baseline có nhưng còn thiếu một phần methodology
BLOCKED — môi trường không tạo được evidence đáng tin cậy
```

Benchmark output tự nó không phải proof rằng capability search đã PASS.

## 4. Workstream B — Query-plan evidence

Sau khi fixture và workload ổn định, thu thập `EXPLAIN` phù hợp với MariaDB đang dùng.

Cần ghi query shape và metadata an toàn:

```text
table/index được sử dụng
access type
rows estimate/rows examined nếu có
filesort/temporary nếu có
relation query plan riêng khi include_related=true
```

Không:

```text
log DATABASE_URL/token/password
log raw source content
sửa query/index chỉ vì một EXPLAIN đơn lẻ
bỏ project/publication/stale guards để giảm latency
```

Deliverable:

```text
docs/search-code/last-phase/query-plan-report.md
```

Decision gate:

```text
không có bottleneck đo được -> không thêm FULLTEXT/projection
có bottleneck thật -> viết proposal riêng, kèm before/after correctness evidence
```

## 5. Workstream C — Đồng bộ report và acceptance record

Cập nhật hoặc tạo report last-phase, không sửa lịch sử evidence cũ thành PASS giả.

Deliverable:

```text
docs/search-code/last-phase/report.md
```

Report phải tách rõ:

```text
implemented
verified
partial
deferred
blocked
not opened
```

Phải ghi riêng:

```text
shared domain evidence
CLI evidence
HTTP evidence
benchmark evidence
query-plan evidence
remote CI evidence nếu có exact SHA
ignored/blocked/not-run tests
```

Nếu chỉ chạy local thì không claim remote CI, production SLO hoặc vendor compatibility.

Các report phase cũ vẫn là historical evidence; không xóa hoặc rewrite nếu chưa có yêu cầu audit riêng.

## 6. Workstream D — Cursor pagination gate

Cursor chưa được code trong last phase trừ khi một trong các điều kiện sau được chứng minh:

```text
top-N bounded response không đáp ứng requirement
hoặc
product requirement pagination đã được chấp nhận
```

Nếu gate chưa mở:

```text
cursor: DEFERRED
```

Nếu gate được mở, cursor phải nằm trong shared domain path, không phải chỉ ở HTTP handler.

Contract tối thiểu phải bind:

```text
project_id
normalized query/filter
language/path/kind
relation/include_related/related_limit
authorization scope nếu có
sort contract
last score/path/symbol key
index/graph/resolver revision
cursor schema/version/integrity
```

Acceptance bắt buộc:

```text
page 1 + page 2 không duplicate/missing
ordering deterministic
cursor tampered/invalid bị reject
cursor khác project/query/filter bị reject
revision mismatch xử lý đúng contract
CLI/HTTP parity
size/decode bounded
```

Không dùng offset như cursor giả và không trả source bytes trong cursor.

## 7. Workstream E — Cache gate

Cache chỉ mở khi có:

```text
measured query bottleneck
hoặc latency/throughput requirement
hoặc explicit product requirement
```

Nếu không có gate:

```text
cache: DEFERRED
```

Nếu gate được mở, cache phải nằm dưới shared search domain:

```text
CLI  -> shared search domain -> cache/current repository
HTTP -> shared search domain -> cache/current repository
```

Cache key/value phải bind:

```text
project_id
normalized query và toàn bộ filters
limit/related options
authorization scope
index/graph/resolver revision
cache schema version
```

Acceptance bắt buộc:

```text
project A không nhận cache project B
query/filter/limit khác -> miss
index/graph/resolver revision đổi -> miss
permission scope đổi -> miss
TTL/size/entry count bounded
stale/deleted relation không thành current từ cache
CLI/HTTP parity
```

Không thêm distributed cache dependency chỉ để thử nghiệm.

## 8. Workstream F — MCP code-search adapter (optional, separate gate)

MCP code search hiện không nằm trong release chain và không được claim đã hoàn thành.

Chỉ mở workstream này khi có requirement và đã phê duyệt:

```text
MCP SDK/transport
authentication context mapping
project/session binding
error mapping
request/response serialization
parity test harness
remote CI dependency setup
```

Nếu được mở, kiến trúc bắt buộc là:

```text
MCP code_search
  -> SearchRequest
  -> shared code_search::search
  -> SearchResponse
```

Adapter không được có:

```text
SQL riêng
ranking riêng
filesystem scan
index mutation
project_id override từ request
arbitrary tool/handler execution
```

Acceptance MCP:

```text
initialize/tools/list/tools/call thật
project binding không bị override
project isolation
limit/query/relation validation parity
checksum/index/graph evidence parity
stale/ambiguous behavior parity
EOF/no-orphan
```

HTTP/Streamable HTTP MCP không thuộc kế hoạch này nếu chưa có application-server integration riêng.

## 9. Validation matrix

Trước khi kết luận last phase:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu production code thay đổi:

```text
chạy lại targeted regression
chạy full local validation
ghi exact commit SHA
chờ remote CI và đối chiếu head SHA
```

Không tính:

```text
ignored test = PASS
command chưa exit = PASS
benchmark output = capability PASS
old report = fresh evidence
```

## 10. Thứ tự thực hiện

```text
1. Freeze MVP contract và hiện trạng PASS.
2. Nâng fixture/methodology benchmark theo bounded configuration.
3. Chạy workload matrix và cập nhật `benchmark-report.md`; đồng bộ status/tóm tắt vào `report.md`.
4. Thu thập EXPLAIN/query-plan evidence.
5. Quyết định có cần FULLTEXT/projection hay không.
6. Cập nhật last-phase report với trạng thái chính xác.
7. Đánh giá cursor gate; nếu chưa đủ thì ghi DEFERRED.
8. Đánh giá cache gate; nếu chưa đủ thì ghi DEFERRED.
9. Chỉ khi có requirement riêng mới mở MCP adapter.
10. Chạy validation và remote CI exact SHA nếu có production code.
```

## 11. Không được làm

```text
không xóa hoặc mutate production data để làm test pass
không sửa skill catalog để che lỗi
không thêm SQL vào CLI/HTTP/MCP adapter
không bỏ project scope hoặc revision guards
không resolve ambiguous/unresolved relation thành exact
không đọc filesystem ngoài FileService boundary
không log secret/token/password/DATABASE_URL/raw source
không thêm embedding/LLM semantic layer trong plan này
không claim MCP code-search đã có khi chỉ có CLI/HTTP
không claim Phase 4 full PASS khi Part 3/4 chưa có evidence
```

## 12. Điều kiện đóng last phase

Last phase chỉ được đóng khi report ghi đủ từng trạng thái:

```text
benchmark/query-plan: PASS hoặc PARTIAL/BLOCKED có lý do
FULLTEXT/projection: implemented hoặc DEFERRED có evidence
cursor: implemented và verified, hoặc DEFERRED có gate chưa mở
cache: implemented và verified, hoặc DEFERRED có gate chưa mở
MCP code-search: implemented/verified, hoặc OUT OF SCOPE/NOT OPENED
CLI/HTTP regression: PASS theo fresh commands
remote CI: chỉ ghi khi exact SHA đã kiểm chứng
```

Kết luận hợp lệ hiện tại sau khi viết plan:

```text
Last phase: OPEN
MVP CLI/HTTP: PASS theo targeted local evidence
Scale/query-plan: cần hoàn thiện evidence
Cursor/cache: chưa mở implementation
MCP code-search: chưa mở implementation
```
