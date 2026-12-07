# Code Search — Last Phase Revision 2
## Hướng dẫn chỉnh sửa code theo report hiện tại

> Ngày: 2026-12-06
>
> Report nguồn: `docs/search-code/last-phase/report.md`
>
> Revision trước: `docs/search-code/last-phase/revision-1.md`
>
> Phạm vi: hoàn thiện benchmark evidence và query-plan evidence còn thiếu.
>
> Trạng thái: IMPLEMENTATION GUIDANCE — chưa phải report nghiệm thu.

## 1. Trạng thái sau Revision 1

Report hiện tại ghi nhận:

```text
MVP shared code search: PASS theo targeted local evidence
CLI code search: PASS theo targeted local evidence
HTTP code search: PASS theo targeted local evidence
CLI/HTTP parity: PASS
Project isolation/relation guards: PASS theo test hiện có
Benchmark baseline: PASS bounded
Cursor: NOT OPENED / DEFERRED
Cache: NOT OPENED / DEFERRED
MCP code-search adapter: NOT OPENED / OUT OF SCOPE
Last phase: OPEN
```

Benchmark đã có các thay đổi bounded trong:

```text
tests/search_benchmark.rs
```

Các configuration hiện có:

```text
SEARCH_BENCHMARK_FILES       max 500
SEARCH_BENCHMARK_REPETITIONS max 100
SEARCH_BENCHMARK_SYMBOLS_PER_FILE 1..=20
SEARCH_BENCHMARK_CONCURRENCY 1..=16
```

Seed query-plan output cũng đã được thêm. Tuy nhiên relation-specific query-plan evidence vẫn còn thiếu.

## 2. Mục tiêu Revision 2

Revision 2 chỉ xử lý:

```text
1. xác minh benchmark configuration mới bằng fresh test;
2. bổ sung workload evidence còn thiếu;
3. thu thập query-plan cho các query relation thực tế;
4. sửa consistency của report theo evidence mới;
5. quyết định giữ DEFERRED hay mở optimization gate.
```

Không triển khai trong Revision 2:

```text
cursor pagination
cache
MCP code-search adapter
embedding/LLM semantic search
FULLTEXT/projection/index optimization nếu chưa có before/after evidence
```

Không sửa capability đã PASS nếu không có regression tái hiện được.

## 3. Baseline và file boundary

Giữ nguyên shared path:

```text
CLI  -> SearchRequest -> code_search::search -> SearchResponse
HTTP -> SearchRequest -> code_search::search -> SearchResponse
```

Các file cần audit:

```text
tests/search_benchmark.rs
src/modules/tools/code_search.rs
src/modules/code_index/search_repository.rs
tests/search_code.rs
tests/search_api.rs
docs/search-code/last-phase/report.md
```

Không thêm SQL vào:

```text
src/cli/commands/project.rs
src/modules/projects/search_handler.rs
```

Mọi query mới phải giữ:

```text
project_id predicate
current/publication/checksum guards
bounded LIMIT
relation allowlist
stale/ambiguous/unresolved semantics
```

## 4. Kiểm tra benchmark configuration

### 4.1. Test default

Chạy với environment không thiết lập:

```bash
env -u SEARCH_BENCHMARK_FILES \
   -u SEARCH_BENCHMARK_SYMBOLS_PER_FILE \
   -u SEARCH_BENCHMARK_REPETITIONS \
   -u SEARCH_BENCHMARK_CONCURRENCY \
   cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1
```

Xác nhận output ghi rõ:

```text
files=20
symbols_per_file=2
repetitions=10
concurrency=1
```

### 4.2. Test bounded configuration

Chạy smoke với giá trị hợp lệ nhưng nhỏ:

```bash
SEARCH_BENCHMARK_FILES=30 \
SEARCH_BENCHMARK_SYMBOLS_PER_FILE=3 \
SEARCH_BENCHMARK_REPETITIONS=12 \
SEARCH_BENCHMARK_CONCURRENCY=2 \
cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1
```

Không claim concurrency evidence nếu code mới chỉ in `concurrency` nhưng chưa thực sự chạy bounded concurrent requests. Nếu chưa có concurrent execution, ghi rõ:

```text
configuration accepted, concurrent execution not implemented
```

### 4.3. Test upper bounds

Xác minh các giá trị vượt giới hạn không tạo workload vượt bound:

