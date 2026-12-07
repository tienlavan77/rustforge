# Code Search — Last Phase Revision 7
## Hướng dẫn quyết định closure sau benchmark và query-plan reports

> Ngày: 2026-12-07
>
> Report tổng hợp: `docs/search-code/last-phase/report.md`
>
> Benchmark evidence: `docs/search-code/last-phase/benchmark-report.md`
>
> Query-plan evidence: `docs/search-code/last-phase/query-plan-report.md`
>
> Revision trước: `docs/search-code/last-phase/revision-6.md`
>
> Trạng thái: IMPLEMENTATION GUIDANCE — chưa phải closure report.

## 1. Evidence đã có

### Benchmark

`benchmark-report.md` ghi nhận:

```text
fresh default run: PASS
bounded smoke: PASS
upper clamp: PASS
Benchmark baseline: PASS bounded
Scale optimization: DEFERRED
Cursor: DEFERRED
Cache: DEFERRED
```

Configuration bounds:

```text
SEARCH_BENCHMARK_FILES: default 20, max 500
SEARCH_BENCHMARK_REPETITIONS: default 10, max 100
SEARCH_BENCHMARK_SYMBOLS_PER_FILE: default 2, max 20
SEARCH_BENCHMARK_CONCURRENCY: default 1, max 16
```

Giới hạn đã được ghi rõ:

```text
controlled cold database: chưa có
actual concurrent execution: chưa có đầy đủ
remote CI exact SHA: chưa có trong run hiện tại
relation rows trong benchmark: unavailable
```

### Query-plan

`query-plan-report.md` ghi nhận:

```text
seed query-plan: PASS bounded
five relation shapes: PASS bounded
  imports
  dependencies
  calls
  references
  tests
EXPLAIN errors: fail benchmark, không tạo summary rỗng
seed access: ref
relation access: project-bound ref
```

Giới hạn:

```text
exact production fetch_related SQL parity: NOT VERIFIED
relation correctness/latency claim từ benchmark: không thực hiện
configured concurrency chỉ bounded/clamped
```

## 2. Trạng thái chính xác sau khi đọc hai report

```text
MVP shared search: PASS theo targeted local evidence
CLI search: PASS theo targeted local evidence
HTTP search: PASS theo targeted local evidence
CLI/HTTP parity: PASS
Project isolation/relation guards: PASS trong search_code scope
Benchmark execution: PASS bounded
Benchmark methodology: PARTIAL
Query-plan shape evidence: PASS bounded
Exact production query parity: NOT VERIFIED
Relation correctness: PASS trong search_code scope
Relation latency: NOT VERIFIED
Actual concurrent execution: NOT IMPLEMENTED
FULLTEXT/projection optimization: DEFERRED
Cursor: DEFERRED
Cache: DEFERRED
MCP code-search: NOT OPENED / OUT OF SCOPE
Last phase: OPEN
```

Không được gộp các status trên thành `Phase 4 full PASS` hoặc `production SLO PASS`.

## 3. Mục tiêu Revision 7

Revision 7 không thu thập lại evidence đã có. Chỉ xử lý các lựa chọn còn mở:

```text
1. quyết định có cần exact production query parity hay không;
2. nếu cần, thiết kế parity implementation không duplicate SQL/ranking;
3. quyết định có cần relation latency fixture hay chấp nhận NOT VERIFIED;
4. không claim actual concurrency khi benchmark hiện tại chưa chạy concurrent;
5. cập nhật report tổng hợp nếu có decision mới;
6. chỉ mở optimization/cursor/cache/MCP khi có requirement và gate riêng.
```

## 4. Exact production query parity

### 4.1. Không được claim từ representative plan

Query-plan report chỉ claim representative shapes. Vì vậy giữ:

```text
Exact production `fetch_related` SQL parity: NOT VERIFIED
```

Không đổi thành `PASS` chỉ vì:

```text
cùng relation table
cùng source path join
cùng project predicate
```

### 4.2. Chỉ triển khai nếu có requirement

Nếu product/audit yêu cầu exact parity, đối chiếu:

```text
src/modules/code_index/search_repository.rs::fetch_rows
src/modules/code_index/search_repository.rs::fetch_related
tests/search_benchmark.rs
```

Có thể tách query-shape builder nội bộ để production query và EXPLAIN dùng chung, nhưng phải giữ:

```text
relation enum allowlist
project_id bind
source path bind
bounded LIMIT
status/publication/checksum guards
không raw SQL từ user/environment
```

Không tạo SQL riêng trong CLI hoặc HTTP handler.

Nếu chưa có requirement hoặc chưa thể tách builder an toàn:

```text
Exact production parity: DEFERRED / NOT VERIFIED
No production query change
```

## 5. Relation latency decision

### 5.1. Evidence hiện tại

Benchmark report ghi relation fixture rows unavailable. Output benchmark có:

```text
related=0
```

Do đó:

```text
relation latency: NOT VERIFIED
```

`search_code` có thể chứng minh correctness relation trong test scope, nhưng không thay thế benchmark latency evidence.

### 5.2. Nếu cần mở relation latency

Chỉ tạo fixture khi có thể dùng accepted production/index/reconciliation path:

```text
source và target/test cùng project
relation row tồn tại
publication/version phù hợp
checksum current
search trả related row
project isolation pass
cleanup project-scoped
```

Không insert hoặc sửa production relation row tùy tiện chỉ để benchmark pass. Không xóa dữ liệu không thuộc fixture test.

