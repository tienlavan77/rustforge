# Code Search — Last Phase Revision 1
## Hướng dẫn chỉnh sửa code theo report hiện tại

> Ngày: 2026-12-06
>
> Report nguồn: `docs/search-code/last-phase/report.md`
>
> Plan nguồn: `docs/search-code/last-phase/plan.md`
>
> Trạng thái: IMPLEMENTATION GUIDANCE — chưa phải report nghiệm thu và chưa claim code đã sửa.

## 1. Mục tiêu Revision 1

Revision 1 chỉ xử lý gap còn tồn tại trong report:

```text
1. làm benchmark có cấu hình và methodology đủ rõ;
2. thu thập query-plan/EXPLAIN evidence an toàn;
3. cập nhật report bằng fresh evidence;
4. giữ cursor và cache ở trạng thái DEFERRED nếu gate chưa mở;
5. giữ MCP code-search adapter ngoài phạm vi nếu chưa có requirement/transport approval.
```

Không sửa lại các capability đã có evidence PASS nếu không phát hiện regression cụ thể.

Không biến benchmark test thành load test không giới hạn và không thêm capability speculative chỉ để tạo PASS.

## 2. Baseline phải được bảo vệ

Code hiện tại có shared path:

```text
CLI  -> SearchRequest -> modules::tools::code_search::search -> SearchResponse
HTTP -> SearchRequest -> modules::tools::code_search::search -> SearchResponse
```

Các file production chính:

```text
src/modules/tools/code_search.rs
src/modules/code_index/search_repository.rs
src/cli/commands/project.rs
src/modules/projects/search_handler.rs
```

Không được phá các invariant sau:

```text
mọi query database bind project_id
CLI/HTTP không có SQL search riêng
search không mutate index
limit và related_limit bounded
query length bounded
relation dùng allowlist
path prefix không cho traversal
current/stale/publication/checksum guards được giữ
ambiguous/unresolved/stale không được biến thành exact current
related evidence giữ project/index/graph/resolver scope
```

Evidence baseline trước khi chỉnh code:

```text
search_code: 16 passed, 0 failed
search_api: 5 passed, 0 failed
search_benchmark: 1 passed, 0 failed
CLI `project search --help`: PASS
```

Nếu một thay đổi làm regression các suite trên, dừng claim PASS và sửa regression trước khi mở workstream tiếp theo.

## 3. Code changes bắt buộc — benchmark

### 3.1. File cần chỉnh

Ưu tiên chỉnh:

```text
tests/search_benchmark.rs
```

Chỉ chỉnh production code trong các trường hợp:

```text
benchmark phát hiện query correctness issue đã tái hiện được;
query-plan evidence chứng minh bottleneck thật;
fix có before/after correctness và performance evidence.
```

Không thêm SQL vào CLI hoặc HTTP handler.

### 3.2. Configuration bounded

Thêm các environment variables với default nhỏ, an toàn cho local/CI:

```text
SEARCH_BENCHMARK_FILES
SEARCH_BENCHMARK_SYMBOLS_PER_FILE
SEARCH_BENCHMARK_REPETITIONS
SEARCH_BENCHMARK_CONCURRENCY
SEARCH_BENCHMARK_TIMEOUT_MS nếu cần
```

Yêu cầu:

```text
parse lỗi phải trả lỗi rõ ràng hoặc dùng default an toàn;
giá trị phải có min/max server-side/test-side;
không cho concurrency hoặc fixture size không giới hạn;
không tạo workload mặc định gây DoS CI;
```

Không ghi raw `DATABASE_URL`, token, password hoặc source content vào output.

### 3.3. Fixture workload

Fixture phải có distribution đủ đại diện nhưng deterministic:

```text
nhiều directory/path prefix
nhiều language/kind nếu parser fixture hỗ trợ
exact symbol
near-match symbol
Vietnamese alias
empty result
related result thực tế
ambiguous candidate nếu fixture schema hỗ trợ
project A và project B cho isolation negative case
```

Mọi mutation fixture phải:

```text
bind project_id;
được cleanup theo project_id;
không xóa dữ liệu ngoài row fixture do test tạo;
không sửa catalog/production rows để làm test pass.
```

Nếu fixture relation không tạo được related rows thực tế, ghi `related rows unavailable` hoặc `BLOCKED`; không ghi related performance PASS dựa trên `related=0`.

### 3.4. Workload matrix