```bash
SEARCH_BENCHMARK_FILES=999999 \
SEARCH_BENCHMARK_SYMBOLS_PER_FILE=999999 \
SEARCH_BENCHMARK_REPETITIONS=999999 \
SEARCH_BENCHMARK_CONCURRENCY=999999 \
cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1
```

Expected bounded values:

```text
files <= 500
symbols_per_file <= 20
repetitions <= 100
concurrency <= 16
```

Nếu giá trị malformed đang âm thầm rơi về default, ghi rõ behavior trong report; không gọi đó là validation rejection nếu code không reject.

## 5. Hoàn thiện query-plan evidence

### 5.1. Seed query plan

Seed `EXPLAIN` hiện có thể được giữ ở test boundary. Cần kiểm tra output thật và ghi các field an toàn:

```text
table
type
key
rows
Extra nếu cần
```

Không ghi:

```text
DATABASE_URL
credential/token/password
raw source
```

Nếu query plan seed đã chạy thành công, report phải ghi:

```text
seed query-plan: PASS bounded
```

Không đồng thời ghi ở section khác:

```text
EXPLAIN evidence: NOT IMPLEMENTED
```

Phải sửa report để phân biệt:

```text
seed query-plan: PASS bounded
relation-specific query-plan: NOT IMPLEMENTED hoặc PASS bounded
overall query-plan workstream: PARTIAL cho đến khi các query shape bắt buộc được kiểm tra
```

### 5.2. Relation query shapes bắt buộc

Bổ sung EXPLAIN cho query shape tương ứng với `search_repository::fetch_related`:

```text
imports
dependencies
calls
references
tests
```

Không copy một query generic và gọi đó là evidence cho tất cả relation. Mỗi relation có table/join/status predicate khác nhau.

Có thể triển khai helper test-only trong:

```text
tests/search_benchmark.rs
```

hoặc tạo helper nội bộ ở repository boundary nếu cần tái sử dụng. Không expose arbitrary SQL từ CLI/HTTP.

### 5.3. Query-plan output contract

Mỗi query shape phải in label deterministic:

```text
phase3_query_plan shape=seed_file_access
phase3_query_plan shape=related_imports
phase3_query_plan shape=related_dependencies
phase3_query_plan shape=related_calls
phase3_query_plan shape=related_references
phase3_query_plan shape=related_tests
```

Mỗi label phải kèm tối thiểu:

```text
table/index/access type
key nếu có
rows estimate nếu có
filesort/temporary nếu có
```

Không dùng `Debug` output không ổn định nếu report cần machine-readable evidence. Ưu tiên field order cố định và giá trị đã redact.

### 5.4. Query correctness trước EXPLAIN

Trước khi đo plan, phải bảo đảm query fixture có dữ liệu relation thực tế. Với từng relation:

```text
fixture row tồn tại
project_id đúng
publication/version đúng nếu current-only query
related result có status phù hợp
```

Nếu related result vẫn là zero vì fixture không tạo relation:

```text
không claim relation latency hoặc relation query-plan PASS;
ghi `related fixture unavailable` hoặc `BLOCKED`;
```

Không mutate production rows để tạo relation fixture.

## 6. Benchmark methodology cần ghi chính xác

Report hiện vẫn còn các giới hạn:

```text
10 samples mặc định mỗi case
chưa có warm-up tách riêng
chưa có cold database boundary
chưa có concurrent execution đầy đủ
related case output đang là related=0
```

Revision 2 không được đổi status thành scale `PASS` chỉ vì test exit 0.

Nếu chưa triển khai warm/concurrent thực sự, status phải là:

```text
Benchmark execution: PASS bounded
Benchmark methodology: PARTIAL
```

Nếu triển khai thêm warm-up:

```text
warm-up không đưa vào percentile
sample count sau warm-up ghi riêng
```

Nếu triển khai concurrent:

```text
Tokio concurrency bounded
không vượt env clamp
errors/timeouts được đếm
result correctness vẫn được assert
```

Không gọi process/pool mới là database cold nếu không kiểm soát MariaDB buffer pool.

## 7. Không sửa production query ở Revision 2 nếu chưa đủ gate

Không thêm:

```text
FULLTEXT index
search projection
query rewrite
cache
cursor
```

trừ khi có đủ:

```text
representative workload
query-plan bottleneck
measured latency issue
before/after correctness tests
before/after plan/latency evidence
```

Nếu query plan cho thấy filesort hoặc rows estimate lớn nhưng chưa có latency/SLO degradation:

```text
ghi nhận observation
không tự động sửa production query/index
FULLTEXT/projection: DEFERRED
```