### 5.3. Nếu không có requirement

Giữ status:

```text
Relation latency: NOT VERIFIED
```

Đây là status hợp lệ và không phải blocker correctness của MVP CLI/HTTP. Report phải ghi rõ đây là evidence chưa mở, không gọi là failure của search domain.

## 6. Benchmark methodology decision

Benchmark report đã chứng minh bounds, nhưng chưa chứng minh actual concurrency.

Giữ:

```text
Configured concurrency: PASS bounded
Actual concurrent execution: NOT IMPLEMENTED
Benchmark methodology: PARTIAL
```

Chỉ triển khai concurrency nếu có SLO/throughput requirement rõ ràng. Khi mở, phải có:

```text
Tokio tasks bounded
Semaphore/bound tương đương
per-request timeout
errors/timeouts counters
result correctness assertions
no fixture mutation during measurement
```

Không triển khai unbounded load test hoặc dùng benchmark để claim production capacity.

## 7. Optimization gate

Giữ:

```text
FULLTEXT/projection/index optimization: DEFERRED
```

Chỉ mở khi có đủ:

```text
representative workload
measured latency/SLO degradation
query-plan bottleneck
before/after correctness evidence
before/after latency/plan evidence
project/stale/checksum/publication guards preserved
```

Không sửa production query/index/schema chỉ để biến query-plan report thành PASS mạnh hơn.

## 8. Cursor, cache và MCP

Không triển khai trong Revision 7 nếu chưa có requirement:

```text
Cursor: DEFERRED
Cache: DEFERRED
MCP code-search: NOT OPENED / OUT OF SCOPE
```

Không tạo fake MCP tool. Không thêm MCP dependency. Không thêm cursor/cache fields speculative.

## 9. Report update policy

`report.md` là báo cáo tổng hợp/source-of-truth. Hai report chuyên biệt là evidence references:

```text
benchmark-report.md
query-plan-report.md
```

Nếu không có code/evidence mới, chỉ cần giữ report hiện tại nhất quán; không tạo report mới.

Nếu có decision mới, cập nhật trực tiếp các status:

```text
Benchmark execution
Benchmark methodology
Query-plan shape evidence
Exact production query parity
Relation correctness
Relation latency
Actual concurrent execution
Optimization
Cursor
Cache
MCP
```

Không để lại các status cũ phủ định evidence đã có, ví dụ:

```text
EXPLAIN evidence: NOT IMPLEMENTED
```

nếu đang mô tả seed/five relation shapes đã PASS bounded.

## 10. Validation khi có code change

Nếu Revision 7 chỉ sửa documentation, không được claim fresh code test.

Nếu code benchmark hoặc production code thay đổi, chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Ghi riêng:

```text
passed
failed
ignored
blocked/not-run
remote CI exact SHA nếu production code thay đổi
```

Không tính benchmark output, local compile hoặc old report là production release evidence.

## 11. Review gates

### Must fix

```text
report claim Phase 4 full PASS
representative query-plan bị claim exact production parity
related=0 nhưng claim relation latency PASS
configured concurrency bị claim actual concurrency
optimization bỏ project/stale/checksum/publication guards
MCP adapter được tạo không có transport/auth/parity contract
cursor/cache được thêm không có gate
```

### Should fix

```text
report không link benchmark-report.md/query-plan-report.md
relation correctness và relation latency không tách riêng
không ghi remote CI exact SHA status
không ghi rõ NOT VERIFIED là evidence boundary chứ không phải test failure
```

## 12. Acceptance decision

Revision 7 được chấp nhận ở bounded scope khi:

```text
report.md tham chiếu benchmark-report.md và query-plan-report.md
benchmark status nhất quán với benchmark report
query-plan status nhất quán với query-plan report
exact production parity không bị claim sai
relation latency không bị claim khi related rows unavailable
actual concurrency được ghi NOT IMPLEMENTED
cursor/cache/MCP giữ đúng deferred/not opened
MVP CLI/HTTP status không regression
```

Trạng thái hợp lệ hiện tại:

```text
Last phase: OPEN — bounded evidence complete, optional evidence remains unverified
```

Nếu product chấp nhận không cần exact parity, relation latency và actual concurrency trong release hiện tại, có thể tạo closure decision riêng mà không cần triển khai thêm code. Nếu chưa có acceptance decision đó, giữ `OPEN`.

## 13. Handoff

Agent tiếp theo thực hiện:

```text
1. đọc report.md, benchmark-report.md và query-plan-report.md;
2. không thu thập lại evidence đã có nếu không có regression;
3. xác định product có yêu cầu exact parity/relation latency/concurrency không;
4. nếu không có requirement, giữ các status NOT VERIFIED/DEFERRED;
5. nếu có requirement, mở implementation revision riêng với contract và tests;
6. cập nhật report.md sau fresh code evidence;
7. không claim Phase 4 full PASS từ bounded evidence.
```

Kết luận:

```text
Revision 7: READY FOR REVIEW/DECISION
Bounded benchmark: PASS
Bounded query-plan shapes: PASS
MVP CLI/HTTP: PASS theo targeted evidence
Exact production parity: NOT VERIFIED
Relation latency: NOT VERIFIED
Actual concurrency: NOT IMPLEMENTED
Cursor/cache: DEFERRED
MCP code-search: NOT OPENED
Overall last phase: OPEN
```