Benchmark tối thiểu cần có label ổn định cho:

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
ambiguous_candidate_debug nếu có fixture hợp lệ
```

Mỗi case phải ghi:

```text
case label
mode=cold|warm|concurrent
sample count
p50/p95/p99
min/max
errors
timeouts
result count
related count
fixture fingerprint/size
```

Không ghi query raw nếu query có thể chứa dữ liệu nhạy cảm; dùng label và fingerprint.

## 4. Code changes bắt buộc — sampling methodology

### 4.1. Warm mode

Warm mode phải:

```text
chạy warm-up samples riêng;
không đưa warm-up vào percentile;
giữ cùng fixture/publication revision;
ghi pool size và concurrency;
```

Không gọi 10 sample là p99 đáng tin. Số repetitions phải configurable và report phải ghi số thực tế đã chạy.

### 4.2. Cold mode

Chỉ gọi là cold nếu boundary được kiểm soát. Nếu chỉ tạo pool mới hoặc process mới mà không kiểm soát MariaDB buffer pool:

```text
ghi process/pool cold;
không ghi database cold;
không claim cold DB latency.
```

### 4.3. Concurrent mode

Dùng Tokio concurrency bounded:

```text
không spawn vô hạn task;
không vượt `SEARCH_BENCHMARK_CONCURRENCY`;
mỗi request giữ project-scoped SearchRequest;
ghi total requests, concurrency, errors, timeouts;
```

Không mutate fixture trong lúc đo query và không chạy benchmark như production stress/DoS test.

## 5. Query-plan/EXPLAIN implementation guidance

### 5.1. Boundary

EXPLAIN helper có thể đặt trong test/benchmark hoặc một diagnostic path được allowlist. Không đưa EXPLAIN logic vào CLI/HTTP production handler chỉ để in debug output.

Có thể dùng:

```text
tests/search_benchmark.rs
hoặc
một helper test-only trong code_index repository boundary
```

Nếu thêm production diagnostic command, phải có contract/authorization riêng; không tự expose arbitrary SQL.

### 5.2. Query shapes cần kiểm tra

Thu thập riêng:

```text
seed file/symbol search query
related imports/dependencies query
related calls/references query
tests relation query
```

Evidence cần ghi:

```text
table/index
access type
rows estimate/rows examined nếu MariaDB cung cấp
filesort
temporary table
query shape/fingerprint
```

Không ghi:

```text
DATABASE_URL
credential/token/password
raw source content
arbitrary user query nếu có dữ liệu nhạy cảm
```

### 5.3. Decision rule

Không thêm FULLTEXT, projection hoặc index chỉ vì một EXPLAIN đơn lẻ.

Chỉ mở optimization khi có đủ:

```text
workload đại diện
latency degradation đo được
query-plan bottleneck rõ ràng
before/after correctness evidence
project/stale/checksum/relation guards không đổi
```

Nếu không đủ evidence:

```text
FULLTEXT/projection: DEFERRED
production query change: không thực hiện
```

## 6. Production code policy

Revision 1 không yêu cầu sửa production search code nếu benchmark/query-plan chưa chứng minh correctness bug hoặc bottleneck.

Nếu bắt buộc chỉnh production code:

```text
sửa dưới shared `code_search::search` hoặc `search_repository` boundary;
không sửa riêng CLI;
không sửa riêng HTTP;
không thêm adapter-specific SQL;
không bỏ validation để giảm latency;
```

Trước khi sửa phải ghi trong implementation notes:

```text
bug/bottleneck nào đã tái hiện;
query/logic hiện tại sai hoặc chậm ở đâu;
contract nào phải giữ;
test nào sẽ fail trước fix;
expected evidence sau fix.
```

## 7. Cursor pagination — không triển khai trong Revision 1 nếu chưa mở gate

Report hiện tại ghi:

```text
Cursor: NOT OPENED / DEFERRED
```

Không thêm các field speculative như:

```text
cursor
next_cursor
has_more
```

trừ khi có requirement được chấp nhận hoặc benchmark chứng minh top-N bounded không đủ.

Nếu gate được mở bằng revision riêng, phải triển khai trong shared domain và bind:

```text
project_id
normalized query/filter
language/path/kind
relation/include_related/related_limit
authorization scope
stable sort position
index/graph/resolver revision
cursor schema/integrity/size
```

Acceptance lúc đó phải có page ordering, duplicate/missing, tamper, wrong project/query/filter, revision mismatch và CLI/HTTP parity.

## 8. Cache — không triển khai trong Revision 1 nếu chưa mở gate

Report hiện tại ghi:

```text
Cache: NOT OPENED / DEFERRED
```

Không thêm in-memory hoặc distributed cache chỉ vì benchmark có latency.

Nếu có measured bottleneck hoặc explicit product requirement trong revision riêng, cache phải nằm dưới shared domain và bind:

```text
project_id
query/filter/limit/related options
authorization scope
index/graph/resolver revision
cache schema version
TTL/size/entry bound
```

Acceptance lúc đó phải chứng minh isolation, invalidation, stale/deleted safety và CLI/HTTP parity.

## 9. MCP code-search — không triển khai trong Revision 1

Report hiện tại ghi:

```text
MCP code-search adapter: NOT OPENED / OUT OF SCOPE
```

Không tạo fake MCP tool và không thêm MCP dependency trong Revision 1.

Chỉ mở revision riêng khi đã chốt:

```text
SDK/transport
authentication mapping
project/session binding
serialization/error mapping
parity harness
remote CI dependency setup
```

Khi được mở, adapter bắt buộc dùng:

```text
MCP -> SearchRequest -> shared code_search::search -> SearchResponse
```

Không có SQL/ranking/filesystem scan/project override riêng.

## 10. Tests phải bổ sung hoặc cập nhật

### Benchmark tests

Cần test:

```text
configuration defaults bounded
configuration upper bound enforced
invalid configuration handled rõ ràng
case matrix chạy deterministic
warm-up không tính vào percentile
concurrency không vượt bound
errors/timeouts được đếm
fixture cleanup project-scoped
```

### Regression tests

Sau mọi production change chạy:

```bash
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
```

Nếu benchmark thay đổi:

```bash
cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1
```

### Full validation

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu production code thay đổi, cần remote CI evidence khớp exact commit SHA trước khi claim release.

Không tính ignored/blocked/not-run test là PASS.

## 11. Report update bắt buộc

Sau implementation, cập nhật:

```text
docs/search-code/last-phase/report.md
```

Không xóa historical evidence. Thêm section mới ghi:

```text
Revision 1 implementation
Files changed
Configuration used
Benchmark fixture size/distribution
Commands and exit status
Passed/failed/ignored/blocked/not-run
Warm/cold/concurrent methodology
EXPLAIN/query-plan evidence
Correctness regression evidence
FULLTEXT/projection decision
Cursor decision
Cache decision
MCP code-search decision
Remote CI exact SHA nếu có
Final status
```

Phân biệt rõ:

```text
implemented
verified
partial
deferred
blocked
not opened
```

Nếu benchmark chạy pass nhưng query-plan chưa có:

```text
Benchmark: PASS bounded
Query-plan: NOT IMPLEMENTED
Overall last phase: OPEN
```

Không ghi `Phase 4 full PASS`.

## 12. Review gates

### Must fix

```text
project scope bị bỏ khỏi query
benchmark concurrency/fixture size không bounded
fixture cleanup xóa row ngoài test scope
EXPLAIN helper nhận arbitrary SQL từ user
secret/source content bị log
production optimization bỏ stale/checksum/publication guard
CLI/HTTP có SQL riêng
related ambiguous/unresolved bị trả như exact current
```

### Should fix

```text
percentile trộn warm-up
cold claim không có boundary evidence
related benchmark luôn zero nhưng vẫn claim relation performance
report không ghi sample count/configuration
không có before/after correctness khi sửa query
```

### Consider

```text
benchmark output khó parse
thiếu fixture fingerprint
thiếu DB/runtime version
thiếu query-shape fingerprint
```

## 13. Acceptance decision cho Revision 1

Revision 1 chỉ được đóng khi:

```text
benchmark configuration bounded và test được;
workload matrix chạy deterministic;
warm/cold/concurrent limitation được ghi trung thực;
query-plan evidence đã có hoặc blocker được ghi rõ;
không có regression search_code/search_api;
report được cập nhật bằng fresh command counts;
FULLTEXT/projection decision có evidence;
cursor/cache giữ DEFERRED nếu gate chưa mở;
MCP code-search giữ NOT OPENED nếu chưa có requirement;
remote CI chỉ claim khi exact SHA đã verify.
```

Các trạng thái hợp lệ:

```text
PASS — benchmark/query-plan evidence đầy đủ, không cần optimization
PARTIAL — benchmark có nhưng query-plan hoặc một methodology còn thiếu
BLOCKED — environment không tạo được evidence đáng tin cậy
```

Không được đổi status thành `PASS` chỉ vì:

```text
cargo check thành công
benchmark test exit 0 nhưng fixture quá nhỏ
code compile
report cũ ghi PASS
```

## 14. Handoff cho agent implementation

Agent thực hiện theo thứ tự:

```text
1. đọc `plan.md` và `report.md` hiện tại;
2. xác nhận baseline search_code/search_api/search_benchmark;
3. chỉnh test benchmark với bounded configuration;
4. chạy workload matrix và lưu output an toàn;
5. thêm EXPLAIN/query-plan collection trong test boundary;
6. chạy regression suites;
7. chỉ sửa production query khi có bottleneck/correctness evidence;
8. cập nhật report với counts và status chính xác;
9. không triển khai cursor/cache/MCP nếu gate chưa mở;
10. chạy full validation và remote CI exact SHA khi production code thay đổi.
```

Kết luận handoff hiện tại:

```text
MVP CLI/HTTP: đã PASS theo targeted evidence
Benchmark: PASS bounded theo report hiện tại, nhưng cần tiếp tục củng cố methodology/query-plan
Cursor: DEFERRED
Cache: DEFERRED
MCP code-search: NOT OPENED
Revision 1: READY FOR IMPLEMENTATION
```