## 8. Regression validation bắt buộc

Sau mọi thay đổi benchmark/query-plan:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu chỉ thay đổi test, vẫn phải chạy targeted search suites và benchmark. Nếu thay đổi production code, phải bổ sung remote CI exact-SHA verification trước khi claim release.

Không tính:

```text
ignored test
blocked test
not-run test
benchmark output không có correctness assertion
local result thay cho remote CI
```

## 9. Cập nhật report bắt buộc

Sau khi hoàn tất, cập nhật:

```text
docs/search-code/last-phase/report.md
```

Report phải sửa consistency ở mục query-plan. Cấu trúc khuyến nghị:

```text
Seed query-plan: PASS bounded / BLOCKED
Relation-specific query-plan: PASS bounded / NOT IMPLEMENTED / BLOCKED
Query-plan workstream: PASS / PARTIAL / BLOCKED
```

Ghi thêm fresh evidence:

```text
command
exit status
fixture size
symbols per file
repetitions
concurrency configured
concurrency actually executed
query-plan shapes
rows/index/access evidence
relation fixture status
search_code counts
search_api counts
benchmark counts
full validation counts
```

Không ghi `Phase 4 full PASS`.

## 10. Cursor, cache và MCP status

Giữ nguyên các status sau nếu không có requirement mới:

```text
Cursor: NOT OPENED / DEFERRED
Cache: NOT OPENED / DEFERRED
MCP code-search: NOT OPENED / OUT OF SCOPE
```

Không tạo fake tool hoặc adapter để biến capability chưa có thành PASS.

## 11. Review gates

### Must fix

```text
relation EXPLAIN không bind project_id
EXPLAIN helper nhận arbitrary SQL từ user
report claim overall query-plan PASS khi relation plans chưa có
benchmark in concurrency label nhưng không chạy concurrent requests
related=0 nhưng claim relation performance PASS
upper bound bị bypass
fixture cleanup chạm project/row ngoài test scope
production query change không có correctness regression evidence
```

### Should fix

```text
seed plan output dùng Debug không ổn định
report thiếu DB/runtime version
report không phân biệt configured concurrency và actual concurrency
percentile tính cả warm-up
query-plan không ghi relation label
```

## 12. Acceptance decision

Revision 2 chỉ được đóng khi:

```text
fresh benchmark default run PASS
bounded configuration run PASS
upper-bound behavior được xác minh
seed query-plan status nhất quán
relation query-plan đã có evidence hoặc blocker rõ ràng
search_code không regression
search_api không regression
benchmark output không log secret/source
report được cập nhật bằng counts mới
cursor/cache/MCP vẫn ghi đúng DEFERRED/NOT OPENED nếu gate chưa mở
```

Status hợp lệ:

```text
PASS — seed và relation query plans đủ bounded evidence, không cần optimization
PARTIAL — benchmark/seed plan PASS nhưng relation plan hoặc methodology còn thiếu
BLOCKED — environment không tạo được query-plan evidence đáng tin cậy
```

Với evidence hiện tại, trạng thái dự kiến trước khi chạy thêm relation plans là:

```text
Benchmark: PASS bounded
Seed query-plan: PASS bounded
Relation-specific query-plan: NOT IMPLEMENTED
Overall query-plan: PARTIAL
Last phase: OPEN
```

## 13. Handoff implementation

Agent thực hiện theo thứ tự:

```text
1. đọc report và xác nhận thay đổi hiện tại trong tests/search_benchmark.rs;
2. chạy baseline default và bounded configuration;
3. xác minh upper clamps;
4. sửa/chuẩn hóa report query-plan status;
5. tạo relation fixture thật hoặc ghi blocker;
6. thêm EXPLAIN labels cho imports/dependencies/calls/references/tests;
7. chạy targeted regression;
8. chạy full validation;
9. chỉ mở optimization nếu đủ measured gate;
10. cập nhật report với fresh evidence;
11. giữ cursor/cache/MCP deferred nếu chưa có gate.
```

Kết luận handoff:

```text
Revision 2: READY FOR IMPLEMENTATION
MVP CLI/HTTP: PASS theo targeted evidence
Benchmark: PASS bounded theo report hiện tại
Seed query-plan: PASS bounded theo report hiện tại
Relation query-plan: cần bổ sung
Cursor: DEFERRED
Cache: DEFERRED
MCP code-search: NOT OPENED
Overall last phase: OPEN
```
